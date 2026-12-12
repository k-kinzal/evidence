//! Discovery of knowledge, its relations, and the run graph of automated commands.
//!
//! Knowledge is connected by command inputs, manual citations, and the templates that
//! render definitions.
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

/// A piece of knowledge: a subject, the definition that grounds it, and its Ledger ID.
///
/// Its definition is written in its own evidence file, or rendered by a template. In both
/// cases the definition is recorded in its history; only the first has a file of its own.
#[derive(Debug, Clone)]
pub struct Knowledge {
    /// Ledger evidence id (or ephemeral placeholder before first adoption).
    pub id: String,
    /// Where the definition comes from.
    pub source: DefinitionSource,
    /// Absolute path of the document declaring the definition: its own evidence file, or
    /// the template that rendered it.
    pub evid_path: PathBuf,
    /// Absolute path of the subject.
    pub subject_path: PathBuf,
    /// Document address relative to the project root.
    pub evid_rel: String,
    /// Subject path relative to the project root.
    pub subject_rel: String,
    /// Definition used to interpret and update the subject.
    pub definition: crate::format::Definition,
    /// Worktree runtime state loaded separately from the `.evid` declaration.
    pub state: Option<State>,
    /// The subject lies outside the project root (allowed, with a warning). Such subjects
    /// are never deleted by `remove`.
    pub outside_project: bool,
    /// Resolved edges to other knowledge in the workspace.
    pub(crate) edges: Vec<Edge>,
    /// Map from declared `Reference.target` string to resolved Ledger ID.
    pub(crate) resolved_targets: BTreeMap<String, String>,
}

/// Where a definition comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DefinitionSource {
    /// Written by hand in the knowledge's own evidence file.
    File,
    /// Rendered by a template from one item of an input: generated knowledge whose content
    /// is a definition.
    Derived(crate::Derivation),
}

/// How one piece of knowledge relates to another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    /// An input of an automated command: a change is a reason to re-run it.
    Input,
    /// The template that rendered this knowledge's definition, and the input it read.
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

/// A relation from one piece of knowledge to another.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Edge {
    /// The other knowledge's resolved Ledger id.
    pub id: String,
    /// The relation.
    pub relation: Relation,
    /// Only through fixed revisions: the current version of `id` does not matter.
    pub fixed: bool,
}

struct LoadedKnowledge<'a> {
    source: DefinitionSource,
    path: &'a Path,
    id: String,
    definition: EvidenceFile,
    state: Option<State>,
    subject: PathBuf,
}

/// A node of the run graph: the automated command of one piece of knowledge.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Node {
    pub(crate) knowledge: String,
    pub(crate) command: String,
}

impl Knowledge {
    /// The grounds of a derived definition: the template, input snapshot, and item key.
    pub fn derivation(&self) -> Option<&crate::Derivation> {
        match &self.source {
            DefinitionSource::File => None,
            DefinitionSource::Derived(derivation) => Some(derivation),
        }
    }

    /// The knowledge's own evidence file, when its definition is written by hand.
    pub fn definition_path(&self) -> Option<&Path> {
        matches!(self.source, DefinitionSource::File).then_some(self.evid_path.as_path())
    }

    /// Reads the portable definition from its source.
    pub fn definition_text(&self) -> Result<String> {
        match self.definition_path() {
            Some(path) => std::fs::read_to_string(path).map_err(|e| Error::io(path, e)),
            None => crate::format::render(&self.definition).map_err(Error::Invalid),
        }
    }

    /// Directory of the evidence file (base for relative paths in options).
    pub(crate) fn evid_dir(&self) -> &Path {
        self.evid_path.parent().unwrap_or(Path::new("."))
    }

    /// Resolves a declared `Reference.target` string from this knowledge to a Ledger ID, if known.
    pub fn resolve_target<'a>(&'a self, target: &str) -> Option<&'a str> {
        self.resolved_targets.get(target).map(String::as_str)
    }

    /// Relations to other knowledge: command inputs, manual citations, and definition sources.
    /// One edge per `(id, relation)`; an edge is `fixed` when every reference behind it
    /// names a fixed revision. References to the knowledge itself are not edges.
    pub fn edges(&self) -> Vec<Edge> {
        self.edges.clone()
    }

    /// Ids of all knowledge this one relates to (any relation), deduplicated.
    pub(crate) fn dependencies(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for e in &self.edges {
            if !out.contains(&e.id) {
                out.push(e.id.clone());
            }
        }
        out
    }

    /// Ids whose *current* version matters to this knowledge (edges that are not only fixed).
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
        self.definition
            .format
            .unwrap_or_else(|| Format::from_path(&self.subject_path))
    }

    /// The loaded worktree state, or an empty default.
    pub fn state(&self) -> State {
        self.state.clone().unwrap_or_default()
    }
}

/// All knowledge of a project.
#[derive(Debug, Clone)]
pub(crate) struct Workspace {
    root: PathBuf,
    store: evidence_ledger::objects::Store,
    encryption: bool,
    knowledge: Vec<Knowledge>,
    templates: Vec<crate::Template>,
    template_index: HashMap<String, usize>,
    by_id: HashMap<String, usize>,
    by_alias: HashMap<String, usize>,
    by_subject_rel: HashMap<String, usize>,
    by_evid_rel: HashMap<String, usize>,
    by_subject_path: HashMap<PathBuf, usize>,
    by_evid_path: HashMap<PathBuf, usize>,
    definitions: HashMap<PathBuf, ObjectId>,
    /// Every successfully evaluated template, including ones without items: the input and
    /// the exact snapshot its items came from.
    pub(crate) evaluated: BTreeMap<String, (String, ObjectId)>,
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
            knowledge: Vec::new(),
            templates: Vec::new(),
            template_index: HashMap::new(),
            by_id: HashMap::new(),
            by_alias: HashMap::new(),
            by_subject_rel: HashMap::new(),
            by_evid_rel: HashMap::new(),
            by_subject_path: HashMap::new(),
            by_evid_path: HashMap::new(),
            definitions: HashMap::new(),
            evaluated: BTreeMap::new(),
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
        Self::scan(layout, issue_ids, false)
    }

    /// Include the last recorded members of templates whose item reader is unavailable.
    pub(crate) fn for_inspection(layout: &Layout) -> Result<Self> {
        Self::scan(layout, false, true)
    }

    fn scan(layout: &Layout, issue_ids: bool, inspect: bool) -> Result<Self> {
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
        let mut workspace = Self::from_paths(layout, &lock, &paths, issue_ids, inspect)?;
        // Like a file-backed directory subject, a derived checkout owns everything under it.
        let directories_of_members: Vec<_> = workspace
            .knowledge
            .iter()
            .filter(|p| p.derivation().is_some() && p.subject_path.is_dir())
            .map(|p| &p.subject_path)
            .collect();
        let count = paths.len();
        paths.retain(|path| {
            !directories_of_members
                .iter()
                .any(|dir| path.starts_with(dir))
        });
        if paths.len() != count {
            workspace = Self::from_paths(layout, &lock, &paths, issue_ids, inspect)?;
        }
        workspace.discovery_dirs = directories;
        Ok(workspace)
    }

    /// Source bytes used to read this definition: its evidence file, or the templates and
    /// editable inputs that rendered it.
    pub(crate) fn definition_revisions<'a>(
        &'a self,
        knowledge: &'a Knowledge,
    ) -> impl Iterator<Item = (&'a PathBuf, &'a ObjectId)> {
        let mut revisions = Vec::new();
        if knowledge.derivation().is_none() {
            revisions.extend(self.definitions.get_key_value(&knowledge.evid_path));
        }
        let mut source = knowledge;
        while let Some(origin) = &source.derivation() {
            if let Some(template) = self.template(&origin.template) {
                revisions.push((&template.path, &template.revision));
            }
            let Some(input) = self.get(&origin.input) else {
                break;
            };
            if input.definition.origin() == crate::format::KnowledgeOrigin::Written {
                revisions.push((&input.subject_path, &origin.snapshot));
            }
            source = input;
        }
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
        inspect: bool,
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
            if !parsed.is_valid() {
                continue;
            }
            let rel = layout.relative(path);
            if let Some(id) = lock.id_for_path(&rel)
                && parsed.declared_id().is_none_or(|explicit| {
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
            if let Some(explicit) = parsed.declared_id()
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
            if !parsed.is_valid() {
                continue;
            }
            if let Some(rev) = *revision
                && let Some(id) =
                    lock.match_moved(rev, parsed.declared_id(), &active_paths, &claimed_ids)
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
            if !parsed.is_valid() {
                continue;
            }
            let rel = layout.relative(path);
            let id = parsed
                .declared_id()
                .map_or_else(|| ephemeral_id(&rel), str::to_owned);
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
        for ((path, parsed, subject, revision), id) in parsed.iter_mut().zip(assigned) {
            let rel = layout.relative(path);
            if let (Some(document), Some(id), Some(revision)) = (&parsed.template, &id, revision) {
                ws.diagnostics
                    .extend(parsed.diagnostics.iter().cloned().map(|d| d.in_file(&rel)));
                ws.insert_template(crate::Template {
                    id: id.clone(),
                    path: path.clone(),
                    rel,
                    document: document.clone(),
                    revision: *revision,
                    input: None,
                });
                continue;
            }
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
                LoadedKnowledge {
                    source: DefinitionSource::File,
                    path,
                    id,
                    definition: file,
                    state,
                    subject,
                },
            );
        }

        ws.rebuild_edges();
        if !ws.templates.is_empty() {
            ws.expand_templates(layout, lock, &mut by_subject, inspect);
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

    /// Renders the members of every template whose input is available. A template whose
    /// input is itself rendered by another template is evaluated after it.
    fn expand_templates(
        &mut self,
        layout: &Layout,
        lock: &crate::adoption::AdoptedSubjects,
        subjects: &mut HashMap<PathBuf, String>,
        inspect: bool,
    ) {
        let mut pending: Vec<usize> = (0..self.templates.len()).collect();
        loop {
            let ready: Vec<usize> = pending
                .iter()
                .copied()
                .filter(|&i| {
                    let template = &self.templates[i];
                    self.resolve_target(template.dir(), &template.each().from.target)
                        .is_some()
                })
                .collect();
            if ready.is_empty() {
                break;
            }
            pending.retain(|i| !ready.contains(i));
            for index in ready {
                self.expand_template(index, layout, lock, subjects, inspect);
            }
        }
        for index in pending {
            let template = &self.templates[index];
            self.diagnostics.push(
                Diagnostic::error(
                    "unknown-ref",
                    format!(
                        "references unknown evidence `{}`",
                        template.each().from.target
                    ),
                )
                .in_file(&template.rel)
                .at_pointer("/each/from"),
            );
        }
    }

    fn expand_template(
        &mut self,
        index: usize,
        layout: &Layout,
        lock: &crate::adoption::AdoptedSubjects,
        subjects: &mut HashMap<PathBuf, String>,
        inspect: bool,
    ) {
        let template = &self.templates[index];
        let each = template.each();
        let Some(input) = self.resolve_target(template.dir(), &each.from.target) else {
            return;
        };
        let input_id = input.id.clone();
        let fail = |ws: &mut Self, message: String| {
            let rel = ws.templates[index].rel.clone();
            ws.diagnostics.push(
                Diagnostic::error("template", message)
                    .in_file(&rel)
                    .at_pointer("/each"),
            );
        };
        if let Some(by) = &each.by
            && layout.readers.get(by).is_none()
        {
            let id = template.id.clone();
            fail(self, format!("item reader `{by}` is not registered"));
            self.templates[index].input = Some(input_id);
            if inspect && let Some(members) = lock.members.get(&id) {
                self.insert_recorded_members(layout, lock, subjects, members);
            }
            return;
        }
        let resolver = crate::snapshot::Resolver::for_inspection(self);
        let version = match each.from.version() {
            RefVersion::Current => resolver.current(input),
            RefVersion::Revision(revision) => resolver.fixed(Some(input), revision),
        };
        let read = version.and_then(|v| Ok((resolver.bytes(&v, each.from.path())?, v)));
        let (bytes, version) = match read {
            Ok(read) => read,
            Err(error) => {
                if !matches!(error, crate::snapshot::ResolveError::NeverProduced(_)) {
                    fail(self, error.to_string());
                }
                self.templates[index].input = Some(input_id);
                return;
            }
        };
        let Some(storage) = version.storage() else {
            self.templates[index].input = Some(input_id);
            return;
        };
        let evaluated = crate::derivation::items(each, &layout.readers, &bytes)
            .and_then(|items| crate::derivation::evaluate(template, items, self, input, storage));
        let members = match evaluated {
            Ok(members) => members,
            Err(error) => {
                fail(self, error);
                self.templates[index].input = Some(input_id);
                return;
            }
        };
        let template = &mut self.templates[index];
        template.input = Some(input_id.clone());
        let (id, revision, path) = (
            template.id.clone(),
            template.revision,
            template.path.clone(),
        );
        self.evaluated
            .insert(id.clone(), (input_id.clone(), version.snapshot()));
        for member in members {
            let origin = crate::Derivation {
                template: id.clone(),
                template_revision: revision,
                input: input_id.clone(),
                snapshot: version.snapshot(),
                storage,
                key: member.key,
            };
            let state = crate::protection::load_state(
                layout,
                lock,
                &member.id,
                &path,
                &mut self.diagnostics,
            );
            self.insert(
                layout,
                subjects,
                LoadedKnowledge {
                    path: &path,
                    id: member.id,
                    definition: member.definition,
                    state,
                    subject: member.subject,
                    source: DefinitionSource::Derived(origin),
                },
            );
        }
    }

    fn insert_recorded_members(
        &mut self,
        layout: &Layout,
        lock: &crate::adoption::AdoptedSubjects,
        subjects: &mut HashMap<PathBuf, String>,
        members: &[crate::adoption::RecordedMember],
    ) {
        for member in members {
            let path = layout.root().join(&member.path);
            let parsed = document::parse(&member.definition, &path);
            self.diagnostics.extend(parsed.diagnostics);
            let Some(file) = parsed.file else { continue };
            let Some(relative) = file
                .subject
                .as_deref()
                .and_then(|rel| crate::history::subject_relative(Path::new(&member.path), rel))
            else {
                continue;
            };
            let subject = layout.root().join(relative);
            if !crate::replay::safe_subject(layout.root(), &subject) {
                self.diagnostics.push(
                    Diagnostic::error("template", "unsafe recorded member subject").in_file(&path),
                );
                continue;
            }
            let id = member.origin.member_id();
            let state =
                crate::protection::load_state(layout, lock, &id, &path, &mut self.diagnostics);
            self.insert(
                layout,
                subjects,
                LoadedKnowledge {
                    source: DefinitionSource::Derived(member.origin.clone()),
                    path: &path,
                    id,
                    definition: file,
                    state,
                    subject,
                },
            );
        }
    }

    /// Resolves a target string from knowledge whose document is in `from_evid_dir`.
    pub(crate) fn resolve_target(&self, from_evid_dir: &Path, target: &str) -> Option<&Knowledge> {
        if target.starts_with("./") || target.starts_with("../") {
            let abs = normalize(&from_evid_dir.join(target));
            return self
                .by_subject_path
                .get(&abs)
                .or_else(|| self.by_evid_path.get(&abs))
                .map(|&i| &self.knowledge[i]);
        }
        self.by_id
            .get(target)
            .or_else(|| self.by_alias.get(target))
            .or_else(|| self.by_subject_rel.get(target))
            .or_else(|| self.by_evid_rel.get(target))
            .map(|&i| &self.knowledge[i])
    }

    /// Resolves a [`Reference`] declared in `from_pair`.
    pub(crate) fn resolve_ref(
        &self,
        from_knowledge: &Knowledge,
        reference: &Reference,
    ) -> Option<&Knowledge> {
        self.resolve_target(from_knowledge.evid_dir(), &reference.target)
    }

    /// Recomputes the resolved edges and target lookup table of all knowledge.
    pub(crate) fn rebuild_edges(&mut self) {
        let count = self.knowledge.len();
        let mut all_edges = Vec::with_capacity(count);
        let mut all_targets = Vec::with_capacity(count);
        for knowledge in &self.knowledge {
            let mut edges: Vec<Edge> = Vec::new();
            let mut targets: BTreeMap<String, String> = BTreeMap::new();
            let mut add = |reference: &Reference, relation: Relation| {
                let Some(target_knowledge) = self.resolve_ref(knowledge, reference) else {
                    return;
                };
                targets.insert(reference.target.clone(), target_knowledge.id.clone());
                if target_knowledge.id == knowledge.id {
                    return;
                }
                let fixed = reference.is_fixed();
                match edges
                    .iter_mut()
                    .find(|e| e.id == target_knowledge.id && e.relation == relation)
                {
                    Some(e) => e.fixed &= fixed,
                    None => edges.push(Edge {
                        id: target_knowledge.id.clone(),
                        relation,
                        fixed,
                    }),
                }
            };
            for entry in &knowledge.definition.evidence {
                let relation = if entry.is_automated() {
                    Relation::Input
                } else {
                    Relation::Claim
                };
                for r in entry.from.refs() {
                    add(r, relation);
                }
            }
            if let Some(origin) = &knowledge.derivation() {
                for id in [&origin.template, &origin.input] {
                    if !edges
                        .iter()
                        .any(|e| &e.id == id && e.relation == Relation::Definition)
                    {
                        edges.push(Edge {
                            id: id.clone(),
                            relation: Relation::Definition,
                            fixed: true,
                        });
                    }
                }
            }
            all_edges.push(edges);
            all_targets.push(targets);
        }
        for ((knowledge, edges), targets) in
            self.knowledge.iter_mut().zip(all_edges).zip(all_targets)
        {
            knowledge.edges = edges;
            knowledge.resolved_targets = targets;
        }
    }

    /// Reports references to unknown local evidence targets and self-input cycles.
    /// A fixed revision can resolve even after its working definition is gone.
    fn check_references(&mut self) {
        let mut found = Vec::new();
        for knowledge in &self.knowledge {
            let mut reported: Vec<&str> = Vec::new();
            for entry in &knowledge.definition.evidence {
                for r in entry.from.refs() {
                    let target = self.resolve_ref(knowledge, r);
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
                            .in_file(&knowledge.evid_rel),
                        );
                    }
                    if entry.is_automated()
                        && !r.is_fixed()
                        && target.is_some_and(|t| t.id == knowledge.id)
                    {
                        found.push(
                            Diagnostic::error(
                                "self-input",
                                "an automated command cannot take the current version of its own subject as an input; use `{subject}` or a fixed revision",
                            )
                            .in_file(&knowledge.evid_rel),
                        );
                    }
                }
            }
        }
        self.diagnostics.extend(found);
    }

    /// Adds a piece of knowledge, unless its id, alias, or subject is taken.
    fn insert(
        &mut self,
        layout: &Layout,
        by_subject: &mut HashMap<PathBuf, String>,
        loaded: LoadedKnowledge<'_>,
    ) {
        let LoadedKnowledge {
            source,
            path,
            id,
            definition,
            state,
            subject,
        } = loaded;
        let rel = layout.relative(path);
        if let Some(&existing) = self.template_index.get(&id) {
            self.diagnostics.push(
                Diagnostic::error(
                    "duplicate-id",
                    format!(
                        "id `{id}` is already used by {}",
                        self.templates[existing].rel
                    ),
                )
                .in_file(&rel),
            );
            return;
        }
        if let Some(&existing) = self.by_id.get(&id) {
            self.diagnostics.push(
                Diagnostic::error(
                    "duplicate-id",
                    format!(
                        "id `{id}` is already used by {}",
                        self.knowledge[existing].evid_rel
                    ),
                )
                .in_file(&rel),
            );
            return;
        }
        if let Some(alias) = &definition.id
            && let Some(&existing) = self.template_index.get(alias)
        {
            self.diagnostics.push(
                Diagnostic::error(
                    "duplicate-id",
                    format!(
                        "id `{alias}` is already used by {}",
                        self.templates[existing].rel
                    ),
                )
                .in_file(&rel),
            );
            return;
        }
        if let Some(alias) = &definition.id
            && let Some(&existing) = self.by_alias.get(alias).or_else(|| self.by_id.get(alias))
        {
            self.diagnostics.push(
                Diagnostic::error(
                    "duplicate-id",
                    format!(
                        "id `{alias}` is already used by {}",
                        self.knowledge[existing].evid_rel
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
        let idx = self.knowledge.len();
        by_subject.insert(subject.clone(), rel.clone());
        self.by_id.insert(id.clone(), idx);
        if let Some(alias) = &definition.id {
            self.by_alias.insert(alias.clone(), idx);
        }
        self.by_subject_rel.insert(subject_rel.clone(), idx);
        self.by_subject_path.insert(subject.clone(), idx);
        // A rendered definition shares its template's document, which addresses no knowledge.
        if source == DefinitionSource::File {
            self.by_evid_rel.insert(rel.clone(), idx);
            self.by_evid_path.insert(path.to_path_buf(), idx);
        }
        self.knowledge.push(Knowledge {
            source,
            id,
            subject_rel,
            evid_path: path.to_path_buf(),
            subject_path: subject,
            evid_rel: rel,
            definition,
            state,
            outside_project,
            edges: Vec::new(),
            resolved_targets: BTreeMap::new(),
        });
    }

    /// All knowledge, in discovery order (sorted by path).
    pub(crate) fn knowledge(&self) -> &[Knowledge] {
        &self.knowledge
    }

    /// Adds a template, unless its id or alias is taken.
    fn insert_template(&mut self, template: crate::Template) {
        let names = std::iter::once(template.id.as_str()).chain(template.each().id.as_deref());
        for name in names {
            let existing = self
                .template_index
                .get(name)
                .map(|&i| self.templates[i].rel.as_str())
                .or_else(|| {
                    let i = self.by_id.get(name).or_else(|| self.by_alias.get(name))?;
                    Some(self.knowledge[*i].evid_rel.as_str())
                });
            if let Some(existing) = existing {
                self.diagnostics.push(
                    Diagnostic::error(
                        "duplicate-id",
                        format!("id `{name}` is already used by {existing}"),
                    )
                    .in_file(&template.rel),
                );
                return;
            }
        }
        let index = self.templates.len();
        self.template_index.insert(template.id.clone(), index);
        if let Some(alias) = &template.each().id {
            self.template_index.insert(alias.clone(), index);
        }
        self.template_index.insert(template.rel.clone(), index);
        self.templates.push(template);
    }

    /// All templates, in discovery order.
    pub(crate) fn templates(&self) -> &[crate::Template] {
        &self.templates
    }

    /// Looks up a template by Ledger ID, alias, or project-relative document path.
    pub(crate) fn template(&self, id: &str) -> Option<&crate::Template> {
        self.template_index.get(id).map(|&i| &self.templates[i])
    }

    /// Templates whose items come from the knowledge `id`.
    pub(crate) fn templates_reading<'a>(
        &'a self,
        id: &'a str,
    ) -> impl Iterator<Item = &'a crate::Template> + 'a {
        self.templates
            .iter()
            .filter(move |t| t.input.as_deref() == Some(id))
    }

    /// Whether a change to the knowledge `id` can change the set of definitions.
    pub(crate) fn is_template_input(&self, id: &str) -> bool {
        self.templates_reading(id).next().is_some()
    }

    pub(crate) fn at_subject_path(&self, path: &Path) -> Option<&Knowledge> {
        self.by_subject_path
            .get(path)
            .map(|&index| &self.knowledge[index])
    }

    pub(crate) fn history_id<'a>(&'a self, target: &'a str) -> &'a str {
        self.get(target)
            .map_or(target, |knowledge| knowledge.id.as_str())
    }

    /// Looks up knowledge by Ledger ID, explicit alias `id`, project-relative subject path,
    /// or project-relative `.evid` path.
    pub(crate) fn get(&self, id: &str) -> Option<&Knowledge> {
        self.by_id
            .get(id)
            .or_else(|| self.by_alias.get(id))
            .or_else(|| self.by_subject_rel.get(id))
            .or_else(|| self.by_evid_rel.get(id))
            .map(|&i| &self.knowledge[i])
    }

    pub(crate) fn get_mut(&mut self, id: &str) -> Option<&mut Knowledge> {
        let idx = self
            .by_id
            .get(id)
            .or_else(|| self.by_alias.get(id))
            .or_else(|| self.by_subject_rel.get(id))
            .or_else(|| self.by_evid_rel.get(id))
            .copied()?;
        Some(&mut self.knowledge[idx])
    }

    /// Knowledge this one relates to (any relation) that exist in the workspace.
    pub(crate) fn dependencies(&self, id: &str) -> Vec<&Knowledge> {
        self.get(id)
            .map(|p| {
                p.dependencies()
                    .iter()
                    .filter_map(|d| self.get(d))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Knowledge that relates directly to `id` (any relation).
    pub(crate) fn dependents(&self, id: &str) -> Vec<&Knowledge> {
        let Some(target) = self.get(id) else {
            return Vec::new();
        };
        let target_id = target.id.as_str();
        self.knowledge
            .iter()
            .filter(|p| p.dependencies().iter().any(|d| d == target_id))
            .collect()
    }

    /// Indexes reverse edges that follow the current version.
    pub(crate) fn current_dependents_index(&self) -> HashMap<String, Vec<&Knowledge>> {
        let mut dependents = HashMap::<_, Vec<_>>::new();
        for knowledge in &self.knowledge {
            for id in knowledge.current_dependencies() {
                dependents.entry(id).or_default().push(knowledge);
            }
        }
        dependents
    }

    /// All knowledge to which the current version of `id` matters, transitively, in discovery order.
    pub(crate) fn downstream(&self, id: &str) -> Vec<&Knowledge> {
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
        self.knowledge
            .iter()
            .filter(|p| seen.contains(p.id.as_str()))
            .collect()
    }

    /// Every automated command producer, as a node of the run graph.
    pub(crate) fn nodes(&self) -> Vec<Node> {
        self.knowledge
            .iter()
            .filter_map(|p| {
                let (_, cmd_name, cmd) = p.definition.subject_producer()?;
                cmd?;
                Some(Node {
                    knowledge: p.id.clone(),
                    command: cmd_name.to_owned(),
                })
            })
            .collect()
    }

    /// The nodes a node must run after: the subject producer of each current input.
    pub(crate) fn node_dependencies(&self, node: &Node) -> Vec<Node> {
        let Some(knowledge) = self.get(&node.knowledge) else {
            return Vec::new();
        };
        let Some((entry, _, _)) = knowledge.definition.subject_producer() else {
            return Vec::new();
        };
        let producer = |p: &Knowledge| {
            let (_, cmd_name, cmd) = p.definition.subject_producer()?;
            cmd?;
            Some(Node {
                knowledge: p.id.clone(),
                command: cmd_name.to_owned(),
            })
        };
        let mut out: Vec<Node> = Vec::new();
        for input in entry.from.refs() {
            if input.is_fixed() {
                continue;
            }
            if let Some(target) = self.resolve_ref(knowledge, input)
                && let Some(dep_node) = producer(target)
                && dep_node != *node
                && !out.contains(&dep_node)
            {
                out.push(dep_node);
            }
        }
        out
    }

    /// Run dependencies, and the producers of the inputs that rendered this definition.
    fn planning_dependencies(&self, node: &Node) -> Vec<Node> {
        let mut deps = self.node_dependencies(node);
        let mut member = self.get(&node.knowledge);
        while let Some(origin) = member.and_then(|p| p.derivation()) {
            member = self.get(&origin.input);
            if let Some((_, name, Some(_))) = member.and_then(|p| p.definition.subject_producer()) {
                let before = Node {
                    knowledge: origin.input.clone(),
                    command: name.to_owned(),
                };
                if !deps.contains(&before) {
                    deps.push(before);
                }
            }
        }
        deps
    }

    /// Produce template inputs and their prerequisites before anything that may read members.
    pub(crate) fn update_levels(&self) -> Result<std::collections::VecDeque<Vec<Node>>> {
        let levels = self.run_levels()?;
        let mut pending: Vec<_> = levels
            .iter()
            .flatten()
            .filter(|node| self.is_template_input(&node.knowledge))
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

    /// Resolves targets (ids, aliases, or paths relative to `cwd`) to knowledge.
    ///
    /// A path selects the knowledge whose subject or evidence file it names, or all knowledge under it
    /// when it is a directory.
    pub(crate) fn select(
        &self,
        layout: &Layout,
        cwd: &Path,
        targets: &[String],
    ) -> Result<Vec<&Knowledge>> {
        let mut out: Vec<&Knowledge> = Vec::new();
        for target in targets {
            let before = out.len();
            if let Some(p) = self.get(target) {
                out.push(p);
            } else if let Some(template) = self.template(target) {
                out.extend(
                    self.knowledge
                        .iter()
                        .filter(|p| p.derivation().is_some_and(|d| d.template == template.id)),
                );
            } else {
                let path = absolutize(cwd, Path::new(target));
                let path = std::fs::canonicalize(&path).unwrap_or(path);
                for p in &self.knowledge {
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
                    out.extend(self.knowledge.iter());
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

    /// Knowledge that directly follows the current version of `id`.
    pub(crate) fn current_dependents(&self, id: &str) -> Vec<&Knowledge> {
        let Some(target) = self.get(id) else {
            return Vec::new();
        };
        let target_id = target.id.as_str();
        self.knowledge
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
        let label = |n: &Node| format!("{}/{}", n.knowledge, n.command);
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
