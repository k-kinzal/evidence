//! Which entries rest on one that its author marked `unreliable`.
//!
//! The mark is a declaration, not a finding: Core carries it along citations and inputs, and
//! never decides whether anything is correct. It is separate from freshness, so it changes
//! neither the state of a claim nor what an update runs.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use evidence_ledger::objects::ObjectRef;
use serde::Serialize;

use crate::format::{Evidence, EvidenceEntry, FromRefs, LineRange, ObjectId, Reference, Selector};
use crate::lineage::Area;
use crate::snapshot::Resolver;
use crate::state::Lineage;
use crate::workspace::Knowledge;

/// An entry marked `unreliable` that another entry rests on, directly or through others.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct UnreliableGround {
    /// Evidence id of the knowledge that declares the mark.
    pub id: String,
    /// Key of the marked entry.
    pub entry: String,
    /// The author's reason.
    pub reason: String,
    /// Lines of the subject that rest on it, when the command that yields the subject reports
    /// the lineage of its output. Empty: everything the entry covers.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<LineRange>,
}

impl UnreliableGround {
    /// Names the affected lines and who says so, to follow a message about this ground.
    /// Empty when everything the entry covers is affected.
    pub fn extent(&self) -> String {
        if self.lines.is_empty() {
            return String::new();
        }
        let noun = match self.lines.as_slice() {
            [one] if one.start == one.end => "line",
            _ => "lines",
        };
        format!(
            " ({noun} {}, according to the command)",
            join_lines(&self.lines, ", ")
        )
    }
}

pub(crate) fn join_lines(lines: &[LineRange], separator: &str) -> String {
    let lines: Vec<_> = lines.iter().map(ToString::to_string).collect();
    lines.join(separator)
}

/// An entry that is marked `unreliable`, rests on one that is, or both.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnreliableEntry {
    /// Evidence id of the knowledge that declares the entry.
    pub id: String,
    /// Key of the entry.
    pub entry: String,
    /// The author's reason, when the entry itself is marked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Marked entries it rests on.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub grounds: Vec<UnreliableGround>,
}

/// An entry of one piece of knowledge, as a node of the evidence graph.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Node {
    Claim(String, String),
    Command(String, String),
}

impl Node {
    pub(crate) fn of(knowledge: &Knowledge, entry: &EvidenceEntry) -> Self {
        let id = knowledge.id.clone();
        match entry.classify() {
            Evidence::Claim(claim) => Self::Claim(id, claim.key()),
            Evidence::Generation { command, .. } => Self::Command(id, command.to_owned()),
        }
    }

    fn knowledge(&self) -> &str {
        match self {
            Self::Claim(id, _) | Self::Command(id, _) => id,
        }
    }
}

/// The marks of a workspace and the entries they reach.
#[derive(Debug, Default)]
pub(crate) struct Reliability {
    marked: BTreeMap<Node, UnreliableGround>,
    /// Marked entries each entry rests on, with the part of its subject that does. A marked
    /// entry reaches itself.
    reached: BTreeMap<Node, BTreeMap<Node, Area>>,
    /// Lines of what a command yields that rest on a marked entry, where its lineage tells.
    lines: BTreeMap<(Node, Node), Vec<LineRange>>,
    /// References fixed to a version that the present marks do not describe.
    undetermined: BTreeMap<Node, BTreeSet<String>>,
}

/// The present version of a subject.
#[derive(Default)]
struct Present {
    object: Option<ObjectRef>,
    text: Option<String>,
}

impl Present {
    fn of(resolver: &Resolver<'_>, knowledge: &Knowledge) -> Self {
        let Ok(version) = resolver.current(knowledge) else {
            return Self::default();
        };
        Self {
            object: Some(version.object()),
            text: resolver.text(&version, None).ok(),
        }
    }
}

/// An entry that rests on some knowledge, and the reference that says so.
struct Citing<'a> {
    node: Node,
    knowledge: &'a Knowledge,
    entry: &'a EvidenceEntry,
    alias: Option<&'a str>,
    reference: &'a Reference,
}

impl Reliability {
    /// Follows every mark downstream until nothing more is reached. Citations may form cycles.
    /// Without marks, no content is read.
    pub(crate) fn trace(resolver: &Resolver<'_>) -> Self {
        let ws = resolver.ws;
        let mut found = Self::default();
        let mut citing: HashMap<&str, Vec<Citing<'_>>> = HashMap::new();
        let mut marked = Vec::new();
        for knowledge in ws.knowledge() {
            for entry in &knowledge.definition.evidence {
                let node = Node::of(knowledge, entry);
                if let Some(reason) = &entry.unreliable {
                    found.marked.insert(
                        node.clone(),
                        UnreliableGround {
                            id: knowledge.id.clone(),
                            entry: entry.key(),
                            reason: reason.clone(),
                            lines: Vec::new(),
                        },
                    );
                    marked.push((node.clone(), knowledge, entry));
                }
                for (alias, reference) in entry.from.entries() {
                    if let Some(target) = ws.resolve_ref(knowledge, reference) {
                        citing.entry(&target.id).or_default().push(Citing {
                            node: node.clone(),
                            knowledge,
                            entry,
                            alias,
                            reference,
                        });
                    }
                }
            }
        }

        let mut present: HashMap<&str, Present> = HashMap::new();
        let mut queue = Vec::new();
        for (node, knowledge, entry) in marked {
            let subject = present
                .entry(&knowledge.id)
                .or_insert_with(|| Present::of(resolver, knowledge));
            let area = covered(resolver, knowledge, entry, subject);
            found
                .reached
                .insert(node.clone(), BTreeMap::from([(node.clone(), area)]));
            queue.push(node);
        }
        while let Some(source) = queue.pop() {
            let Some(cited) = ws.get(source.knowledge()) else {
                continue;
            };
            let origins = found.reached.get(&source).cloned().unwrap_or_default();
            for by in citing.get(source.knowledge()).into_iter().flatten() {
                for knowledge in [cited, by.knowledge] {
                    present
                        .entry(&knowledge.id)
                        .or_insert_with(|| Present::of(resolver, knowledge));
                }
                let (Some(ground), Some(subject)) =
                    (present.get(&*cited.id), present.get(&*by.knowledge.id))
                else {
                    continue;
                };
                if by.reference.is_fixed()
                    && by.reference.revision() != ground.object.map(|object| object.digest)
                {
                    found
                        .undetermined
                        .entry(by.node.clone())
                        .or_default()
                        .insert(by.reference.key());
                    continue;
                }
                let selected = selected(resolver, by.reference.selector(), ground);
                let lineage = by.lineage(cited, ground);
                for (origin, area) in origins.iter().filter(|(_, area)| area.meets(&selected)) {
                    let area = match (&by.node, &lineage) {
                        (Node::Claim(..), _) => covered(resolver, by.knowledge, by.entry, subject),
                        (Node::Command(..), None) => Area::Whole,
                        (Node::Command(..), Some((name, lineage))) => {
                            let area = area.within(&selected);
                            match lineage.reached(name, &area, subject.text.as_deref()) {
                                Some(area) => area,
                                None => continue,
                            }
                        }
                    };
                    let reached = found.reached.entry(by.node.clone()).or_default();
                    let grew = match reached.entry(origin.clone()) {
                        Entry::Vacant(entry) => {
                            entry.insert(area);
                            true
                        }
                        Entry::Occupied(mut entry) => entry.get_mut().extend(area),
                    };
                    if grew {
                        queue.push(by.node.clone());
                    }
                }
            }
        }
        for (node, origins) in &found.reached {
            let Node::Command(id, _) = node else { continue };
            let Some(text) = present.get(id.as_str()).and_then(|p| p.text.as_deref()) else {
                continue;
            };
            for (origin, area) in origins {
                if let Some(lines) = area.lines(text) {
                    found.lines.insert((node.clone(), origin.clone()), lines);
                }
            }
        }
        found
    }

    /// The entries of `knowledge` that are marked or rest on a marked one, as declared.
    pub(crate) fn entries(&self, knowledge: &Knowledge) -> Vec<UnreliableEntry> {
        knowledge
            .definition
            .evidence
            .iter()
            .filter_map(|entry| {
                let grounds = self.grounds(&Node::of(knowledge, entry));
                (entry.unreliable.is_some() || !grounds.is_empty()).then(|| UnreliableEntry {
                    id: knowledge.id.clone(),
                    entry: entry.key(),
                    reason: entry.unreliable.clone(),
                    grounds,
                })
            })
            .collect()
    }

    /// Marked entries that `node` rests on, other than itself.
    pub(crate) fn grounds(&self, node: &Node) -> Vec<UnreliableGround> {
        self.reached
            .get(node)
            .into_iter()
            .flat_map(BTreeMap::keys)
            .filter(|origin| *origin != node)
            .filter_map(|origin| {
                Some(UnreliableGround {
                    lines: self.lines_of(node, origin).to_vec(),
                    ..self.marked.get(origin)?.clone()
                })
            })
            .collect()
    }

    /// References of `node` whose fixed version differs from the one the marks describe.
    pub(crate) fn undetermined(&self, node: &Node) -> impl Iterator<Item = &str> {
        self.undetermined
            .get(node)
            .into_iter()
            .flatten()
            .map(String::as_str)
    }

    /// Every entry and marked entry it rests on, without an entry's own mark, and the lines
    /// that rest on it when the entry is a command whose lineage tells.
    pub(crate) fn edges(&self) -> impl Iterator<Item = (&Node, &Node, &[LineRange])> {
        self.reached.iter().flat_map(move |(node, origins)| {
            origins
                .keys()
                .filter(move |origin| *origin != node)
                .map(move |origin| (node, origin, self.lines_of(node, origin)))
        })
    }

    fn lines_of(&self, node: &Node, origin: &Node) -> &[LineRange] {
        self.lines
            .get(&(node.clone(), origin.clone()))
            .map_or(&[], Vec::as_slice)
    }
}

impl<'a> Citing<'a> {
    /// The input name and lineage of the run that yielded the present subject, when that run
    /// read the present version of `cited`. The parts a lineage names belong to that version.
    fn lineage(&self, cited: &Knowledge, ground: &Present) -> Option<(String, &'a Lineage)> {
        let Node::Command(_, command) = &self.node else {
            return None;
        };
        let run = self.knowledge.state.as_ref()?.adopted_run(command)?;
        let name = FromRefs::input_name(self.alias, self.reference);
        let used = run.inputs.get(&name)?;
        let same = used.id == cited.id
            && ground.object == Some(crate::state::snapshot_ref(used.snapshot, used.directory));
        same.then_some((name, run.lineage.as_ref()?))
    }
}

/// The part of the present version a selector names. A range that cannot be found might be any
/// part, so it counts as the whole subject until the entry is repaired.
fn selected(resolver: &Resolver<'_>, selector: Option<&Selector>, subject: &Present) -> Area {
    let (Some(selector), Some(text)) = (selector, &subject.text) else {
        return Area::Whole;
    };
    resolver
        .selections
        .select(selector, text)
        .map_or(Area::Whole, |(span, _)| Area::part(span.bytes))
}

/// The part of its subject an entry speaks for. A position that holds something else than when
/// the entry was pinned may no longer be the part its author meant.
fn covered(
    resolver: &Resolver<'_>,
    knowledge: &Knowledge,
    entry: &EvidenceEntry,
    subject: &Present,
) -> Area {
    let (Some(selector), Some(text)) = (&entry.at, &subject.text) else {
        return Area::Whole;
    };
    let Ok((span, content)) = resolver.selections.select(selector, text) else {
        return Area::Whole;
    };
    let pinned = knowledge
        .state
        .as_ref()
        .and_then(|state| state.pins.get(&entry.key()));
    if positional(selector)
        && pinned.is_some_and(|pin| pin.content.fragment != ObjectId::of(content.as_bytes()))
    {
        return Area::Whole;
    }
    Area::part(span.bytes)
}

/// Whether a selector counts lines, records or items, and so names another part once something
/// is inserted before it.
fn positional(selector: &Selector) -> bool {
    match selector {
        Selector::Lines(_) | Selector::Csv(_) | Selector::Tsv(_) | Selector::Jsonl(_) => true,
        Selector::Json(pointer) | Selector::Yaml(pointer) | Selector::Toml(pointer) => pointer
            .split('/')
            .any(|token| !token.is_empty() && token.bytes().all(|b| b.is_ascii_digit())),
        Selector::Heading(_)
        | Selector::XPath(_)
        | Selector::Css(_)
        | Selector::Text(_)
        | Selector::Marker(_) => false,
    }
}
