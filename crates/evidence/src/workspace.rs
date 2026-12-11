//! Discovery of evidence pairs, their relations, and the run graph of automated commands.
//!
//! Pairs are connected by command inputs and manual citations.
//! The run graph has one node per automated subject producer and orders runs by inputs.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use evidence_ledger::objects::ObjectId;
use serde::Serialize;

use crate::error::{Error, Result};
use crate::format::document::{self, EVID_SUFFIX};
use crate::format::{Diagnostic, EvidenceFile, Format, RefVersion, Reference};
use crate::layout::{DIR, Layout};
use crate::state::State;

const EPHEMERAL_PREFIX: &str = "ev_new_";

/// Whether an ID is an ephemeral read-only placeholder for a not-yet-adopted `.evid` file.
pub(crate) fn is_ephemeral_id(id: &str) -> bool {
    id.starts_with(EPHEMERAL_PREFIX)
}

/// Deterministic read-only placeholder ID for an untracked `.evid` file without an explicit `id`.
pub(crate) fn ephemeral_id(evid_rel: &str) -> String {
    let hex = ObjectId::of(evid_rel.as_bytes()).to_hex();
    format!("{EPHEMERAL_PREFIX}{}", &hex[..16])
}

/// A subject and its definition.
#[derive(Debug, Clone)]
pub struct Pair {
    /// Ledger evidence id (or ephemeral placeholder before first adoption).
    pub id: String,
    /// Grounds of a derived definition. A file-backed definition has no derivation.
    pub derivation: Option<crate::DefinitionDerivation>,
    /// Absolute document address, logical for a rule-derived definition.
    pub evid_path: PathBuf,
    /// Absolute path of the subject.
    pub subject_path: PathBuf,
    /// Document address relative to the project root.
    pub evid_rel: String,
    /// Subject path relative to the project root.
    pub subject_rel: String,
    /// Definition used to interpret and update the subject.
    pub file: crate::format::Definition,
    /// Worktree runtime state loaded separately from the `.evid` declaration.
    pub state: Option<State>,
    /// The subject lies outside the project root (allowed, with a warning). Such subjects
    /// are never deleted by `remove`.
    pub outside_project: bool,
    /// Resolved edges to other pairs in the workspace.
    pub(crate) edges: Vec<Edge>,
    /// Map from declared `Reference.target` string to resolved Ledger pair ID.
    pub(crate) resolved_targets: BTreeMap<String, String>,
}

/// How one pair relates to another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    /// An input of an automated command: a change is a reason to re-run it.
    Input,
    /// The rule whose subject supplied this pair's definition.
    Definition,
    /// A reference of a manual evidence entry: used to evaluate staleness, never to run anything.
    Claim,
}

impl Relation {
    /// Lowercase name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Definition => "definition",
            Self::Claim => "claim",
        }
    }
}

/// A relation from a pair to another.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Edge {
    /// The other pair's resolved Ledger id.
    pub id: String,
    /// The relation.
    pub relation: Relation,
    /// Only through fixed revisions: the current version of `id` does not matter.
    pub fixed: bool,
}

struct LoadedPair<'a> {
    derivation: Option<crate::DefinitionDerivation>,
    path: &'a Path,
    id: String,
    file: EvidenceFile,
    state: Option<State>,
    subject: PathBuf,
}

/// A node of the run graph: the automated command of one pair.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Node {
    pub(crate) pair: String,
    pub(crate) command: String,
}

impl Pair {
    /// The definition used by Core, independent of its source.
    pub fn definition(&self) -> &crate::format::Definition {
        &self.file
    }

    /// Physical document, when the definition is written in the worktree.
    pub fn definition_path(&self) -> Option<&Path> {
        self.derivation
            .is_none()
            .then_some(self.evid_path.as_path())
    }

    /// Reads the portable definition from its source.
    pub fn definition_text(&self) -> Result<String> {
        if self.derivation.is_some() {
            return crate::format::render(&self.file).map_err(Error::Invalid);
        }
        std::fs::read_to_string(&self.evid_path).map_err(|e| Error::io(&self.evid_path, e))
    }

    /// Directory of the evidence file (base for relative paths in options).
    pub(crate) fn evid_dir(&self) -> &Path {
        self.evid_path.parent().unwrap_or(Path::new("."))
    }

    /// Resolves a declared `Reference.target` string from this pair to a Ledger pair ID, if known.
    pub fn resolve_target<'a>(&'a self, target: &str) -> Option<&'a str> {
        self.resolved_targets.get(target).map(String::as_str)
    }

    /// Relations to other pairs: command inputs and manual citations.
    /// One edge per `(id, relation)`; an edge is `fixed` when every reference behind it
    /// names a fixed revision. References to the pair itself are not edges.
    pub fn edges(&self) -> Vec<Edge> {
        self.edges.clone()
    }

    /// Ids of every pair this one relates to (any relation), deduplicated.
    pub(crate) fn dependencies(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for e in &self.edges {
            if !out.contains(&e.id) {
                out.push(e.id.clone());
            }
        }
        out
    }

    /// Ids whose *current* version matters to this pair (edges that are not only fixed).
    pub(crate) fn current_dependencies(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for e in self.edges.iter().filter(|e| !e.fixed) {
            if !out.contains(&e.id) {
                out.push(e.id.clone());
            }
        }
        out
    }

    /// Format of the subject: declared in the evidence file, or inferred from its extension.
    pub fn format(&self) -> Format {
        self.file
            .format
            .unwrap_or_else(|| Format::from_path(&self.subject_path))
    }

    /// The loaded worktree state, or an empty default.
    pub fn state(&self) -> State {
        self.state.clone().unwrap_or_default()
    }
}

/// All pairs of a project.
#[derive(Debug, Clone)]
pub(crate) struct Workspace {
    root: PathBuf,
    store: evidence_ledger::objects::Store,
    encryption: bool,
    pairs: Vec<Pair>,
    by_id: HashMap<String, usize>,
    by_alias: HashMap<String, usize>,
    by_subject_rel: HashMap<String, usize>,
    by_evid_rel: HashMap<String, usize>,
    by_subject_path: HashMap<PathBuf, usize>,
    by_evid_path: HashMap<PathBuf, usize>,
    definitions: HashMap<PathBuf, ObjectId>,
    /// Every successfully evaluated collection, including empty ones.
    pub(crate) rule_snapshots: BTreeMap<String, ObjectId>,
    pub(crate) discovery_dirs: Vec<PathBuf>,
    /// Problems found while loading (parse errors, duplicate ids, unknown references, cycles).
    pub(crate) diagnostics: Vec<Diagnostic>,
}

impl Workspace {
    pub(crate) fn empty(layout: &Layout) -> Result<Self> {
        Ok(Self {
            root: layout.root().to_path_buf(),
            store: layout.store()?,
            encryption: layout.config().config.store.encryption_enabled(),
            pairs: Vec::new(),
            by_id: HashMap::new(),
            by_alias: HashMap::new(),
            by_subject_rel: HashMap::new(),
            by_evid_rel: HashMap::new(),
            by_subject_path: HashMap::new(),
            by_evid_path: HashMap::new(),
            definitions: HashMap::new(),
            rule_snapshots: BTreeMap::new(),
            discovery_dirs: Vec::new(),
            diagnostics: Vec::new(),
        })
    }

    /// Project root directory.
    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    /// Discovers and parses every evidence file of the project.
    pub(crate) fn load(layout: &Layout) -> Result<Self> {
        Self::discover(layout, false)
    }

    pub(crate) fn discover(layout: &Layout, issue_ids: bool) -> Result<Self> {
        let root = layout.root().to_path_buf();
        let lock = crate::adoption::AdoptedSubjects::load(layout)?;
        let member_directories = lock.member_directories.clone();
        let mut builder = ignore::WalkBuilder::new(&root);
        builder
            .hidden(true)
            .git_ignore(false)
            .git_global(false)
            .git_exclude(false)
            .ignore(false)
            .parents(false)
            .add_custom_ignore_filename(".evidenceignore")
            .sort_by_file_name(std::cmp::Ord::cmp);
        let patterns = &layout.config().config.discovery.ignore;
        if !patterns.is_empty() {
            let mut overrides = ignore::overrides::OverrideBuilder::new(&root);
            for p in patterns {
                overrides
                    .add(&format!("!{p}"))
                    .map_err(|e| Error::Config(format!("discovery.ignore `{p}`: {e}")))?;
            }
            builder.overrides(
                overrides
                    .build()
                    .map_err(|e| Error::Config(format!("discovery.ignore: {e}")))?,
            );
        }
        // Do not descend into the metadata directory or into directory subjects (a synced
        // repository may contain `.evid` files of its own).
        builder.filter_entry(move |entry| {
            let path = entry.path();
            if member_directories.contains(path)
                || path.file_name().is_some_and(|n| n == DIR)
                || entry.depth() > 0
                    && entry.file_type().is_some_and(|t| t.is_dir())
                    && path.join(DIR).is_dir()
            {
                return false;
            }
            true
        });

        let mut paths = Vec::new();
        let mut directories = Vec::new();
        for entry in builder.build() {
            let entry = entry.map_err(|e| Error::Invalid(format!("walking project: {e}")))?;
            let path = entry.path();
            if entry.file_type().is_some_and(|t| t.is_dir()) {
                directories.push(path.to_path_buf());
            }
            if entry.file_type().is_some_and(|t| t.is_file())
                && path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with(EVID_SUFFIX) && n.len() > EVID_SUFFIX.len())
            {
                paths.push(path.to_path_buf());
            }
        }
        let mut workspace = Self::from_paths(layout, &lock, &paths, issue_ids)?;
        // Like a file-backed directory subject, a derived checkout owns everything under it.
        let directories_of_members: Vec<_> = workspace
            .pairs
            .iter()
            .filter(|p| p.derivation.is_some() && p.subject_path.is_dir())
            .map(|p| &p.subject_path)
            .collect();
        let count = paths.len();
        paths.retain(|path| {
            !directories_of_members
                .iter()
                .any(|dir| path.starts_with(dir))
        });
        if paths.len() != count {
            workspace = Self::from_paths(layout, &lock, &paths, issue_ids)?;
        }
        workspace.discovery_dirs = directories;
        Ok(workspace)
    }

    /// Source bytes used to parse this definition.
    pub(crate) fn definition_revisions<'a>(
        &'a self,
        pair: &'a Pair,
    ) -> impl Iterator<Item = (&'a PathBuf, &'a ObjectId)> {
        let mut revisions = Vec::new();
        let mut source = pair;
        while let Some(origin) = &source.derivation {
            let Some(owner) = self.get(&origin.rule) else {
                break;
            };
            if owner.file.origin() == crate::format::KnowledgeOrigin::Written {
                revisions.push((&owner.subject_path, &origin.snapshot));
            }
            source = owner;
        }
        revisions.extend(self.definitions.get_key_value(&source.evid_path));
        revisions.into_iter()
    }

    /// The object store.
    pub(crate) fn store(&self) -> &evidence_ledger::objects::Store {
        &self.store
    }

    pub(crate) fn encryption_enabled(&self) -> bool {
        self.encryption
    }

    fn from_paths(
        layout: &Layout,
        lock: &crate::adoption::AdoptedSubjects,
        paths: &[PathBuf],
        issue_ids: bool,
    ) -> Result<Self> {
        let mut ws = Self::empty(layout)?;
        // Parse everything first: a directory subject declared by another evidence file (for
        // example a synced repository) may contain evidence files of its own, which are
        // content, not part of this project.
        let parsed: Vec<_> = paths
            .iter()
            .map(|path| {
                let (parsed, revision) = crate::protection::read_definition(path);
                if let Some(revision) = revision {
                    ws.definitions.insert(path.clone(), revision);
                }
                let mut parsed = parsed;
                let mut subject = parsed.file.as_ref().and_then(|f| subject_of(path, f));
                if subject.as_ref().is_some_and(|s| path.starts_with(s)) {
                    parsed.diagnostics.push(Diagnostic::error(
                        "subject",
                        "a subject cannot contain its own definition",
                    ));
                    subject = None;
                }
                (path, parsed, subject, revision)
            })
            .collect();
        let directory_subjects: Vec<PathBuf> = parsed
            .iter()
            .filter_map(|(_, _, s, _)| s.clone())
            .filter(|s| s.is_dir())
            .collect();
        let mut parsed: Vec<_> = parsed
            .into_iter()
            .filter(|(path, _, _, _)| !directory_subjects.iter().any(|d| path.starts_with(d)))
            .collect();

        // Determine active relative paths on disk for move-tracking.
        let active_paths: HashSet<String> = parsed
            .iter()
            .map(|(path, _, _, _)| layout.relative(path))
            .collect();
        let mut assigned: Vec<Option<String>> = vec![None; parsed.len()];
        let mut claimed_ids: HashSet<String> = HashSet::new();

        // Pass 1: exact `.evid` path match against active Ledger heads.
        for (idx, (path, parsed, _, _)) in parsed.iter().enumerate() {
            if parsed.file.is_none() {
                continue;
            }
            let rel = layout.relative(path);
            if let Some(id) = lock.id_for_path(&rel)
                && parsed
                    .file
                    .as_ref()
                    .and_then(|f| f.id.as_deref())
                    .is_none_or(|explicit| {
                        explicit == id || lock.id_for_explicit(explicit) == Some(id)
                    })
                && claimed_ids.insert(id.to_owned())
            {
                assigned[idx] = Some(id.to_owned());
            }
        }
        // Pass 2: explicit `id` match against active Ledger heads.
        for (idx, (_, parsed, _, _)) in parsed.iter().enumerate() {
            if assigned[idx].is_some() {
                continue;
            }
            if let Some(explicit) = parsed.file.as_ref().and_then(|f| f.id.as_deref())
                && let Some(id) = lock.id_for_explicit(explicit)
                && claimed_ids.insert(id.to_owned())
            {
                assigned[idx] = Some(id.to_owned());
            }
        }
        // Pass 3: move-tracking by matching definition hash against disappeared heads.
        for (idx, (_, parsed, _, revision)) in parsed.iter().enumerate() {
            if assigned[idx].is_some() {
                continue;
            }
            let Some(file) = parsed.file.as_ref() else {
                continue;
            };
            if let Some(rev) = *revision
                && let Some(id) =
                    lock.match_moved(rev, file.id.as_deref(), &active_paths, &claimed_ids)
                && claimed_ids.insert(id.clone())
            {
                assigned[idx] = Some(id);
            }
        }
        // Pass 4: brand-new untracked files use explicit `id` when declared, else an ephemeral ID.
        for (idx, (path, parsed, _, _)) in parsed.iter().enumerate() {
            if assigned[idx].is_some() {
                continue;
            }
            let Some(file) = parsed.file.as_ref() else {
                continue;
            };
            let rel = layout.relative(path);
            let id = file.id.clone().unwrap_or_else(|| ephemeral_id(&rel));
            assigned[idx] = Some(id);
        }

        if issue_ids {
            for id in assigned
                .iter_mut()
                .flatten()
                .filter(|id| is_ephemeral_id(id))
            {
                *id = evidence_ledger::issue_id("ev_")?;
            }
        }
        let mut by_subject: HashMap<PathBuf, String> = HashMap::new();
        for ((path, parsed, subject, _), id) in parsed.iter_mut().zip(assigned) {
            let rel = layout.relative(path);
            let state = match (&parsed.file, &id) {
                (Some(_), Some(id)) => {
                    crate::protection::load_state(layout, lock, id, path, &mut parsed.diagnostics)
                }
                _ => None,
            };
            ws.diagnostics
                .extend(parsed.diagnostics.iter().cloned().map(|d| d.in_file(&rel)));
            let (Some(file), Some(subject), Some(id)) = (parsed.file.clone(), subject.clone(), id)
            else {
                continue;
            };
            ws.insert(
                layout,
                &mut by_subject,
                LoadedPair {
                    derivation: None,
                    path,
                    id,
                    file,
                    state,
                    subject,
                },
            );
        }

        ws.rebuild_edges();
        if ws.pairs.iter().any(|p| p.file.definition_rule.is_some()) {
            ws.expand_rules(layout, lock, &mut by_subject)?;
            ws.rebuild_edges();
        }
        ws.check_references();
        if let Err(Error::Cycle(cycle)) = ws.run_levels() {
            ws.diagnostics.push(Diagnostic::error(
                "cycle",
                format!("command dependency cycle: {}", cycle.join(" -> ")),
            ));
        }
        Ok(ws)
    }

    fn expand_rules(
        &mut self,
        layout: &Layout,
        lock: &crate::adoption::AdoptedSubjects,
        subjects: &mut HashMap<PathBuf, String>,
    ) -> Result<()> {
        let mut index = 0;
        while index < self.pairs.len() {
            let owner = &self.pairs[index];
            index += 1;
            let Some(rule) = owner.file.definition_rule else {
                continue;
            };
            let resolver = crate::snapshot::Resolver::for_inspection(self);
            let result = resolver
                .current(owner)
                .and_then(|v| Ok((resolver.text(&v, None)?, v)));
            let (text, version) = match result {
                Ok(result) => result,
                Err(error) => {
                    if !matches!(error, crate::snapshot::ResolveError::NeverProduced(_)) {
                        self.diagnostics.push(
                            Diagnostic::error("definition-rule", error.to_string())
                                .in_file(&owner.evid_rel),
                        );
                    }
                    continue;
                }
            };
            let Some(storage) = version.storage() else {
                continue;
            };
            let members = match rule.evaluate(&text, self, owner, storage) {
                Ok(members) => members,
                Err(error) => {
                    self.diagnostics
                        .push(Diagnostic::error("definition-rule", error).in_file(&owner.evid_rel));
                    continue;
                }
            };
            let rule = owner.id.clone();
            let rule_definition = match self.definitions.get(&owner.evid_path) {
                Some(revision) => *revision,
                None => ObjectId::of(owner.definition_text()?.as_bytes()),
            };
            self.rule_snapshots.insert(rule.clone(), version.snapshot());
            for member in members {
                let origin = crate::DefinitionDerivation {
                    rule: rule.clone(),
                    rule_definition,
                    snapshot: version.snapshot(),
                    storage,
                    key: member.key,
                };
                let state = crate::protection::load_state(
                    layout,
                    lock,
                    &member.id,
                    &member.path,
                    &mut self.diagnostics,
                );
                self.insert(
                    layout,
                    subjects,
                    LoadedPair {
                        path: &member.path,
                        id: member.id,
                        file: member.file,
                        state,
                        subject: member.subject,
                        derivation: Some(origin),
                    },
                );
            }
        }
        Ok(())
    }

    /// Resolves a target string from a pair located in `from_evid_dir`.
    pub(crate) fn resolve_target(&self, from_evid_dir: &Path, target: &str) -> Option<&Pair> {
        if target.starts_with("./") || target.starts_with("../") {
            let abs = normalize(&from_evid_dir.join(target));
            return self
                .by_subject_path
                .get(&abs)
                .or_else(|| self.by_evid_path.get(&abs))
                .map(|&i| &self.pairs[i]);
        }
        self.by_id
            .get(target)
            .or_else(|| self.by_alias.get(target))
            .or_else(|| self.by_subject_rel.get(target))
            .or_else(|| self.by_evid_rel.get(target))
            .map(|&i| &self.pairs[i])
    }

    /// Resolves a [`Reference`] declared in `from_pair`.
    pub(crate) fn resolve_ref(&self, from_pair: &Pair, reference: &Reference) -> Option<&Pair> {
        self.resolve_target(from_pair.evid_dir(), &reference.target)
    }

    /// Recomputes every pair's resolved edges and target lookup table.
    pub(crate) fn rebuild_edges(&mut self) {
        let count = self.pairs.len();
        let mut all_edges = Vec::with_capacity(count);
        let mut all_targets = Vec::with_capacity(count);
        for pair in &self.pairs {
            let mut edges: Vec<Edge> = Vec::new();
            let mut targets: BTreeMap<String, String> = BTreeMap::new();
            let mut add = |reference: &Reference, relation: Relation| {
                let Some(target_pair) = self.resolve_ref(pair, reference) else {
                    return;
                };
                targets.insert(reference.target.clone(), target_pair.id.clone());
                if target_pair.id == pair.id {
                    return;
                }
                let fixed = reference.is_fixed();
                match edges
                    .iter_mut()
                    .find(|e| e.id == target_pair.id && e.relation == relation)
                {
                    Some(e) => e.fixed &= fixed,
                    None => edges.push(Edge {
                        id: target_pair.id.clone(),
                        relation,
                        fixed,
                    }),
                }
            };
            for entry in &pair.file.evidence {
                let relation = if entry.is_automated() {
                    Relation::Input
                } else {
                    Relation::Claim
                };
                for r in entry.from.refs() {
                    add(r, relation);
                }
            }
            if let Some(origin) = &pair.derivation {
                edges.push(Edge {
                    id: origin.rule.clone(),
                    relation: Relation::Definition,
                    fixed: true,
                });
            }
            all_edges.push(edges);
            all_targets.push(targets);
        }
        for ((pair, edges), targets) in self.pairs.iter_mut().zip(all_edges).zip(all_targets) {
            pair.edges = edges;
            pair.resolved_targets = targets;
        }
    }

    /// Reports references to unknown local evidence targets and self-input cycles.
    /// A fixed revision can resolve even after its working definition is gone.
    fn check_references(&mut self) {
        let mut found = Vec::new();
        for pair in &self.pairs {
            let mut reported: Vec<&str> = Vec::new();
            for entry in &pair.file.evidence {
                for r in entry.from.refs() {
                    let target = self.resolve_ref(pair, r);
                    if target.is_none()
                        && r.version() == RefVersion::Current
                        && !reported.contains(&r.target.as_str())
                    {
                        reported.push(r.target.as_str());
                        found.push(
                            Diagnostic::error(
                                "unknown-ref",
                                format!("references unknown evidence `{}`", r.target),
                            )
                            .in_file(&pair.evid_rel),
                        );
                    }
                    if entry.is_automated()
                        && !r.is_fixed()
                        && target.is_some_and(|t| t.id == pair.id)
                    {
                        found.push(
                            Diagnostic::error(
                                "self-input",
                                "an automated command cannot take the current version of its own subject as an input; use `{subject}` or a fixed revision",
                            )
                            .in_file(&pair.evid_rel),
                        );
                    }
                }
            }
        }
        self.diagnostics.extend(found);
    }

    /// Adds a pair, unless its id, alias, or subject is taken.
    fn insert(
        &mut self,
        layout: &Layout,
        by_subject: &mut HashMap<PathBuf, String>,
        loaded: LoadedPair<'_>,
    ) {
        let LoadedPair {
            derivation,
            path,
            id,
            file,
            state,
            subject,
        } = loaded;
        let rel = layout.relative(path);
        if let Some(&existing) = self.by_id.get(&id) {
            self.diagnostics.push(
                Diagnostic::error(
                    "duplicate-id",
                    format!(
                        "id `{id}` is already used by {}",
                        self.pairs[existing].evid_rel
                    ),
                )
                .in_file(&rel),
            );
            return;
        }
        if let Some(alias) = &file.id
            && let Some(&existing) = self.by_alias.get(alias).or_else(|| self.by_id.get(alias))
        {
            self.diagnostics.push(
                Diagnostic::error(
                    "duplicate-id",
                    format!(
                        "id `{alias}` is already used by {}",
                        self.pairs[existing].evid_rel
                    ),
                )
                .in_file(&rel),
            );
            return;
        }
        if let Some(other) = by_subject.get(&subject) {
            self.diagnostics.push(
                Diagnostic::error(
                    "duplicate-subject",
                    format!(
                        "{} is already described by {other}",
                        layout.relative(&subject)
                    ),
                )
                .in_file(&rel)
                .at_pointer("/subject"),
            );
            return;
        }
        let outside_project = !inside(layout.root(), &subject);
        if outside_project {
            self.diagnostics.push(
                Diagnostic::warning(
                    "subject-outside-project",
                    format!(
                        "the subject {} is outside the project: a checkout of the project \
                         alone does not contain it",
                        subject.display()
                    ),
                )
                .in_file(&rel)
                .at_pointer("/subject"),
            );
        }
        let subject_rel = layout.relative(&subject);
        let idx = self.pairs.len();
        by_subject.insert(subject.clone(), rel.clone());
        self.by_id.insert(id.clone(), idx);
        if let Some(alias) = &file.id {
            self.by_alias.insert(alias.clone(), idx);
        }
        self.by_subject_rel.insert(subject_rel.clone(), idx);
        self.by_evid_rel.insert(rel.clone(), idx);
        self.by_subject_path.insert(subject.clone(), idx);
        self.by_evid_path.insert(path.to_path_buf(), idx);
        self.pairs.push(Pair {
            derivation,
            id,
            subject_rel,
            evid_path: path.to_path_buf(),
            subject_path: subject,
            evid_rel: rel,
            file,
            state,
            outside_project,
            edges: Vec::new(),
            resolved_targets: BTreeMap::new(),
        });
    }

    /// All pairs, in discovery order (sorted by path).
    pub(crate) fn pairs(&self) -> &[Pair] {
        &self.pairs
    }

    pub(crate) fn at_subject_path(&self, path: &Path) -> Option<&Pair> {
        self.by_subject_path
            .get(path)
            .map(|&index| &self.pairs[index])
    }

    pub(crate) fn history_id<'a>(&'a self, target: &'a str) -> &'a str {
        self.get(target).map_or(target, |pair| pair.id.as_str())
    }

    /// Looks up a pair by Ledger ID, explicit alias `id`, project-relative subject path,
    /// or project-relative `.evid` path.
    pub(crate) fn get(&self, id: &str) -> Option<&Pair> {
        self.by_id
            .get(id)
            .or_else(|| self.by_alias.get(id))
            .or_else(|| self.by_subject_rel.get(id))
            .or_else(|| self.by_evid_rel.get(id))
            .map(|&i| &self.pairs[i])
    }

    pub(crate) fn get_mut(&mut self, id: &str) -> Option<&mut Pair> {
        let idx = self
            .by_id
            .get(id)
            .or_else(|| self.by_alias.get(id))
            .or_else(|| self.by_subject_rel.get(id))
            .or_else(|| self.by_evid_rel.get(id))
            .copied()?;
        Some(&mut self.pairs[idx])
    }

    /// Pairs this pair relates to (any relation) that exist in the workspace.
    pub(crate) fn dependencies(&self, id: &str) -> Vec<&Pair> {
        self.get(id)
            .map(|p| {
                p.dependencies()
                    .iter()
                    .filter_map(|d| self.get(d))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Pairs that relate directly to `id` (any relation).
    pub(crate) fn dependents(&self, id: &str) -> Vec<&Pair> {
        let Some(target) = self.get(id) else {
            return Vec::new();
        };
        let target_id = target.id.as_str();
        self.pairs
            .iter()
            .filter(|p| p.dependencies().iter().any(|d| d == target_id))
            .collect()
    }

    /// Indexes reverse edges that follow the current version.
    pub(crate) fn current_dependents_index(&self) -> HashMap<String, Vec<&Pair>> {
        let mut dependents = HashMap::<_, Vec<_>>::new();
        for pair in &self.pairs {
            for id in pair.current_dependencies() {
                dependents.entry(id).or_default().push(pair);
            }
        }
        dependents
    }

    /// Every pair whose current version of `id` matters, transitively, in discovery order.
    pub(crate) fn downstream(&self, id: &str) -> Vec<&Pair> {
        let Some(start) = self.get(id) else {
            return Vec::new();
        };
        let dependents = self.current_dependents_index();
        let mut seen = HashSet::new();
        let mut stack = vec![start.id.as_str()];
        while let Some(current) = stack.pop() {
            for dep in dependents.get(current).into_iter().flatten() {
                if seen.insert(dep.id.as_str()) {
                    stack.push(&dep.id);
                }
            }
        }
        self.pairs
            .iter()
            .filter(|p| seen.contains(p.id.as_str()))
            .collect()
    }

    /// Every automated command producer, as a node of the run graph.
    pub(crate) fn nodes(&self) -> Vec<Node> {
        self.pairs
            .iter()
            .filter_map(|p| {
                let (_, cmd_name, cmd) = p.file.subject_producer()?;
                cmd?;
                Some(Node {
                    pair: p.id.clone(),
                    command: cmd_name.to_owned(),
                })
            })
            .collect()
    }

    /// The nodes a node must run after: the subject producer of each current input.
    pub(crate) fn node_dependencies(&self, node: &Node) -> Vec<Node> {
        let Some(pair) = self.get(&node.pair) else {
            return Vec::new();
        };
        let Some((entry, _, _)) = pair.file.subject_producer() else {
            return Vec::new();
        };
        let producer = |p: &Pair| {
            let (_, cmd_name, cmd) = p.file.subject_producer()?;
            cmd?;
            Some(Node {
                pair: p.id.clone(),
                command: cmd_name.to_owned(),
            })
        };
        let mut out: Vec<Node> = Vec::new();
        for input in entry.from.refs() {
            if input.is_fixed() {
                continue;
            }
            if let Some(target) = self.resolve_ref(pair, input)
                && let Some(dep_node) = producer(target)
                && dep_node != *node
                && !out.contains(&dep_node)
            {
                out.push(dep_node);
            }
        }
        out
    }

    fn planning_dependencies(&self, node: &Node) -> Vec<Node> {
        let mut deps = self.node_dependencies(node);
        let mut member = self.get(&node.pair);
        while let Some(rule) = member.and_then(|p| p.derivation.as_ref()) {
            member = self.get(&rule.rule);
            if let Some((_, name, Some(_))) = member.and_then(|p| p.file.subject_producer()) {
                let before = Node {
                    pair: rule.rule.clone(),
                    command: name.to_owned(),
                };
                if !deps.contains(&before) {
                    deps.push(before);
                }
            }
        }
        deps
    }

    /// Evaluate known rule producers and their prerequisites before consumers of new members.
    pub(crate) fn update_levels(&self) -> Result<std::collections::VecDeque<Vec<Node>>> {
        let levels = self.run_levels()?;
        let mut pending: Vec<_> = levels
            .iter()
            .flatten()
            .filter(|node| {
                self.get(&node.pair)
                    .is_some_and(|p| p.file.definition_rule.is_some())
            })
            .cloned()
            .collect();
        if pending.is_empty() {
            return Ok(levels.into());
        }
        let mut priority = HashSet::new();
        while let Some(node) = pending.pop() {
            if priority.insert(node.clone()) {
                pending.extend(self.planning_dependencies(&node));
            }
        }
        let mut first = std::collections::VecDeque::new();
        let mut rest = Vec::new();
        for level in levels {
            let (rules, others): (Vec<_>, Vec<_>) =
                level.into_iter().partition(|n| priority.contains(n));
            if !rules.is_empty() {
                first.push_back(rules);
            }
            if !others.is_empty() {
                rest.push(others);
            }
        }
        first.extend(rest);
        Ok(first)
    }

    /// Commands grouped by depth in the run graph: level 0 depends on nothing, level n
    /// only on lower levels. Nodes within a level are independent. Fails on cycles.
    pub(crate) fn run_levels(&self) -> Result<Vec<Vec<Node>>> {
        let nodes = self.nodes();
        let deps: BTreeMap<Node, Vec<Node>> = nodes
            .iter()
            .map(|n| (n.clone(), self.planning_dependencies(n)))
            .collect();
        let mut indegree: BTreeMap<&Node, usize> = deps.iter().map(|(n, d)| (n, d.len())).collect();
        let mut levels: Vec<Vec<Node>> = Vec::new();
        let mut done = 0;
        let mut current: Vec<&Node> = indegree
            .iter()
            .filter(|(_, d)| **d == 0)
            .map(|(n, _)| *n)
            .collect();
        while !current.is_empty() {
            done += current.len();
            let mut next: Vec<&Node> = Vec::new();
            for n in &current {
                for (m, d) in &deps {
                    if d.contains(n)
                        && let Some(k) = indegree.get_mut(m)
                    {
                        *k -= 1;
                        if *k == 0 {
                            next.push(m);
                        }
                    }
                }
            }
            levels.push(current.iter().map(|n| (*n).clone()).collect());
            next.sort_unstable();
            next.dedup();
            current = next;
        }
        if done < nodes.len() {
            return Err(Error::Cycle(find_cycle(&deps)));
        }
        Ok(levels)
    }

    /// Resolves targets (ids, aliases, or paths relative to `cwd`) to pairs.
    ///
    /// A path selects the pair whose subject or evidence file it names, or every pair under it
    /// when it is a directory.
    pub(crate) fn select(
        &self,
        layout: &Layout,
        cwd: &Path,
        targets: &[String],
    ) -> Result<Vec<&Pair>> {
        let mut out: Vec<&Pair> = Vec::new();
        for target in targets {
            let before = out.len();
            if let Some(p) = self.get(target) {
                out.push(p);
            } else {
                let path = absolutize(cwd, Path::new(target));
                let path = std::fs::canonicalize(&path).unwrap_or(path);
                for p in &self.pairs {
                    let hit = p.subject_path == path
                        || p.evid_path == path
                        || p.subject_path.starts_with(&path)
                            && path.is_dir()
                            && path != p.subject_path
                        || p.evid_path.starts_with(&path) && path.is_dir();
                    if hit {
                        out.push(p);
                    }
                }
                if path == layout.root() {
                    out.extend(self.pairs.iter());
                }
            }
            if out.len() == before {
                return Err(Error::NotFound(target.clone()));
            }
        }
        let mut seen = HashSet::new();
        out.retain(|p| seen.insert(p.id.clone()));
        Ok(out)
    }

    /// Pairs that directly follow the current version of `id`.
    pub(crate) fn current_dependents(&self, id: &str) -> Vec<&Pair> {
        let Some(target) = self.get(id) else {
            return Vec::new();
        };
        let target_id = target.id.as_str();
        self.pairs
            .iter()
            .filter(|p| p.current_dependencies().iter().any(|d| d == target_id))
            .collect()
    }
}

fn find_cycle(deps: &BTreeMap<Node, Vec<Node>>) -> Vec<String> {
    fn visit<'a>(
        deps: &'a BTreeMap<Node, Vec<Node>>,
        node: &'a Node,
        stack: &mut Vec<&'a Node>,
        done: &mut HashSet<&'a Node>,
    ) -> Option<Vec<String>> {
        let label = |n: &Node| format!("{}/{}", n.pair, n.command);
        if let Some(pos) = stack.iter().position(|s| *s == node) {
            let mut cycle: Vec<String> = stack[pos..].iter().map(|n| label(n)).collect();
            cycle.push(label(node));
            return Some(cycle);
        }
        if !done.insert(node) {
            return None;
        }
        stack.push(node);
        for dep in deps.get(node).into_iter().flatten() {
            if let Some(c) = visit(deps, dep, stack, done) {
                return Some(c);
            }
        }
        stack.pop();
        None
    }
    let mut done = HashSet::new();
    for n in deps.keys() {
        if let Some(c) = visit(deps, n, &mut Vec::new(), &mut done) {
            return c;
        }
    }
    Vec::new()
}

/// Where the subject of the evidence file at `evid_path` lives: its declared `subject`
/// (relative to the evidence file's directory), or the sidecar default.
pub(crate) fn subject_of(evid_path: &Path, file: &EvidenceFile) -> Option<PathBuf> {
    match &file.subject {
        None => document::subject_path(evid_path),
        Some(declared) => Some(normalize(&evid_path.parent()?.join(declared))),
    }
}

/// Whether `path` lies inside `root` (also through a symlinked parent directory).
pub(crate) fn inside(root: &Path, path: &Path) -> bool {
    path.starts_with(root)
        || path
            .parent()
            .and_then(|p| std::fs::canonicalize(p).ok())
            .is_some_and(|p| p.starts_with(root))
}

/// Resolves `.` and `..` without touching the file system (the subject may not exist yet).
pub(crate) fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                if !out.pop() {
                    out.push(component);
                }
            }
            c => out.push(c),
        }
    }
    out
}

fn absolutize(cwd: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        normalize(path)
    } else {
        normalize(&cwd.join(path))
    }
}
