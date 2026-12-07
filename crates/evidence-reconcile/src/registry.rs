use std::collections::BTreeMap;
use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{self, BufReader, Write as _};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::ReconcileCycle;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct Registration {
    pub(crate) revision: u64,
    pub(crate) sync: bool,
    pub(crate) queued: bool,
    pub(crate) running: bool,
    pub(crate) last: Option<ReconcileCycle>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct Registry {
    next_revision: u64,
    pub(crate) projects: BTreeMap<PathBuf, Registration>,
}

impl Registry {
    pub(crate) fn get(&self, path: &Path) -> Result<&Registration> {
        self.projects
            .get(path)
            .with_context(|| format!("{} is not registered", path.display()))
    }
}

#[derive(Debug)]
pub(crate) struct Store(PathBuf);

impl Store {
    pub(crate) fn open(path: &Path) -> Result<Self> {
        let mut builder = DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            builder.mode(0o700);
        }
        builder
            .create(path)
            .with_context(|| format!("creating {}", path.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            if path.metadata()?.permissions().mode() & 0o077 != 0 {
                bail!("{} must be accessible only to its owner", path.display());
            }
        }
        Ok(Self(path.canonicalize()?))
    }

    fn lock_file(&self, name: &str) -> Result<File> {
        let path = self.0.join(name);
        OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)
            .with_context(|| format!("opening {}", path.display()))
    }

    pub(crate) fn daemon_lock(&self) -> Result<Option<File>> {
        // Serialize liveness probes with startup. A CLI briefly taking the daemon lock to
        // test it must not make a concurrent startup mistake the CLI for another daemon.
        let registry = self.lock_file("registry.lock")?;
        registry.lock().context("checking the controller lock")?;
        self.try_daemon_lock()
    }

    fn try_daemon_lock(&self) -> Result<Option<File>> {
        let file = self.lock_file("daemon.lock")?;
        match file.try_lock() {
            Ok(()) => Ok(Some(file)),
            Err(std::fs::TryLockError::WouldBlock) => Ok(None),
            Err(std::fs::TryLockError::Error(error)) => {
                Err(error).context("locking the controller")
            }
        }
    }

    pub(crate) fn daemon_running(&self) -> Result<bool> {
        let registry = self.lock_file("registry.lock")?;
        registry.lock().context("checking the controller lock")?;
        let running = self.try_daemon_lock()?.is_none();
        Ok(running)
    }

    pub(crate) fn read(&self) -> Result<Registry> {
        let lock = self.lock_file("registry.lock")?;
        lock.lock_shared().context("reading the registry")?;
        self.load()
    }

    pub(crate) fn edit<T>(
        &self,
        edit: impl FnOnce(&mut Registry) -> Result<(T, bool)>,
    ) -> Result<T> {
        let lock = self.lock_file("registry.lock")?;
        lock.lock().context("locking the registry")?;
        let mut state = self.load()?;
        let (result, changed) = edit(&mut state)?;
        if changed {
            self.save(&state)?;
        }
        Ok(result)
    }

    fn load(&self) -> Result<Registry> {
        let path = self.0.join("registry.json");
        match File::open(&path) {
            Ok(file) => serde_json::from_reader(BufReader::new(file))
                .with_context(|| format!("reading {}", path.display())),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Registry::default()),
            Err(error) => Err(error).with_context(|| format!("opening {}", path.display())),
        }
    }

    fn save(&self, state: &Registry) -> Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(&self.0)?;
        serde_json::to_writer_pretty(&mut file, state).context("encoding the local registry")?;
        writeln!(file)?;
        file.as_file().sync_all()?;
        file.persist(self.0.join("registry.json"))
            .context("replacing the local registry")?;
        Ok(())
    }

    pub(crate) fn register(&self, path: &Path, sync: bool) -> Result<Registration> {
        self.edit(|state| {
            if let Some(entry) = state.projects.get(path).filter(|entry| entry.sync == sync) {
                return Ok((entry.clone(), false));
            }
            state.next_revision = state
                .next_revision
                .checked_add(1)
                .context("registry revision exhausted")?;
            let entry = Registration {
                revision: state.next_revision,
                sync,
                queued: true,
                running: false,
                last: None,
            };
            state.projects.insert(path.to_owned(), entry.clone());
            Ok((entry, true))
        })
    }

    pub(crate) fn unregister(&self, path: &Path) -> Result<()> {
        self.edit(|state| {
            state.get(path)?;
            state.projects.remove(path);
            Ok(((), true))
        })
    }

    pub(crate) fn trigger(&self, path: &Path) -> Result<Registration> {
        self.edit(|state| {
            let entry = state
                .projects
                .get_mut(path)
                .with_context(|| format!("{} is not registered", path.display()))?;
            let changed = !entry.queued;
            entry.queued = true;
            Ok((entry.clone(), changed))
        })
    }
}
