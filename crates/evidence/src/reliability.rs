//! Which entries rest on one that its author marked `unreliable`.
//!
//! The mark is a declaration, not a finding: Core carries it along citations and inputs, and
//! never decides whether anything is correct. It is separate from freshness, so it changes
//! neither the state of a claim nor what an update runs.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::Serialize;
use span_select::Span;

use crate::format::{Evidence, EvidenceEntry, Reference, Selector};
use crate::snapshot::Resolver;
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
    /// Marked entries each entry rests on. A marked entry reaches itself.
    reached: BTreeMap<Node, BTreeSet<Node>>,
    /// References fixed to a version that the present marks do not describe.
    undetermined: BTreeMap<Node, BTreeSet<String>>,
}

impl Reliability {
    /// Follows every mark downstream until nothing more is reached. Citations may form cycles.
    /// Without marks, no content is read.
    pub(crate) fn trace(resolver: &Resolver<'_>) -> Self {
        let ws = resolver.ws;
        let mut found = Self::default();
        let mut entries = HashMap::new();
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
                        },
                    );
                }
                entries.insert(node, (knowledge, entry));
            }
        }
        if found.marked.is_empty() {
            return found;
        }

        let mut citing: HashMap<&str, Vec<(Node, &Reference)>> = HashMap::new();
        for knowledge in ws.knowledge() {
            for entry in &knowledge.definition.evidence {
                for reference in entry.from.refs() {
                    if let Some(target) = ws.resolve_ref(knowledge, reference) {
                        citing
                            .entry(&target.id)
                            .or_default()
                            .push((Node::of(knowledge, entry), reference));
                    }
                }
            }
        }

        let mut texts = HashMap::new();
        let mut queue: Vec<Node> = found.marked.keys().cloned().collect();
        for node in &queue {
            found
                .reached
                .insert(node.clone(), BTreeSet::from([node.clone()]));
        }
        while let Some(source) = queue.pop() {
            let Some(&(knowledge, entry)) = entries.get(&source) else {
                continue;
            };
            let origins = found.reached.get(&source).cloned().unwrap_or_default();
            for (node, reference) in citing.get(source.knowledge()).into_iter().flatten() {
                if reference.is_fixed()
                    && reference.revision() != resolver.current_snapshot(knowledge)
                {
                    found
                        .undetermined
                        .entry(node.clone())
                        .or_default()
                        .insert(reference.key());
                    continue;
                }
                let text = texts
                    .entry(source.knowledge().to_owned())
                    .or_insert_with(|| {
                        let version = resolver.current(knowledge).ok()?;
                        resolver.text(&version, None).ok()
                    });
                if !meets(resolver, entry.at.as_ref(), reference, text.as_deref()) {
                    continue;
                }
                let reached = found.reached.entry(node.clone()).or_default();
                let before = reached.len();
                reached.extend(origins.iter().cloned());
                if reached.len() > before {
                    queue.push(node.clone());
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
            .flatten()
            .filter(|origin| *origin != node)
            .filter_map(|origin| self.marked.get(origin).cloned())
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

    /// Every entry and marked entry it rests on, without an entry's own mark.
    pub(crate) fn edges(&self) -> impl Iterator<Item = (&Node, &Node)> {
        self.reached.iter().flat_map(|(node, origins)| {
            origins
                .iter()
                .filter(move |origin| *origin != node)
                .map(move |origin| (node, origin))
        })
    }
}

/// Whether a reference selects anything the marked range covers. A whole subject meets every
/// part of it. A range that cannot be found might be the marked one, so it meets it too until
/// the entry is repaired.
fn meets(
    resolver: &Resolver<'_>,
    marked: Option<&Selector>,
    reference: &Reference,
    text: Option<&str>,
) -> bool {
    let (Some(marked), Some(cited), Some(text)) = (marked, reference.selector(), text) else {
        return true;
    };
    let span = |selector| resolver.selections.select(selector, text).map(|(s, _)| s);
    match (span(marked), span(cited)) {
        (Ok(marked), Ok(cited)) => overlap(&marked, &cited),
        _ => true,
    }
}

/// Compares bytes, since values that share a line are still different values. An empty range,
/// such as an empty field, meets whatever contains it.
fn overlap(a: &Span, b: &Span) -> bool {
    let (a, b) = (&a.bytes, &b.bytes);
    let within = |x: &std::ops::Range<usize>, y: &std::ops::Range<usize>| {
        x.is_empty() && y.start <= x.start && x.end <= y.end
    };
    a.start < b.end && b.start < a.end || within(a, b) || within(b, a)
}
