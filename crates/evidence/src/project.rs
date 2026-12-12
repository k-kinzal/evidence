//! [`Project`]: the one entry point of this crate.
//!
//! A `Project` is opened once and then answers every question and performs every change.
//! Callers never deal with discovery, loading, target resolution, the clock, the project lock,
//! or the object store layout.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use jiff::Timestamp;
use serde::Serialize;

use crate::add::{self, AddOptions};
use crate::derived::DerivedRecord;
use crate::error::{Error, Result};
use crate::format::{Diagnostic, ObjectId};
use crate::graph::GraphReport;
use crate::inspection::KnowledgeView;
use crate::layout::{Layout, LoadedConfig};
use crate::pin::{PinOptions, PinReport};
use crate::remove::{self, Removed};
use crate::reproduce::{self, ReproductionReport};
use crate::status::{self, KnowledgeStatus};
use crate::store;
use crate::update::{UpdateOptions, UpdateReport};
use crate::validate;
use crate::workspace::{Knowledge, Workspace};

/// An opened Evidence project.
///
/// Relative paths in targets resolve against the directory the project was opened from.
/// Methods that change files take `&mut self`, hold the project lock while they work, and
/// leave `self` reloaded afterwards.
#[derive(Debug)]
pub struct Project {
    layout: Layout,
    ws: Workspace,
    cwd: PathBuf,
    clock: Option<Timestamp>,
}

impl Project {
    /// Holds a consistent generation for a sequence of inspection calls.
    /// When the journal requires recovery only its pending count is available.
    pub fn read_scope(dir: &Path) -> Result<evidence_ledger::journal::ReadLock> {
        let cwd = std::fs::canonicalize(dir).map_err(|e| Error::io(dir, e))?;
        let root = Layout::discover(&cwd)?;
        Ok(evidence_ledger::journal::Journal::at(root.join(".evidence")).read_lock()?)
    }

    /// Opens the project containing `dir` (searching parent directories).
    ///
    /// Fails explicitly if interrupted adoptions are pending recovery rather than silently
    /// exposing an empty workspace.
    pub fn open(dir: &Path) -> Result<Self> {
        Self::open_with_readers(dir, &crate::ItemReaders::default())
    }

    /// Open with item readers supplied by the application.
    pub fn open_with_readers(dir: &Path, readers: &crate::ItemReaders) -> Result<Self> {
        let cwd = std::fs::canonicalize(dir).map_err(|e| Error::io(dir, e))?;
        let layout = Layout::open(&Layout::discover(&cwd)?)?;
        Self::load(layout, cwd, false, readers)
    }

    /// Opens the project for a mutating operation that will immediately recover any pending
    /// interrupted adoptions under lock before proceeding.
    pub fn open_for_recovery(dir: &Path) -> Result<Self> {
        Self::open_for_recovery_with_readers(dir, &crate::ItemReaders::default())
    }

    /// Open for recovery with item readers supplied by the application.
    pub fn open_for_recovery_with_readers(
        dir: &Path,
        readers: &crate::ItemReaders,
    ) -> Result<Self> {
        let cwd = std::fs::canonicalize(dir).map_err(|e| Error::io(dir, e))?;
        let layout = Layout::open(&Layout::discover(&cwd)?)?;
        Self::load(layout, cwd, true, readers)
    }

    /// Opens a project for diagnostics. If configuration cannot be applied, uses defaults
    /// to inspect definitions and returns the configuration error alongside the project.
    /// When adoptions are pending recovery, opens with an empty workspace so `pending_adoptions()`
    /// can be reported.
    pub fn open_for_status(dir: &Path) -> Result<(Self, Option<Diagnostic>)> {
        Self::open_for_status_with_readers(dir, &crate::ItemReaders::default())
    }

    /// Open for diagnostics with item readers supplied by the application.
    pub fn open_for_status_with_readers(
        dir: &Path,
        readers: &crate::ItemReaders,
    ) -> Result<(Self, Option<Diagnostic>)> {
        let cwd = std::fs::canonicalize(dir).map_err(|e| Error::io(dir, e))?;
        let root = Layout::discover(&cwd)?;
        match Layout::open(&root).and_then(|layout| Self::load(layout, cwd.clone(), true, readers))
        {
            Ok(project) => Ok((project, None)),
            Err(Error::Config(message)) => {
                let project = Self::load(Layout::with_defaults(&root)?, cwd, true, readers)?;
                Ok((project, Some(Diagnostic::error("config", message))))
            }
            Err(error) => Err(error),
        }
    }

    /// Creates the project marker and returns the canonical root.
    pub fn initialize(dir: &Path) -> Result<PathBuf> {
        std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        Layout::create(dir)
    }

    /// Creates a project in `dir` and opens it.
    pub fn init(dir: &Path) -> Result<Self> {
        Self::open(&Self::initialize(dir)?)
    }

    fn load(
        mut layout: Layout,
        cwd: PathBuf,
        allow_pending: bool,
        readers: &crate::ItemReaders,
    ) -> Result<Self> {
        layout.readers = readers.clone();
        let guard = layout.journal().read_lock()?;
        let pending = guard.pending();
        if pending != 0 && !allow_pending {
            return Err(Error::Conflict(format!(
                "{pending} interrupted adoption(s) pending recovery; run a mutating command (such as `evidence update`) to recover"
            )));
        }
        let ws = if pending == 0 {
            Workspace::for_inspection(&layout)?
        } else {
            Workspace::empty(&layout)?
        };
        Ok(Self {
            layout,
            ws,
            cwd,
            clock: None,
        })
    }

    /// Evaluates freshness as of `now` instead of the current time (reproducible output,
    /// tests).
    #[must_use]
    pub fn at(mut self, now: Timestamp) -> Self {
        self.clock = Some(now);
        self
    }

    /// Re-reads configuration and evidence files.
    pub fn reload(&mut self) -> Result<()> {
        let refreshed = Self::load(
            Layout::open(self.layout.root())?,
            self.cwd.clone(),
            false,
            &self.layout.readers,
        )?;
        self.layout = refreshed.layout;
        self.ws = refreshed.ws;
        Ok(())
    }

    fn now(&self) -> Timestamp {
        self.clock.unwrap_or_else(Timestamp::now)
    }

    // ---- What is in the project ----

    /// Project root (canonical).
    pub fn root(&self) -> &Path {
        self.layout.root()
    }

    /// `path` relative to the root, with `/` separators.
    pub fn relative(&self, path: &Path) -> String {
        self.layout.relative(path)
    }

    /// Effective configuration and where each value came from.
    pub fn config(&self) -> &LoadedConfig {
        self.layout.config()
    }

    /// All knowledge, in discovery order.
    pub fn knowledge(&self) -> &[Knowledge] {
        self.ws.knowledge()
    }

    /// The knowledge with this id.
    pub fn get(&self, id: &str) -> Option<&Knowledge> {
        self.ws.get(id)
    }

    /// Problems found while reading evidence files (unparsable files, duplicate ids, …).
    pub fn problems(&self) -> &[Diagnostic] {
        &self.ws.diagnostics
    }

    /// Resolves ids or paths to knowledge. A directory selects all knowledge under it; no
    /// targets selects all knowledge.
    pub fn select(&self, targets: &[String]) -> Result<Vec<&Knowledge>> {
        if targets.is_empty() {
            return Ok(self.ws.knowledge().iter().collect());
        }
        self.ws.select(&self.layout, &self.cwd, targets)
    }

    /// Resolves one id or path to exactly one piece of knowledge.
    pub fn find(&self, target: &str) -> Result<&Knowledge> {
        let knowledge = self
            .ws
            .select(&self.layout, &self.cwd, &[target.to_owned()])?;
        match knowledge.as_slice() {
            [one] => Ok(one),
            many => Err(Error::Invalid(format!(
                "`{target}` matches {} subjects ({}); name one id",
                many.len(),
                many.iter()
                    .map(|p| p.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))),
        }
    }

    /// Every template of the project: documents that render definitions from the items of
    /// an input.
    pub fn templates(&self) -> &[crate::Template] {
        self.ws.templates()
    }

    /// Resolves a template by Ledger ID, alias, or project-relative document path.
    pub fn template(&self, target: &str) -> Result<&crate::Template> {
        self.ws
            .template(target)
            .ok_or_else(|| Error::NotFound(target.to_owned()))
    }

    // ---- Freshness & Reproduction ----

    /// Health of one piece of knowledge, with reasons and per-claim status.
    pub fn status(&self, knowledge: &Knowledge) -> KnowledgeStatus {
        status::status(&self.ws, knowledge, self.now())
    }

    /// Health of all knowledge.
    pub fn statuses(&self) -> Vec<KnowledgeStatus> {
        status::statuses(&self.ws, self.now())
    }

    /// Checks health and diagnostics against the same captured subject versions.
    pub fn checked_statuses(&self) -> (Vec<KnowledgeStatus>, Vec<Diagnostic>) {
        let resolver = crate::snapshot::Resolver::for_inspection(&self.ws);
        let now = self.now();
        (
            status::statuses_with(&resolver, now),
            validate::validate_with(&self.layout, &resolver, None, now),
        )
    }

    /// Re-executes recorded productions for `targets` (or all knowledge when empty) in an isolated
    /// directory and verifies whether the produced content matches the recorded content ID.
    pub fn reproduce(&self, targets: &[String]) -> Result<ReproductionReport> {
        let knowledge = self.select(targets)?;
        reproduce::reproduce(&self.layout, &self.ws, &knowledge)
    }

    /// The evidence graph, or the part of it a GQL `query` selects.
    pub fn graph(&self, query: Option<&str>) -> Result<GraphReport> {
        crate::graph::read(&self.ws, query)
    }

    /// Definition, state, status, and direct neighbors of a piece of knowledge.
    pub fn show(&self, knowledge: &Knowledge) -> KnowledgeView {
        KnowledgeView::new(&self.ws, knowledge, self.now())
    }

    /// Opens an exclusive, recoverable transaction for records derived from this graph.
    pub fn record<T>(
        &mut self,
        action: impl FnOnce(&mut crate::RecordTransaction<'_>) -> Result<T>,
    ) -> Result<T> {
        let value = crate::derived::transact(&self.layout, self.now(), action)?;
        self.reload()?;
        Ok(value)
    }

    /// Lists stored derived records for `owner` in `namespace`.
    pub fn derived_records(&self, owner: &str, namespace: &str) -> Result<Vec<DerivedRecord>> {
        crate::derived::records(&self.layout, owner, namespace)
    }

    /// Timestamp used by operations on this project.
    pub fn timestamp(&self) -> Timestamp {
        self.now()
    }

    /// Resolves ids or paths to knowledge, each with the path inside a directory subject a
    /// path target names (`spec/proof.trion` inside the subject `spec`). No targets selects
    /// all knowledge.
    pub fn locate(&self, targets: &[String]) -> Result<Vec<(&Knowledge, Option<String>)>> {
        let mut out: Vec<(&Knowledge, Option<String>)> = Vec::new();
        for target in targets {
            match self
                .ws
                .select(&self.layout, &self.cwd, std::slice::from_ref(target))
            {
                Ok(knowledge) => out.extend(knowledge.into_iter().map(|p| (p, None))),
                Err(Error::NotFound(_)) => {
                    let path = self.cwd.join(target);
                    let path = std::fs::canonicalize(&path).map_err(|e| match e.kind() {
                        std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory => {
                            Error::NotFound(target.clone())
                        }
                        _ => Error::io(&path, e),
                    })?;
                    let inside = self.ws.knowledge().iter().find_map(|p| {
                        let rel = path.strip_prefix(&p.subject_path).ok()?;
                        (p.subject_path.is_dir() && !rel.as_os_str().is_empty())
                            .then(|| (p, rel.to_string_lossy().replace('\\', "/")))
                    });
                    match inside {
                        Some((p, rel)) => out.push((p, Some(rel))),
                        None => return Err(Error::NotFound(target.clone())),
                    }
                }
                Err(e) => return Err(e),
            }
        }
        if targets.is_empty() {
            out.extend(self.ws.knowledge().iter().map(|p| (p, None)));
        }
        let mut seen = std::collections::BTreeSet::new();
        out.retain(|(knowledge, within)| seen.insert((&knowledge.id, within.clone())));
        Ok(out)
    }

    /// Resolves subject versions, files, and claim selections.
    pub fn inspect(&self) -> crate::Inspection<'_> {
        crate::Inspection::new(&self.ws, self.now())
    }

    /// IDs whose current worktree content is safe to publish.
    pub fn public_subjects(&self) -> std::collections::HashSet<&str> {
        use crate::format::KnowledgeOrigin;
        use crate::state::SnapshotStorage;
        let resolver = crate::snapshot::Resolver::new(&self.ws);
        self.knowledge()
            .iter()
            .filter(|knowledge| {
                !knowledge.outside_project
                    && crate::replay::safe_subject(self.root(), &knowledge.subject_path)
                    && match knowledge.definition.origin() {
                        KnowledgeOrigin::Written => {
                            crate::storage_policy::editable(&resolver, knowledge)
                                == Ok(SnapshotStorage::Plain)
                        }
                        KnowledgeOrigin::Generated => {
                            let state = knowledge.state();
                            state.pending.is_none()
                                && state.content.as_ref().is_some_and(|content| {
                                    content.storage == SnapshotStorage::Plain
                                        && crate::snapshot::disk_snapshot(&knowledge.subject_path)
                                            == Some(content.snapshot)
                                        && knowledge.definition.subject_producer().is_some_and(
                                            |(entry, cmd_name, cmd)| {
                                                cmd.is_some_and(|cmd| {
                                                    crate::status::command_reasons(
                                                        &self.ws,
                                                        knowledge,
                                                        entry,
                                                        cmd_name,
                                                        cmd,
                                                        self.now(),
                                                    )
                                                    .iter()
                                                    .all(|reason| reason.code != "storage-changed")
                                                })
                                            },
                                        )
                                })
                        }
                    }
            })
            .map(|knowledge| knowledge.id.as_str())
            .collect()
    }

    /// Reads a selected file at a fixed revision, with an optional public-storage requirement.
    pub fn revision_text(
        &self,
        id: &str,
        revision: crate::format::ObjectId,
        path: Option<&str>,
        public_only: bool,
    ) -> Result<String> {
        let inspect = self.inspect();
        let version = inspect.subject(id, crate::format::RefVersion::Revision(revision))?;
        if public_only && version.storage() != Some(crate::state::SnapshotStorage::Plain) {
            return Err(Error::NotFound(format!("{id}@{revision}")));
        }
        version.text(path)
    }

    /// Committed adoptions that were interrupted and wait to be rolled forward (the next
    /// command that changes the project does it).
    pub fn pending_adoptions(&self) -> usize {
        self.layout.journal().pending()
    }

    /// Checks evidence files, programs, and claims of the targets (all knowledge when empty).
    pub fn validate(&self, targets: &[String]) -> Result<Vec<Diagnostic>> {
        let only: Option<Vec<String>> = if targets.is_empty() {
            None
        } else {
            Some(self.select(targets)?.iter().map(|p| p.id.clone()).collect())
        };
        Ok(validate::validate(
            &self.layout,
            &self.ws,
            only.as_deref(),
            self.now(),
        ))
    }

    // ---- Graph ----

    /// Direct dependencies of a piece of knowledge.
    pub fn dependencies(&self, id: &str) -> Vec<&Knowledge> {
        self.ws.dependencies(id)
    }

    /// Direct dependents of a piece of knowledge.
    pub fn dependents(&self, id: &str) -> Vec<&Knowledge> {
        self.ws.dependents(id)
    }

    /// Everything transitively affected by a change of a piece of knowledge.
    pub fn downstream(&self, id: &str) -> Vec<&Knowledge> {
        self.ws.downstream(id)
    }

    // ---- Changes ----

    /// Fetches peer records, restores accepted snapshots, and runs due and stale knowledge.
    pub fn update(&mut self, opts: &UpdateOptions) -> Result<UpdateReport> {
        self.update_with_sync(opts, &crate::history::SyncOptions::default())
    }

    /// Updates with explicit synchronization options.
    pub fn update_with_sync(
        &mut self,
        opts: &UpdateOptions,
        sync: &crate::history::SyncOptions,
    ) -> Result<UpdateReport> {
        let report = crate::history::update(&self.layout, &self.cwd, self.now(), opts, sync)?;
        if !opts.dry_run {
            self.reload()?;
        }
        Ok(report)
    }

    /// Records selected pins against the versions resolved now.
    pub fn pin(&mut self, opts: &PinOptions) -> Result<PinReport> {
        self.pin_with_sync(opts, false)
    }

    /// Records pins, with an option to work offline.
    pub fn pin_with_sync(&mut self, opts: &PinOptions, offline: bool) -> Result<PinReport> {
        let report = crate::history::pin(&self.layout, &self.cwd, self.now(), opts, offline)?;
        if !opts.dry_run {
            self.reload()?;
        }
        Ok(report)
    }

    /// Sends recorded versions and available shared snapshots to a named peer.
    pub fn push(&self, remote: Option<&str>) -> Result<crate::history::SyncReport> {
        crate::history::push(&self.layout, remote)
    }

    /// Reports local-only snapshots and distributed conflicts.
    pub fn distributed_status(&self) -> Result<Vec<crate::history::SyncIssue>> {
        crate::history::status(&self.layout, &self.ws)
    }

    /// Lists the current branch and the known branch names.
    pub fn branches(&self) -> Result<(String, std::collections::BTreeSet<String>)> {
        crate::history::branches(&self.layout)
    }

    /// Creates or removes a local branch.
    pub fn change_branch(&mut self, name: &str, delete: bool) -> Result<()> {
        crate::history::change_branch(&self.layout, name, delete, self.now())?;
        self.reload()
    }

    /// Switches the working tree to the named branch.
    pub fn switch_branch(&mut self, name: &str) -> Result<()> {
        crate::history::switch(&self.layout, name)?;
        self.reload()
    }

    /// Integrates versions from the named branch into the current branch.
    pub fn merge_branch(&mut self, name: &str) -> Result<Vec<crate::history::SyncIssue>> {
        let result = crate::history::merge(&self.layout, name)?;
        self.reload()?;
        Ok(result)
    }

    /// Writes conflict markers for editing or resolves the conflict by adopting a parent.
    pub fn resolve_version(&mut self, id: &str, side: Option<&str>) -> Result<Option<ObjectId>> {
        let result = crate::history::resolve(&self.layout, id, side, self.now())?;
        self.reload()?;
        Ok(result)
    }

    /// Copies an earlier version into a new record.
    pub fn revert_version(&mut self, id: &str, version: Option<&str>) -> Result<ObjectId> {
        let result = crate::history::revert(&self.layout, id, version, self.now())?;
        self.reload()?;
        Ok(result)
    }

    /// Lists the immutable versions of one evidence ID, newest descendants first.
    pub fn version_log(
        &self,
        id: &str,
        branch: Option<&str>,
        all: bool,
    ) -> Result<Vec<crate::history::LogEntry>> {
        crate::history::log(&self.layout, self.ws.history_id(id), branch, all)
    }

    /// Compares two versions, or compares a recorded version with the working tree.
    pub fn version_diff(&self, a: &str, b: Option<&str>) -> Result<crate::history::Difference> {
        crate::history::diff(&self.layout, &self.ws, a, b)
    }

    /// Verifies and collects unreferenced objects in the local object and record stores.
    pub fn gc(&mut self) -> Result<crate::history::GcReport> {
        let report = crate::history::gc(&self.layout)?;
        self.reload()?;
        Ok(report)
    }

    /// Creates an evidence file and returns its path.
    pub fn add(&mut self, opts: &AddOptions) -> Result<PathBuf> {
        let path = add::add(&self.layout, &self.cwd, opts)?;
        self.reload()?;
        Ok(path)
    }

    /// Removes a piece of knowledge. Refuses when others use its current version, unless `force`.
    /// Set `keep_subject` to retain the worktree subjects. External subjects are always kept.
    pub fn remove(&mut self, target: &str, keep_subject: bool, force: bool) -> Result<Removed> {
        let removed = remove::remove(
            &self.layout,
            &self.cwd,
            target,
            keep_subject,
            force,
            self.now(),
        )?;
        self.reload()?;
        Ok(removed)
    }

    // ---- Snapshots and the object store ----

    /// Reads a stored snapshot: `sha256:<hex>`, or `sha256:<hex>:<path>` for a file or
    /// directory inside a directory snapshot.
    pub fn object(&self, spec: &str) -> Result<Object> {
        match self.open_object(spec)? {
            Object::File(mut file) => {
                let mut bytes = Vec::new();
                file.read_to_end(&mut bytes)
                    .map_err(|e| Error::Invalid(format!("reading {spec}: {e}")))?;
                Ok(Object::File(bytes))
            }
            Object::Directory(entries) => Ok(Object::Directory(entries)),
        }
    }

    /// Opens a file snapshot for streaming, or lists one level of a directory snapshot.
    pub fn open_object(&self, spec: &str) -> Result<Object<std::fs::File>> {
        let (id, path) = match spec.strip_prefix("sha256:").and_then(|r| r.split_once(':')) {
            Some((hex, path)) => (format!("sha256:{hex}"), path),
            None => (spec.to_owned(), ""),
        };
        let id: ObjectId = id
            .parse()
            .map_err(|e| Error::Invalid(format!("`{spec}`: {e}")))?;
        let store = self.layout.store()?;
        Ok(match store.resolve(&id, path)? {
            (evidence_ledger::objects::ObjectKind::Blob, blob) => {
                Object::File(store.open_blob(&blob)?)
            }
            (evidence_ledger::objects::ObjectKind::Tree, tree) => Object::Directory(
                store
                    .read_tree(&tree)?
                    .entries()
                    .iter()
                    .map(|e| DirEntry {
                        name: e.name.clone(),
                        directory: e.kind == evidence_ledger::objects::EntryKind::Tree,
                        snapshot: e.id.to_string(),
                    })
                    .collect(),
            ),
        })
    }

    /// A snapshot as text for comparing versions: a file's content, or for a directory one
    /// line per file (`path  short-id`), recursively.
    pub fn snapshot_text(&self, id: &str) -> Result<String> {
        let id: ObjectId = id
            .parse()
            .map_err(|e| Error::Invalid(format!("`{id}`: {e}")))?;
        let store = self.layout.store()?;
        match store.resolve(&id, "")? {
            (evidence_ledger::objects::ObjectKind::Blob, blob) => {
                Ok(String::from_utf8_lossy(&store.read_blob(&blob)?).into_owned())
            }
            (evidence_ledger::objects::ObjectKind::Tree, tree) => {
                let mut lines = Vec::new();
                list_tree(&store, &tree, "", &mut lines)?;
                Ok(lines.join("\n"))
            }
        }
    }

    /// Checks that every stored object still matches its id.
    pub fn verify_store(&self) -> Result<StoreCheck> {
        crate::history::verify(&self.layout)
    }

    /// Removes objects no evidence file refers to. Snapshots referenced only by history are
    /// kept unless `drop_history`.
    pub fn prune_store(&mut self, drop_history: bool) -> Result<Pruned> {
        let report = store::prune(&self.layout, drop_history)?;
        self.reload()?;
        Ok(Pruned {
            kept: report.kept,
            removed: report.removed.len(),
            bytes_freed: report.bytes_freed,
        })
    }

    // ---- Watching for changes ----

    /// Cheap change detector: sizes and modification times of every evidence file, subject,
    /// accepted head, and the directories holding them. When the value changes, call
    /// [`Project::reload`].
    pub fn fingerprint(&self) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        let mut stamp = |path: &Path| {
            if let Ok(meta) = std::fs::symlink_metadata(path) {
                path.hash(&mut hasher);
                meta.len().hash(&mut hasher);
                meta.modified().ok().hash(&mut hasher);
            }
        };
        let ledger = self.layout.ledger();
        let line = crate::history::current_line(&self.layout).ok();
        stamp(self.layout.root());
        stamp(self.layout.index().path());
        for (_, path) in self.layout.config().files() {
            stamp(path);
        }
        for directory in &self.ws.discovery_dirs {
            stamp(directory);
        }
        for template in self.ws.templates() {
            stamp(&template.path);
        }
        for knowledge in self.ws.knowledge() {
            stamp(&knowledge.evid_path);
            stamp(&knowledge.subject_path);
            if !knowledge.outside_project && knowledge.subject_path.is_dir() {
                let mut walk = ignore::WalkBuilder::new(&knowledge.subject_path);
                walk.standard_filters(false)
                    .sort_by_file_path(std::cmp::Ord::cmp)
                    .filter_entry(|entry| {
                        entry.depth() == 0
                            || crate::snapshot::snapshot_filter(Path::new(entry.file_name()))
                    });
                for entry in walk.build().flatten().filter(|e| e.depth() > 0) {
                    stamp(entry.path());
                }
            }
            if let Some(path) = line
                .as_ref()
                .and_then(|line| ledger.head_path(line, &knowledge.id).ok())
            {
                stamp(&path);
            }
        }
        hasher.finish()
    }

    /// Whether this project stores peer records without a working tree for subjects.
    pub fn is_bare(&self) -> bool {
        crate::history::bare(self.root())
    }
}

fn list_tree(
    store: &evidence_ledger::objects::Store,
    id: &ObjectId,
    prefix: &str,
    out: &mut Vec<String>,
) -> Result<()> {
    for entry in store.read_tree(id)?.entries() {
        let path = format!("{prefix}{}", entry.name);
        if entry.kind == evidence_ledger::objects::EntryKind::Tree {
            list_tree(store, &entry.id, &format!("{path}/"), out)?;
        } else {
            out.push(format!("{path}  {}", entry.id.short()));
        }
    }
    Ok(())
}

/// A stored snapshot, as returned by [`Project::object`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Object<B = Vec<u8>> {
    /// File content.
    File(B),
    /// Directory entries (one level).
    Directory(Vec<DirEntry>),
}

/// One entry of a directory snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DirEntry {
    /// File or directory name.
    pub name: String,
    /// Whether the entry is a directory.
    pub directory: bool,
    /// Snapshot id of the entry.
    pub snapshot: String,
}

/// Result of [`Project::verify_store`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StoreCheck {
    /// Objects checked.
    pub checked: usize,
    /// Ids of objects whose content no longer matches their id.
    pub corrupt: Vec<String>,
}

/// Result of [`Project::prune_store`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Pruned {
    /// Objects kept.
    pub kept: usize,
    /// Objects removed.
    pub removed: usize,
    /// Bytes freed.
    pub bytes_freed: u64,
}
