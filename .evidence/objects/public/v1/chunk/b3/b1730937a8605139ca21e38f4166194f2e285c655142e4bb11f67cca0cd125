//! Programmatic access to Evidence projects and independently registered extensions.
#![warn(missing_docs)]

mod extensions;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub use evidence::distributed::{
    Difference, GcReport, Issue, LogEntry, Record, RecordKind, SyncOptions, SyncReport,
};
pub use evidence::format::{
    ContentMode, Diagnostic, ObjectId, RefVersion, Reference, RunStatus, Selector, Severity,
    SnapshotStorage,
};
pub use evidence::{
    AddOptions, ClaimHealth, Edge, Error, Extension, Health, Layer, LoadedConfig, Object, Pair,
    PairStatus, PairView, PinOptions, PinReport, Project, Relation, Removed, ReproductionOutcome,
    ReproductionReport, Result, Template, UpdateOptions, UpdateReport,
};
use extensions::RegisteredExtensions;
pub use extensions::{ExtensionCallError, ExtensionHandle, ExtensionRegistry, RegistrationError};
use serde::Serialize;

/// Access to the Evidence project containing a directory and to caller-registered extensions.
#[derive(Debug)]
pub struct Client {
    directory: PathBuf,
    registered: RegisteredExtensions,
}

/// Optional filters applied to [`Client::version_diff`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiffFilter {
    /// Show only definition changes.
    pub definition: bool,
    /// Show only subject changes.
    pub subject: bool,
    /// Show only changed section summaries.
    pub stat: bool,
}

impl Client {
    /// Use this directory for discovery and relative paths. Operations open projects on demand.
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        Self {
            directory: directory.into(),
            registered: RegisteredExtensions::default(),
        }
    }

    /// Directory selected for this client.
    pub fn directory(&self) -> &Path {
        &self.directory
    }

    /// Open a project for direct in-process inspection (for example, to pass into registered extensions).
    pub fn project(&self) -> Result<Project> {
        Project::open(&self.directory)
    }

    /// Open a project for inspection even when configuration is invalid.
    pub fn project_for_status(&self) -> Result<(Project, Option<Diagnostic>)> {
        Project::open_for_status(&self.directory)
    }

    /// Initialize a worktree or a bare peer and return its canonical root.
    pub fn initialize(&self, path: Option<&Path>, bare: bool) -> Result<PathBuf> {
        let path = self.directory.join(path.unwrap_or_else(|| Path::new("")));
        if bare {
            evidence::distributed::initialize_bare(&path)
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
        evidence::distributed::clone_peer(&self.directory, remote, destination)
    }

    /// Inspect pairs that need attention, validation diagnostics, and pending changes.
    pub fn status(&self) -> Result<StatusReport> {
        let guard = Project::read_scope(&self.directory)?;
        if guard.pending() != 0 {
            return Ok(StatusReport {
                pending_adoptions: guard.pending(),
                pairs: vec![],
                diagnostics: vec![],
                distributed: vec![],
            });
        }
        let (project, config_error) = self.project_for_status()?;
        let (statuses, mut diagnostics) = project.checked_statuses();
        let pairs = statuses
            .into_iter()
            .filter(|status| status.health != Health::Ok)
            .collect();
        if !diagnostics.iter().any(|diagnostic| {
            matches!(diagnostic.code, "config" | "toml")
                && diagnostic
                    .file
                    .as_ref()
                    .is_some_and(|path| path.extension().is_some_and(|ext| ext == "toml"))
        }) {
            diagnostics.extend(config_error);
        }
        Ok(StatusReport {
            pairs,
            diagnostics,
            pending_adoptions: project.pending_adoptions(),
            distributed: project.distributed_status()?,
        })
    }

    /// Recover, restore, and refresh evidence in dependency order.
    pub fn update(&self, options: &UpdateOptions, sync: &SyncOptions) -> Result<UpdateReport> {
        Project::open_for_recovery(&self.directory)?.update_with_sync(options, sync)
    }

    /// Record the selected subjects and claims without running productions.
    pub fn pin(&self, options: &PinOptions, offline: bool) -> Result<PinReport> {
        Project::open_for_recovery(&self.directory)?.pin_with_sync(options, offline)
    }

    /// Re-execute recorded productions in an isolated environment and verify content identity.
    pub fn reproduce(&self, targets: &[String]) -> Result<ReproductionReport> {
        let guard = Project::read_scope(&self.directory)?;
        if guard.pending() != 0 {
            return Err(Error::Conflict("worktree recovery is pending".into()));
        }
        self.project()?.reproduce(targets)
    }

    /// Send recorded versions and shared objects to a configured peer.
    pub fn push(&self, remote: Option<&str>) -> Result<SyncReport> {
        self.project()?.push(remote)
    }

    /// List the current branch and all known branch names.
    pub fn branches(&self) -> Result<(String, BTreeSet<String>)> {
        let guard = Project::read_scope(&self.directory)?;
        if guard.pending() != 0 {
            return Err(Error::Conflict("worktree recovery is pending".into()));
        }
        self.project()?.branches()
    }

    /// Create or delete a local branch.
    pub fn change_branch(&self, name: &str, delete: bool) -> Result<()> {
        Project::open_for_recovery(&self.directory)?.change_branch(name, delete)
    }

    /// Switch the worktree to `branch`.
    pub fn switch_branch(&self, branch: &str) -> Result<()> {
        Project::open_for_recovery(&self.directory)?.switch_branch(branch)
    }

    /// Integrate `branch` into the current branch.
    pub fn merge_branch(&self, branch: &str) -> Result<Vec<Issue>> {
        Project::open_for_recovery(&self.directory)?.merge_branch(branch)
    }

    /// Write conflict markers or resolve a conflict by taking a recorded side.
    pub fn resolve_version(&self, id: &str, take: Option<&str>) -> Result<Option<ObjectId>> {
        Project::open_for_recovery(&self.directory)?.resolve_version(id, take)
    }

    /// Restore an earlier version by recording a new version. Accepts `id` or `id@version`.
    pub fn revert_version(&self, target: &str) -> Result<(String, ObjectId)> {
        let (id, version) = target
            .rsplit_once('@')
            .map_or((target, None), |(id, version)| (id, Some(version)));
        let created = Project::open_for_recovery(&self.directory)?.revert_version(id, version)?;
        Ok((id.to_owned(), created))
    }

    /// Show the version history of an evidence ID.
    pub fn version_log(&self, id: &str, branch: Option<&str>, all: bool) -> Result<Vec<LogEntry>> {
        let guard = Project::read_scope(&self.directory)?;
        if guard.pending() != 0 {
            return Err(Error::Conflict("worktree recovery is pending".into()));
        }
        self.project()?.version_log(id, branch, all)
    }

    /// Compare recorded versions or a version and the worktree, applying optional section filters.
    pub fn version_diff(&self, a: &str, b: Option<&str>, filter: DiffFilter) -> Result<Difference> {
        let guard = Project::read_scope(&self.directory)?;
        if guard.pending() != 0 {
            return Err(Error::Conflict("worktree recovery is pending".into()));
        }
        let mut diff = self.project()?.version_diff(a, b)?;
        if filter.definition || filter.stat {
            diff.subject = None;
            diff.claims.clear();
        }
        if filter.subject || filter.stat {
            diff.definition.clear();
        }
        if filter.definition {
            diff.changes
                .retain(|field| field.starts_with(['+', '-', '~']));
        }
        if filter.subject {
            diff.changes.retain(|field| field == "subject");
        }
        Ok(diff)
    }

    /// Verify and clean up the local object store.
    pub fn gc(&self) -> Result<GcReport> {
        Project::open_for_recovery(&self.directory)?.gc()
    }

    /// Add a new evidence definition.
    pub fn add(&self, options: &AddOptions) -> Result<PathBuf> {
        self.project()?.add(options)
    }

    /// Remove an evidence definition (and optionally its subject).
    pub fn remove(&self, id: &str, delete_subject: bool, force: bool) -> Result<Removed> {
        self.project()?.remove(id, !delete_subject, force)
    }

    /// Return a read-only view of one pair.
    pub fn show(&self, target: &str) -> Result<PairView> {
        let project = self.project()?;
        let pair = project.find(target)?;
        Ok(project.show(pair))
    }

    /// Validate all or selected pairs.
    pub fn validate(&self, targets: &[String]) -> Result<Vec<Diagnostic>> {
        self.project()?.validate(targets)
    }

    fn load_config(&self, strict: bool) -> Result<(LoadedConfig, bool)> {
        match self.project_for_status() {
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
    /// Pairs with a status other than `ok`.
    pub pairs: Vec<PairStatus>,
    /// Diagnostics for project configuration and definitions.
    pub diagnostics: Vec<Diagnostic>,
    /// Number of interrupted adoptions that the next update will complete.
    pub pending_adoptions: usize,
    /// Findings from the distributed record store.
    pub distributed: Vec<Issue>,
}

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
