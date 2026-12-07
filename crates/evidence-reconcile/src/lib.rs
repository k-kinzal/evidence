//! Local control of registered Evidence working trees through Core's extension contract.
#![warn(missing_docs)]

mod controller;
mod registry;

use std::env;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use evidence::{Extension, Project};
use serde::Serialize;

pub use controller::{AttentionItem, ReconcileCycle, ReconcileState};
use registry::{Registration, Store};

/// Environment variable that overrides the local controller state directory.
pub const STATE_DIR_ENV: &str = "EVIDENCE_RECONCILE_STATE_DIR";

/// Use the override, else `$XDG_STATE_HOME/evidence/reconcile` or the user's state directory.
pub fn default_state_dir() -> Result<PathBuf> {
    if let Some(path) = env::var_os(STATE_DIR_ENV).filter(|value| !value.is_empty()) {
        return Ok(path.into());
    }
    if let Some(path) = env::var_os("XDG_STATE_HOME").filter(|value| Path::new(value).is_absolute())
    {
        return Ok(PathBuf::from(path).join("evidence/reconcile"));
    }
    let home = env::home_dir()
        .context("cannot find a home directory; set EVIDENCE_RECONCILE_STATE_DIR")?;
    Ok(home.join(".local/state/evidence/reconcile"))
}

/// A controller and the typed interface to its local registry.
#[derive(Debug)]
pub struct Reconcile {
    store: Store,
}

impl Reconcile {
    /// Use a local directory shared by the daemon and its control CLI.
    pub fn new(state_dir: &Path) -> Result<Self> {
        Ok(Self {
            store: Store::open(state_dir)?,
        })
    }

    /// Start the controller in the foreground with a polling interval per working tree.
    pub fn serve(&self, interval: Duration) -> Result<()> {
        controller::serve(&self.store, interval)
    }
}

/// Operations available to the local control CLI and Rust callers.
#[derive(Debug)]
pub enum Request {
    /// Register the enclosing working tree for background updates.
    Register {
        /// Project root or a directory inside it, relative to the caller.
        path: PathBuf,
        /// Allow Core to fetch and adopt from configured peers during a pass.
        sync: bool,
    },
    /// Unregister the working tree at or enclosing the given path.
    Unregister(PathBuf),
    /// List registered projects and daemon liveness.
    List,
    /// Read a project's last result and current scheduling state.
    Status(PathBuf),
    /// Request an ordinary update before the next periodic pass.
    Trigger(PathBuf),
}

/// The controller's local view of one working tree.
#[derive(Debug, Serialize)]
pub struct ProjectStatus {
    /// Canonical working tree root.
    pub path: PathBuf,
    /// Whether a pass can fetch from configured peers.
    pub sync: bool,
    /// Whether an immediate pass is queued.
    pub queued: bool,
    /// Whether a pass is in progress.
    pub running: bool,
    /// Most recent completed cycle.
    pub last: Option<ReconcileCycle>,
}

impl ProjectStatus {
    fn new(path: PathBuf, registration: Registration, online: bool) -> Self {
        Self {
            path,
            sync: registration.sync,
            queued: registration.queued,
            running: online && registration.running,
            last: registration.last,
        }
    }
}

/// Response to a control operation.
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum Response {
    /// One registered project.
    Project(ProjectStatus),
    /// Daemon liveness and the registered working trees.
    List {
        /// Whether the daemon holds the controller lock.
        running: bool,
        /// Projects in path order.
        projects: Vec<ProjectStatus>,
    },
    /// A project removed from the registry.
    Unregistered {
        /// The removed working tree.
        removed: PathBuf,
    },
}

impl Extension for Reconcile {
    type Request = Request;
    type Response = Response;
    type Error = anyhow::Error;

    fn call(&self, directory: &Path, request: Request) -> Result<Response> {
        let online = self.store.daemon_running()?;
        let resolve =
            |path: PathBuf| Ok::<_, std::io::Error>(env::current_dir()?.join(directory).join(path));
        match request {
            Request::List => {
                let projects = self
                    .store
                    .read()?
                    .projects
                    .into_iter()
                    .map(|(path, project)| ProjectStatus::new(path, project, online))
                    .collect();
                Ok(Response::List {
                    running: online,
                    projects,
                })
            }
            Request::Register { path, sync } => {
                let project = Project::open(&resolve(path)?)?;
                if project.is_bare() {
                    bail!(
                        "{} is a bare peer without a working tree",
                        project.root().display()
                    );
                }
                let root = project.root().to_owned();
                let registration = self.store.register(&root, sync)?;
                Ok(Response::Project(ProjectStatus::new(
                    root,
                    registration,
                    online,
                )))
            }
            Request::Unregister(path) => {
                let root = self.registered_root(&resolve(path)?)?;
                self.store.unregister(&root)?;
                Ok(Response::Unregistered { removed: root })
            }
            Request::Status(path) => {
                let root = self.registered_root(&resolve(path)?)?;
                let registration = self.store.read()?.get(&root)?.clone();
                Ok(Response::Project(ProjectStatus::new(
                    root,
                    registration,
                    online,
                )))
            }
            Request::Trigger(path) => {
                let root = self.registered_root(&resolve(path)?)?;
                let registration = self.store.trigger(&root)?;
                Ok(Response::Project(ProjectStatus::new(
                    root,
                    registration,
                    online,
                )))
            }
        }
    }
}

impl Reconcile {
    fn registered_root(&self, path: &Path) -> Result<PathBuf> {
        let registry = self.store.read()?;
        let path = path.canonicalize().unwrap_or_else(|_| path.to_owned());
        // An exact entry is also addressable when its project marker has gone away.
        if registry.projects.contains_key(&path) {
            return Ok(path);
        }
        if let Ok((project, _)) = Project::open_for_status(&path) {
            let root = project.root();
            registry.get(root)?;
            return Ok(root.to_owned());
        }
        bail!("{} is not registered", path.display())
    }
}
