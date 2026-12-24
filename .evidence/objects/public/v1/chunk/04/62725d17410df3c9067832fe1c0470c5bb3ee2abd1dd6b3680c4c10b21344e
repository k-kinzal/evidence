//! Programmatic access to Evidence projects and independently registered extensions.
#![warn(missing_docs)]

mod extensions;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use evidence::Project;
pub use evidence::format::{
    Definition, Diagnostic, Each, Evidence, KnowledgeOrigin, ObjectId, RefVersion, Reference,
    Selector, Severity, TemplateDocument,
};
pub use evidence::state::{PendingSource, RunStatus, SnapshotStorage};
pub use evidence::{
    AddOptions, ClaimState, CommandStatus, Currency, Derivation, Difference, Edge, Error,
    Extension, GcReport, ItemReader, ItemReaders, Knowledge, KnowledgeReproduction,
    KnowledgeStatus, KnowledgeView, Layer, LoadedConfig, LogEntry, Object, PinOptions, PinReport,
    Record, RecordKind, Relation, Removed, Reproducibility, ReproductionReport, Result, Scaffold,
    StoreCheck, SubjectSnapshot, SyncIssue, SyncOptions, SyncReport, Template, UpdateOptions,
    UpdateReport,
};
use extensions::ExtensionRegistry;
pub use extensions::{ExtensionCallError, ExtensionHandle, RegistrationError};
use serde::Serialize;

/// Access to the Evidence project containing a directory and to caller-registered extensions.
///
/// Applications use Client operations and snapshots. Only the implementation opens Core's project.
///
/// ```compile_fail
/// use evidence_client::Project;
/// ```
#[derive(Debug)]
pub struct Client {
    directory: PathBuf,
    extensions: ExtensionRegistry,
    readers: ItemReaders,
}

/// Read-only snapshot of a project's workspace metadata, knowledge, branches, and configuration.
#[derive(Debug)]
pub struct ProjectSnapshot {
    /// Canonical project root directory.
    pub root: PathBuf,
    /// Whether this project is a bare peer without a working copy.
    pub bare: bool,
    /// Active branch name.
    pub branch: String,
    /// All known branch names.
    pub branches: BTreeSet<String>,
    /// Loaded knowledge in discovery order.
    pub knowledge: Vec<Knowledge>,
    /// Template documents, including those with no current members.
    pub templates: Vec<Template>,
    /// Diagnostics found while discovering and parsing definitions.
    pub problems: Vec<Diagnostic>,
    /// Configuration error when project configuration fell back to defaults.
    pub config_error: Option<Diagnostic>,
    /// Effective configuration with value origins.
    pub config: LoadedConfig,
    /// Number of interrupted adoptions waiting for recovery.
    pub pending_adoptions: usize,
}

impl Client {
    /// Use this directory for discovery and relative paths. Operations open projects on demand.
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        Self {
            directory: directory.into(),
            extensions: ExtensionRegistry::default(),
            readers: ItemReaders::default(),
        }
    }

    /// Item readers available to templates of projects opened by this client.
    pub fn item_readers_mut(&mut self) -> &mut ItemReaders {
        &mut self.readers
    }

    /// Directory selected for this client.
    pub fn directory(&self) -> &Path {
        &self.directory
    }

    fn open_project(&self) -> Result<Project> {
        Project::open_with_readers(&self.directory, &self.readers)
    }

    fn open_project_for_recovery(&self) -> Result<Project> {
        Project::open_for_recovery_with_readers(&self.directory, &self.readers)
    }

    fn open_project_for_status(&self) -> Result<(Project, Option<Diagnostic>)> {
        Project::open_for_status_with_readers(&self.directory, &self.readers)
    }

    /// Load a read-only snapshot of the project's knowledge, branches, and effective configuration,
    /// tolerating invalid configuration files and pending adoptions.
    pub fn snapshot(&self) -> Result<ProjectSnapshot> {
        let (project, config_error) = self.open_project_for_status()?;
        let (branch, branches) = project.branches()?;
        Ok(ProjectSnapshot {
            root: project.root().to_owned(),
            bare: project.is_bare(),
            branch,
            branches,
            knowledge: project.knowledge().to_vec(),
            templates: project.templates().to_vec(),
            problems: project.problems().to_vec(),
            config_error,
            config: project.config().clone(),
            pending_adoptions: project.pending_adoptions(),
        })
    }

    /// Return status for every piece of knowledge in the project, including `ok` ones.
    pub fn all_statuses(&self) -> Result<Vec<KnowledgeStatus>> {
        let (project, _) = self.open_project_for_status()?;
        Ok(project.statuses())
    }

    /// Return findings from the distributed record store.
    pub fn distributed_status(&self) -> Result<Vec<SyncIssue>> {
        let (project, _) = self.open_project_for_status()?;
        project.distributed_status()
    }

    /// Return all knowledge transitively downstream of `id`.
    pub fn downstream(&self, id: &str) -> Result<Vec<Knowledge>> {
        let (project, _) = self.open_project_for_status()?;
        Ok(project.downstream(id).into_iter().cloned().collect())
    }

    /// Read text from a subject (current or fixed revision), optionally narrowed by path and selector.
    pub fn excerpt(
        &self,
        id: &str,
        revision: Option<ObjectId>,
        path: Option<&str>,
        selector: Option<&Selector>,
    ) -> Result<String> {
        let project = self.open_project()?;
        let text = match revision {
            Some(rev) => project.revision_text(id, rev, path, false)?,
            None => project
                .inspect()
                .subject(id, RefVersion::Current)?
                .text(path)?,
        };
        match selector {
            Some(sel) => sel
                .extract(&text)
                .map(str::to_owned)
                .map_err(|e| Error::Invalid(e.to_string())),
            None => Ok(text),
        }
    }

    /// Initialize a worktree or a bare peer and return its canonical root.
    pub fn initialize(&self, path: Option<&Path>, bare: bool) -> Result<PathBuf> {
        let path = self.directory.join(path.unwrap_or_else(|| Path::new("")));
        if bare {
            evidence::initialize_bare(&path)
        } else {
            Project::initialize(&path)
        }
    }

    /// Create a worktree from a peer, returning its root and initial update report.
    pub fn clone_peer(
        &self,
        remote: &str,
        destination: Option<&Path>,
    ) -> Result<(PathBuf, UpdateReport)> {
        evidence::clone_peer_with_readers(&self.directory, remote, destination, &self.readers)
    }

    /// Inspect knowledge that needs attention, validation diagnostics, and pending changes.
    pub fn status(&self) -> Result<StatusReport> {
        let mut report = self.checked_statuses()?;
        report
            .knowledge
            .retain(|status| status.currency != Currency::Ok);
        Ok(report)
    }

    /// Inspect every subject and its diagnostics in one project read. Interrupted
    /// adoptions leave `knowledge` empty and `pending_adoptions` positive.
    pub fn checked_statuses(&self) -> Result<StatusReport> {
        let guard = Project::read_scope(&self.directory)?;
        if guard.pending() != 0 {
            return Ok(StatusReport {
                pending_adoptions: guard.pending(),
                knowledge: vec![],
                diagnostics: vec![],
                distributed: vec![],
                unreliable: vec![],
            });
        }
        let (project, config_error) = self.open_project_for_status()?;
        let (knowledge, mut diagnostics) = project.checked_statuses();
        if !diagnostics.iter().any(|diagnostic| {
            matches!(diagnostic.code, "config" | "toml")
                && diagnostic
                    .file
                    .as_ref()
                    .is_some_and(|path| path.extension().is_some_and(|ext| ext == "toml"))
        }) {
            diagnostics.extend(config_error);
        }
        let inspect = project.inspect();
        let unreliable = project
            .knowledge()
            .iter()
            .flat_map(|knowledge| inspect.unreliable(knowledge))
            .collect();
        Ok(StatusReport {
            unreliable,
            knowledge,
            diagnostics,
            pending_adoptions: project.pending_adoptions(),
            distributed: project.distributed_status()?,
        })
    }

    /// Recover, restore, and refresh evidence in dependency order.
    pub fn update(&self, options: &UpdateOptions, sync: &SyncOptions) -> Result<UpdateReport> {
        self.open_project_for_recovery()?
            .update_with_sync(options, sync)
    }

    /// Record the selected subjects and claims without running productions.
    pub fn pin(&self, options: &PinOptions, offline: bool) -> Result<PinReport> {
        self.open_project_for_recovery()?
            .pin_with_sync(options, offline)
    }

    /// Re-execute recorded productions in an isolated environment and verify content identity.
    pub fn reproduce(&self, targets: &[String]) -> Result<ReproductionReport> {
        let guard = Project::read_scope(&self.directory)?;
        if guard.pending() != 0 {
            return Err(Error::Conflict("worktree recovery is pending".into()));
        }
        self.open_project()?.reproduce(targets)
    }

    /// Send recorded versions and shared objects to a configured peer.
    pub fn push(&self, remote: Option<&str>) -> Result<SyncReport> {
        self.open_project()?.push(remote)
    }

    /// List the current branch and all known branch names.
    pub fn branches(&self) -> Result<(String, BTreeSet<String>)> {
        let guard = Project::read_scope(&self.directory)?;
        if guard.pending() != 0 {
            return Err(Error::Conflict("worktree recovery is pending".into()));
        }
        self.open_project()?.branches()
    }

    /// Create or delete a local branch.
    pub fn change_branch(&self, name: &str, delete: bool) -> Result<()> {
        self.open_project_for_recovery()?
            .change_branch(name, delete)
    }

    /// Switch the worktree to `branch`.
    pub fn switch_branch(&self, branch: &str) -> Result<()> {
        self.open_project_for_recovery()?.switch_branch(branch)
    }

    /// Integrate `branch` into the current branch.
    pub fn merge_branch(&self, branch: &str) -> Result<Vec<SyncIssue>> {
        self.open_project_for_recovery()?.merge_branch(branch)
    }

    /// Write conflict markers or resolve a conflict by taking a recorded side.
    pub fn resolve_version(&self, id: &str, take: Option<&str>) -> Result<Option<ObjectId>> {
        self.open_project_for_recovery()?.resolve_version(id, take)
    }

    /// Restore an earlier version by recording a new version. Accepts `id` or `id@version`.
    pub fn revert_version(&self, target: &str) -> Result<(String, ObjectId)> {
        let (id, version) = target
            .rsplit_once('@')
            .map_or((target, None), |(id, version)| (id, Some(version)));
        let created = self
            .open_project_for_recovery()?
            .revert_version(id, version)?;
        Ok((id.to_owned(), created))
    }

    /// Show the version history of an evidence ID.
    pub fn version_log(&self, id: &str, branch: Option<&str>, all: bool) -> Result<Vec<LogEntry>> {
        let guard = Project::read_scope(&self.directory)?;
        if guard.pending() != 0 {
            return Err(Error::Conflict("worktree recovery is pending".into()));
        }
        self.open_project()?.version_log(id, branch, all)
    }

    /// Compare recorded versions or a version and the worktree.
    pub fn version_diff(&self, a: &str, b: Option<&str>) -> Result<Difference> {
        let guard = Project::read_scope(&self.directory)?;
        if guard.pending() != 0 {
            return Err(Error::Conflict("worktree recovery is pending".into()));
        }
        self.open_project()?.version_diff(a, b)
    }

    /// Verify and clean up the local object store.
    pub fn gc(&self) -> Result<GcReport> {
        self.open_project_for_recovery()?.gc()
    }

    /// Verify integrity of the local object store without pruning.
    pub fn verify_store(&self) -> Result<evidence::StoreCheck> {
        self.open_project()?.verify_store()
    }

    /// Read a stored snapshot object by its hex content ID.
    pub fn object(&self, id: &str) -> Result<Object> {
        self.open_project()?.object(id)
    }

    /// Compute freshness status for a single piece of knowledge by ID or path.
    pub fn knowledge_status(&self, target: &str) -> Result<KnowledgeStatus> {
        let project = self.open_project()?;
        let knowledge = project.find(target)?;
        Ok(project.status(knowledge))
    }

    /// Add a new evidence definition.
    pub fn add(&self, options: &AddOptions) -> Result<PathBuf> {
        self.open_project()?.add(options)
    }

    /// Remove an evidence definition (and optionally its subject).
    pub fn remove(&self, id: &str, delete_subject: bool, force: bool) -> Result<Removed> {
        self.open_project()?.remove(id, !delete_subject, force)
    }

    /// Return a read-only view of one piece of knowledge.
    pub fn show(&self, target: &str) -> Result<KnowledgeView> {
        let (project, _) = self.open_project_for_status()?;
        let knowledge = project.find(target)?;
        Ok(project.show(knowledge))
    }

    /// Validate all or selected knowledge.
    pub fn validate(&self, targets: &[String]) -> Result<Vec<Diagnostic>> {
        let (project, _) = self.open_project_for_status()?;
        project.validate(targets)
    }

    fn load_config(&self, strict: bool) -> Result<(LoadedConfig, bool)> {
        match self.open_project_for_status() {
            Ok((_, Some(error))) if strict => Err(Error::Invalid(error.message)),
            Ok((project, _)) => Ok((project.config().clone(), true)),
            Err(Error::NoProject(_)) => Ok((LoadedConfig::global()?, false)),
            Err(error) => Err(error),
        }
    }

    /// Return all effective configuration entries with their origins.
    pub fn config_list(&self) -> Result<Vec<(String, serde_json::Value, String)>> {
        let (loaded, _) = self.load_config(true)?;
        Ok(loaded.entries())
    }

    /// Read one effective configuration value by dotted key.
    pub fn config_get(&self, key: &str) -> Result<Option<serde_json::Value>> {
        let (loaded, _) = self.load_config(true)?;
        Ok(loaded.get(key))
    }

    /// Write a configuration value into the selected layer.
    pub fn config_set(&self, layer: Layer, key: &str, value: &str) -> Result<PathBuf> {
        let (loaded, in_project) = self.load_config(false)?;
        if !in_project && layer != Layer::Global {
            return Err(Error::Invalid(
                "not inside an evidence project; use --global".into(),
            ));
        }
        loaded.set(layer, key, value)
    }

    /// Return configuration file paths and whether each file exists.
    pub fn config_paths(&self) -> Result<Vec<(Layer, PathBuf, bool)>> {
        let (loaded, _) = self.load_config(false)?;
        Ok(loaded
            .files()
            .iter()
            .map(|(layer, path)| (*layer, path.clone(), path.is_file()))
            .collect())
    }
}

/// Read-only findings from a status inspection.
#[derive(Debug, Serialize)]
pub struct StatusReport {
    /// Inspected knowledge. [`Client::status`] omits entries whose status is `ok`.
    pub knowledge: Vec<KnowledgeStatus>,
    /// Diagnostics for project configuration and definitions.
    pub diagnostics: Vec<Diagnostic>,
    /// Number of interrupted adoptions that the next update will complete.
    pub pending_adoptions: usize,
    /// Findings from the distributed record store.
    pub distributed: Vec<SyncIssue>,
    /// Entries marked `unreliable`, and entries that rest on one, whatever their health.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unreliable: Vec<evidence::UnreliableEntry>,
}

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
