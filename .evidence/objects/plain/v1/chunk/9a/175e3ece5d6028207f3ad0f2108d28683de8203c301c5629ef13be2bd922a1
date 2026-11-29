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
use crate::assessment::{
    self, AssessmentArchive, AssessmentFile, AssessmentMethod, AssessmentResult, CapturedClaim,
};
use crate::coverage::{self, CoverageReport, RequirementCoverage, UsageReport};
use crate::error::{Error, Result};
use crate::format::{Diagnostic, ObjectId};
use crate::history::{self, Event};
use crate::layout::{Layout, LoadedConfig};
use crate::output::PairView;
use crate::pin::{PinOptions, PinReport};
use crate::remove::{self, Removed};
use crate::status::{self, PairStatus};
use crate::store;
use crate::update::{UpdateOptions, UpdateReport};
use crate::validate;
use crate::workspace::{Pair, Workspace};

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
    /// Opens the project containing `dir` (searching parent directories).
    pub fn open(dir: &Path) -> Result<Self> {
        let cwd = std::fs::canonicalize(dir).map_err(|e| Error::io(dir, e))?;
        let layout = Layout::open(&Layout::discover(&cwd)?)?;
        Self::load(layout, cwd)
    }

    /// Opens a project for diagnostics. If configuration cannot be applied, use defaults
    /// to inspect definitions and return the configuration error alongside the project.
    pub fn open_for_status(dir: &Path) -> Result<(Self, Option<Diagnostic>)> {
        let cwd = std::fs::canonicalize(dir).map_err(|e| Error::io(dir, e))?;
        let root = Layout::discover(&cwd)?;
        match Layout::open(&root).and_then(|layout| Self::load(layout, cwd.clone())) {
            Ok(project) => Ok((project, None)),
            Err(Error::Config(message)) => {
                let project = Self::load(Layout::with_defaults(&root)?, cwd)?;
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

    fn load(layout: Layout, cwd: PathBuf) -> Result<Self> {
        let ws = Workspace::load(&layout)?;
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
        self.layout = Layout::open(self.layout.root())?;
        self.ws = Workspace::load(&self.layout)?;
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

    /// Every pair, in discovery order.
    pub fn pairs(&self) -> &[Pair] {
        self.ws.pairs()
    }

    /// The pair with this id.
    pub fn pair(&self, id: &str) -> Option<&Pair> {
        self.ws.get(id)
    }

    /// Problems found while reading evidence files (unparsable files, duplicate ids, …).
    pub fn problems(&self) -> &[Diagnostic] {
        &self.ws.diagnostics
    }

    /// Resolves ids or paths to pairs. A directory selects every pair under it; no targets
    /// selects every pair.
    pub fn select(&self, targets: &[String]) -> Result<Vec<&Pair>> {
        if targets.is_empty() {
            return Ok(self.ws.pairs().iter().collect());
        }
        self.ws.select(&self.layout, &self.cwd, targets)
    }

    /// Resolves one id or path to exactly one pair.
    pub fn find(&self, target: &str) -> Result<&Pair> {
        let pairs = self
            .ws
            .select(&self.layout, &self.cwd, &[target.to_owned()])?;
        match pairs.as_slice() {
            [one] => Ok(one),
            many => Err(Error::Invalid(format!(
                "`{target}` matches {} pairs ({}); name one id",
                many.len(),
                many.iter()
                    .map(|p| p.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))),
        }
    }

    // ---- Freshness ----

    /// Health of one pair, with reasons and per-claim status.
    pub fn status(&self, pair: &Pair) -> PairStatus {
        status::status(&self.ws, pair, self.now())
    }

    /// Health of every pair.
    pub fn statuses(&self) -> Vec<PairStatus> {
        status::statuses(&self.ws, self.now())
    }

    /// Definition, state, status, and direct neighbors of a pair.
    pub fn show(&self, pair: &Pair) -> PairView {
        PairView::new(&self.layout, &self.ws, pair, self.now())
    }

    /// Reads local assessment runs and public runs linked in this pair’s Ledger history.
    pub fn assessment_file(&self, pair: &Pair) -> Result<Option<AssessmentFile>> {
        assessment::linked_file(&self.layout, pair)
    }

    /// Opens the original run linked from this pair's assessment record.
    pub fn assessment_archive(&self, pair: &Pair, id: ObjectId) -> Result<AssessmentArchive> {
        assessment::read_archive(&self.layout, &self.ws, pair, id)
    }

    /// Seals legacy confidential runs in the discovered assessment sidecars.
    pub fn migrate_assessment_sidecars(&self) -> Result<usize> {
        assessment::migrate(&self.layout)
    }

    /// Freezes the inputs for an external evaluation of `(evidence ID, claim ID)` targets.
    pub fn capture_assessment_inputs(
        &mut self,
        targets: &[(String, String)],
    ) -> Result<Vec<CapturedClaim>> {
        assessment::capture(&self.layout, targets)
    }

    /// Stores an external assessment and attaches its results to their `.asse` sidecars.
    pub fn record_assessment(
        &mut self,
        method: AssessmentMethod,
        exchange: serde_json::Value,
        results: Vec<AssessmentResult>,
    ) -> Result<ObjectId> {
        assessment::record(&self.layout, self.now(), method, exchange, results, None)
    }

    /// Records another evaluation of the exact requests and inputs of a verified archive.
    pub fn record_assessment_replay(
        &mut self,
        target: &str,
        source: ObjectId,
        method: AssessmentMethod,
        exchange: serde_json::Value,
        results: Vec<AssessmentResult>,
    ) -> Result<ObjectId> {
        let pair = self.find(target)?;
        assessment::record(
            &self.layout,
            self.now(),
            method,
            exchange,
            results,
            Some((&pair.id, source)),
        )
    }

    /// Resolves ids or paths to pairs, each with the path inside a directory subject a path
    /// target names (`spec/proof.trion` inside the subject `spec`). No targets selects every
    /// pair.
    pub fn locate(&self, targets: &[String]) -> Result<Vec<(&Pair, Option<String>)>> {
        let mut out: Vec<(&Pair, Option<String>)> = Vec::new();
        for target in targets {
            match self
                .ws
                .select(&self.layout, &self.cwd, std::slice::from_ref(target))
            {
                Ok(pairs) => out.extend(pairs.into_iter().map(|p| (p, None))),
                Err(Error::NotFound(_)) => {
                    let path = self.cwd.join(target);
                    let path = std::fs::canonicalize(&path).unwrap_or(path);
                    let inside = self.ws.pairs().iter().find_map(|p| {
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
            out.extend(self.ws.pairs().iter().map(|p| (p, None)));
        }
        Ok(out)
    }

    /// Usage coverage: for each target (a pair, optionally limited to a path inside its
    /// directory subject), how much of its current version the references of claims select.
    /// Only claims of `from` count (every pair's when `None`); `[[scope]]` of each target
    /// says which part counts.
    pub fn usage(
        &self,
        targets: &[(&Pair, Option<String>)],
        from: Option<&[&Pair]>,
    ) -> Vec<(String, Result<UsageReport>)> {
        let uses = coverage::collect_uses(&self.ws, from);
        targets
            .iter()
            .map(|(p, within)| {
                let r = coverage::usage(
                    &self.ws,
                    p,
                    within.as_deref(),
                    &uses,
                    self.coverage_config(),
                );
                (p.id.clone(), r)
            })
            .collect()
    }

    /// The text of a file of a pair's current version (`path` inside a directory subject).
    pub fn usage_text(&self, id: &str, path: Option<&str>) -> Result<String> {
        let pair = self.find(id)?;
        let resolver = crate::snapshot::Resolver::new(&self.ws);
        let version = resolver
            .current(pair)
            .map_err(|e| Error::Invalid(e.to_string()))?;
        resolver
            .text(&version, path)
            .map_err(|e| Error::Invalid(e.to_string()))
    }

    /// IDs whose current worktree content is safe to publish.
    pub fn public_subjects(&self) -> std::collections::HashSet<&str> {
        use crate::format::{ContentMode, SnapshotStorage};
        let resolver = crate::snapshot::Resolver::new(&self.ws);
        self.pairs()
            .iter()
            .filter(|pair| {
                !pair.outside_project
                    && crate::replay::safe_subject(self.root(), &pair.subject_path)
                    && match pair.file.content_mode() {
                        ContentMode::Editable => {
                            crate::storage_policy::editable(&resolver, pair)
                                == Ok(SnapshotStorage::Plain)
                        }
                        ContentMode::Produced => {
                            let state = pair.file.state();
                            state.pending.is_none()
                                && state.content.as_ref().is_some_and(|content| {
                                    content.storage == Some(SnapshotStorage::Plain)
                                        && crate::snapshot::disk_snapshot(&pair.subject_path)
                                            == Some(content.snapshot)
                                        && pair.file.subject_writer().is_some_and(|writer| {
                                            crate::status::production_reasons(
                                                &self.ws,
                                                pair,
                                                writer,
                                                self.now(),
                                            )
                                            .iter()
                                            .all(|reason| reason.code != "storage-changed")
                                        })
                                })
                        }
                    }
            })
            .map(|pair| pair.id.as_str())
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
        let resolver = crate::snapshot::Resolver::new(&self.ws);
        let version = resolver
            .fixed(self.pair(id), revision)
            .map_err(|error| Error::Invalid(error.to_string()))?;
        if public_only && version.storage() != Some(crate::format::SnapshotStorage::Plain) {
            return Err(Error::NotFound(format!("{id}@{revision}")));
        }
        resolver
            .text(&version, path)
            .map_err(|error| Error::Invalid(error.to_string()))
    }

    /// The `[coverage]` configuration.
    pub fn coverage_config(&self) -> &crate::format::CoverageConfig {
        &self.layout.config().config.coverage
    }

    /// Line coverage of a pair's current version by its claims and primary ranges.
    pub fn coverage(&self, pair: &Pair) -> Result<CoverageReport> {
        coverage::coverage(&self.ws, pair, self.coverage_config())
    }

    /// Which requirements of a pair are satisfied, by explicit `satisfies` references: in
    /// its current version, or in `revision` (`sha256:…`).
    pub fn requirement_coverage(
        &self,
        pair: &Pair,
        revision: Option<&str>,
    ) -> Result<RequirementCoverage> {
        let revision = revision
            .map(|r| {
                r.parse::<ObjectId>()
                    .map_err(|e| Error::Invalid(format!("`{r}`: {e}")))
            })
            .transpose()?;
        coverage::requirements(&self.ws, pair, revision)
    }

    /// Committed adoptions that were interrupted and wait to be rolled forward (the next
    /// command that changes the project does it).
    pub fn pending_adoptions(&self) -> usize {
        self.layout.journal().pending()
    }

    /// Checks evidence files, programs, subject schemas, and claims of the targets (all pairs
    /// when empty).
    pub fn validate(&self, targets: &[String]) -> Result<Vec<Diagnostic>> {
        let only: Option<Vec<String>> = if targets.is_empty() {
            None
        } else {
            Some(self.select(targets)?.iter().map(|p| p.id.clone()).collect())
        };
        Ok(validate::validate(&self.layout, &self.ws, only.as_deref()))
    }

    // ---- Graph ----

    /// Direct dependencies of a pair.
    pub fn dependencies(&self, id: &str) -> Vec<&Pair> {
        self.ws.dependencies(id)
    }

    /// Direct dependents of a pair.
    pub fn dependents(&self, id: &str) -> Vec<&Pair> {
        self.ws.dependents(id)
    }

    /// Everything transitively affected by a change of a pair.
    pub fn downstream(&self, id: &str) -> Vec<&Pair> {
        self.ws.downstream(id)
    }

    // ---- History and search ----

    /// Past runs and pins of a pair, oldest first. A removed pair's history can still be
    /// read by its id.
    pub fn history(&self, target: &str) -> Result<Vec<Event>> {
        let id = match self.find(target) {
            Ok(pair) => pair.id.clone(),
            Err(_) => target.to_owned(),
        };
        history::read(&self.layout, &id)
    }

    // ---- Changes ----

    /// Fetches peer records, restores accepted snapshots, and runs due and stale pairs.
    pub fn update(&mut self, opts: &UpdateOptions) -> Result<UpdateReport> {
        self.update_with_sync(opts, &crate::distributed::SyncOptions::default())
    }

    /// Updates with explicit synchronization options.
    pub fn update_with_sync(
        &mut self,
        opts: &UpdateOptions,
        sync: &crate::distributed::SyncOptions,
    ) -> Result<UpdateReport> {
        let report = crate::distributed::update(&self.layout, &self.cwd, self.now(), opts, sync)?;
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
        let report = crate::distributed::pin(&self.layout, &self.cwd, self.now(), opts, offline)?;
        if !opts.dry_run {
            self.reload()?;
        }
        Ok(report)
    }

    /// Sends recorded versions and available shared snapshots to a named peer.
    pub fn push(&self, remote: Option<&str>) -> Result<crate::distributed::SyncReport> {
        crate::distributed::push(&self.layout, remote)
    }

    /// Reports local-only snapshots and distributed conflicts.
    pub fn distributed_status(&self) -> Result<Vec<crate::distributed::Issue>> {
        crate::distributed::status(&self.layout, &self.ws)
    }

    /// Lists the current branch and the known branch names.
    pub fn branches(&self) -> Result<(String, std::collections::BTreeSet<String>)> {
        crate::distributed::branches(&self.layout)
    }

    /// Creates or removes a local branch.
    pub fn change_branch(&self, name: &str, delete: bool) -> Result<()> {
        crate::distributed::change_branch(&self.layout, name, delete, self.now())
    }

    /// Switches the working tree to the named branch.
    pub fn switch_branch(&mut self, name: &str) -> Result<()> {
        crate::distributed::switch(&self.layout, name)?;
        self.reload()
    }

    /// Integrates versions from the named branch into the current branch.
    pub fn merge_branch(&mut self, name: &str) -> Result<Vec<crate::distributed::Issue>> {
        let result = crate::distributed::merge(&self.layout, name)?;
        self.reload()?;
        Ok(result)
    }

    /// Writes conflict markers for editing or resolves the conflict by adopting a parent.
    pub fn resolve_version(&mut self, id: &str, side: Option<&str>) -> Result<Option<ObjectId>> {
        let result = crate::distributed::resolve(&self.layout, id, side, self.now())?;
        self.reload()?;
        Ok(result)
    }

    /// Copies an earlier version into a new record.
    pub fn revert_version(&mut self, id: &str, version: Option<&str>) -> Result<ObjectId> {
        let result = crate::distributed::revert(&self.layout, id, version, self.now())?;
        self.reload()?;
        Ok(result)
    }

    /// Lists the immutable versions of one evidence ID, newest descendants first.
    pub fn version_log(
        &self,
        id: &str,
        branch: Option<&str>,
        all: bool,
    ) -> Result<Vec<crate::distributed::LogEntry>> {
        crate::distributed::log(&self.layout, id, branch, all)
    }

    /// Compares two versions, or compares a recorded version with the working tree.
    pub fn version_diff(&self, a: &str, b: Option<&str>) -> Result<crate::distributed::Difference> {
        crate::distributed::diff(&self.layout, a, b)
    }

    /// Verifies the local object and record stores.
    pub fn gc(&self) -> Result<crate::distributed::GcReport> {
        crate::distributed::gc(&self.layout)
    }

    /// Creates an evidence file and returns its path.
    pub fn add(&mut self, opts: &AddOptions) -> Result<PathBuf> {
        let path = add::add(&self.layout, &self.cwd, opts)?;
        self.reload()?;
        Ok(path)
    }

    /// Removes a pair. Refuses when others use its current version, unless `force`.
    pub fn remove(&mut self, target: &str, _keep_subject: bool, force: bool) -> Result<Removed> {
        let removed = remove::remove(&self.layout, &self.cwd, target, force)?;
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
        let mut report = self.layout.store()?.verify()?;
        let replay = self
            .layout
            .shared_objects()
            .verify_domain(evidence_ledger::Domain::Replay)?;
        report.checked += replay.checked;
        report.corrupt.extend(replay.corrupt);
        let lock = crate::lockfile::LockFile::load(&self.layout)?;
        let pins = lock.verify(&self.layout)?;
        report.checked += pins.checked;
        report.corrupt.extend(pins.corrupt);
        let mut roots = Vec::new();
        for shared in lock.shared_entries() {
            roots.extend(shared.plain);
            if let Some(replay) = shared.replay
                && !crate::replay::contains(&self.layout, &replay)
            {
                report.corrupt.push(replay.object);
            }
        }
        let plain = crate::plain::verify(&self.layout, roots)?;
        report.checked += plain.checked;
        report.corrupt.extend(plain.corrupt);
        report.corrupt.sort();
        report.corrupt.dedup();
        Ok(StoreCheck {
            checked: report.checked,
            corrupt: report.corrupt.iter().map(ToString::to_string).collect(),
        })
    }

    /// Removes objects no evidence file refers to. Snapshots referenced only by history are
    /// kept unless `drop_history`.
    pub fn prune_store(&self, drop_history: bool) -> Result<Pruned> {
        let report = store::prune(&self.layout, drop_history)?;
        Ok(Pruned {
            kept: report.kept,
            removed: report.removed.len(),
            bytes_freed: report.bytes_freed,
        })
    }

    // ---- Watching for changes ----

    /// Cheap change detector: sizes and modification times of every evidence file, subject,
    /// history file, and the directories holding them. When the value changes, call
    /// [`Project::reload`].
    pub fn fingerprint(&self) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        let mut stamp = |path: &Path| {
            if let Ok(meta) = std::fs::metadata(path) {
                meta.len().hash(&mut hasher);
                meta.modified().ok().hash(&mut hasher);
            }
        };
        let history = self.layout.history_dir();
        stamp(self.layout.root());
        stamp(&history);
        stamp(&self.layout.meta_dir().join("evidence.lock"));
        for (_, path) in self.layout.config().files() {
            stamp(path);
        }
        let mut dirs = std::collections::BTreeSet::new();
        for pair in self.ws.pairs() {
            stamp(&pair.evid_path);
            stamp(&pair.subject_path);
            stamp(&history.join(format!("{}.jsonl", pair.id)));
            if let Some(dir) = pair.evid_path.parent() {
                dirs.insert(dir.to_path_buf());
            }
        }
        for dir in &dirs {
            stamp(dir);
        }
        hasher.finish()
    }

    /// Whether this project stores peer records without a working tree for subjects.
    pub fn is_bare(&self) -> bool {
        crate::distributed::bare(self.root())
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
