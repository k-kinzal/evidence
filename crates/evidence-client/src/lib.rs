//! Programmatic access to Evidence projects and independently registered extensions.
#![warn(missing_docs)]

mod extensions;
mod graph;

use std::path::{Path, PathBuf};

pub use evidence as core;
pub use evidence::Extension;
pub use extensions::{ExtensionCallError, ExtensionRegistry, RegistrationError};
pub use graph::{GraphEdge, GraphNode, GraphReport, GraphTable};
use serde::Serialize;

use crate::core::{Health, PairStatus, Project, Result, UpdateReport, distributed};
use crate::core::{distributed::Issue, format::Diagnostic};

/// Access to the Evidence project containing a directory and to caller-registered extensions.
#[derive(Debug)]
pub struct Client {
    directory: PathBuf,
}

impl Client {
    /// Use this directory for discovery and relative paths. Operations open projects on demand.
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        Self {
            directory: directory.into(),
        }
    }

    /// Open a project for typed inspection or mutation through the Core API.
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
            distributed::initialize_bare(&path)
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
        distributed::clone_peer(&self.directory, remote, destination)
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

    /// Read the property graph or select a part of it with a read-only GQL query.
    pub fn graph(&self, query: Option<&str>) -> anyhow::Result<GraphReport> {
        let guard = Project::read_scope(&self.directory)?;
        anyhow::ensure!(guard.pending() == 0, "worktree recovery is pending");
        graph::read(&self.project()?, query)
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
