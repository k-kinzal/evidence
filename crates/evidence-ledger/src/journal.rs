//! Adopting several files together.
//!
//! Stage files, directories, and deletions, then adopt them with a commit marker.
//! Recovery discards uncommitted stages and finishes committed transactions. Writers
//! use the same [`Journal::lock`] while staging, committing, and recovering.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::fs::atomic_write;

#[path = "journal_operation.rs"]
mod operation;

const MANIFEST: &str = "manifest.json";
const COMMITTED: &str = "COMMITTED";

/// Environment variable that makes the process exit at a named point of an adoption. Used by
/// tests to check recovery; never set it otherwise.
const CRASH_ENV: &str = "EVIDENCE_TEST_CRASH_AT";

/// Exits the process when [`CRASH_ENV`] names `point`.
fn crash_point(point: &str) {
    if std::env::var(CRASH_ENV).is_ok_and(|p| p == point) {
        tracing::warn!(point, "exiting at a test crash point");
        std::process::exit(86);
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Manifest {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    indexes: BTreeMap<PathBuf, Vec<crate::index::Change>>,
    /// Original directory entry spelling of a case-only rename, indexed by staged name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    original_names: BTreeMap<String, PathBuf>,
    /// `(staged name, target)` in the order they are applied.
    entries: Vec<(String, PathBuf)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    deletions: Vec<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    final_entries: Vec<(String, PathBuf)>,
}

/// Files to adopt together.
#[derive(Debug)]
pub struct Transaction {
    objects: Option<PathBuf>,
    indexes: BTreeMap<PathBuf, Vec<crate::index::Change>>,
    next_value: usize,
    original_names: BTreeMap<String, PathBuf>,
    dir: PathBuf,
    entries: Vec<(String, PathBuf)>,
    deletions: Vec<PathBuf>,
    final_entries: Vec<(String, PathBuf)>,
}

impl Transaction {
    /// Starts a transaction in the ledger's journal.
    fn begin(root: &Path, label: &str) -> Result<Self> {
        std::fs::create_dir_all(root).map_err(|e| Error::io(root, e))?;
        let dir = tempfile::Builder::new()
            .prefix(&format!("{label}-"))
            .tempdir_in(root)
            .map_err(|e| Error::io(root, e))?
            .keep();
        Ok(Self {
            objects: None,
            indexes: BTreeMap::new(),
            next_value: 0,
            original_names: BTreeMap::new(),
            dir,
            entries: Vec::new(),
            deletions: Vec::new(),
            final_entries: Vec::new(),
        })
    }

    fn clear_prior_target(&mut self, target: &Path) {
        self.entries.retain(|(name, p)| {
            if p == target {
                self.original_names.remove(name);
                let _ = remove_path(&self.dir.join(name));
                false
            } else {
                true
            }
        });
        self.deletions.retain(|p| p != target);
        self.final_entries.retain(|(name, p)| {
            if p == target {
                let _ = remove_path(&self.dir.join(name));
                false
            } else {
                true
            }
        });
    }

    /// Stages `bytes` as the new content of the file `target`.
    pub fn stage_bytes(&mut self, target: &Path, bytes: &[u8]) -> Result<()> {
        let name = format!("entry-{}", self.next_value);
        self.next_value += 1;
        let path = self.dir.join(&name);
        std::fs::write(&path, bytes).map_err(|e| Error::io(&path, e))?;
        self.clear_prior_target(target);
        self.entries.push((name, target.to_path_buf()));
        Ok(())
    }

    /// Stages the file or directory at `from` (moved into the journal) as the new content
    /// of `target`.
    pub fn stage_path(&mut self, target: &Path, from: &Path) -> Result<()> {
        let name = format!("entry-{}", self.next_value);
        self.next_value += 1;
        move_path(from, &self.dir.join(&name))?;
        self.clear_prior_target(target);
        self.entries.push((name, target.to_path_buf()));
        Ok(())
    }

    /// Writes new object parts into this journal. Existing parts stay available for reads.
    pub fn objects(&mut self, store: &crate::SharedObjects) -> Result<crate::SharedObjects> {
        let Some(store_path) = store.store_path() else {
            return Ok(store.clone());
        };
        if store_path == self.dir.join("parts") {
            return Ok(store.clone());
        }
        if self.objects.as_deref().is_some_and(|dir| dir != store_path) {
            return Err(Error::Invalid(
                "multiple shared stores in one adoption".into(),
            ));
        }
        self.objects = Some(store_path.to_owned());
        Ok(store.overlay(self.dir.join("parts")))
    }

    /// Stages one local database row in the same adoption as file and record changes.
    pub fn stage_index(
        &mut self,
        index: &crate::index::Index,
        table: &str,
        key: &str,
        value: Option<&[u8]>,
    ) -> Result<()> {
        let staged = if let Some(bytes) = value {
            let name = format!("index-{}", self.next_value);
            self.next_value += 1;
            let path = self.dir.join(&name);
            fs::write(&path, bytes).map_err(|e| Error::io(path, e))?;
            Some(name)
        } else {
            None
        };
        self.indexes
            .entry(index.path().to_path_buf())
            .or_default()
            .push(crate::index::Change {
                table: table.to_owned(),
                key: key.to_owned(),
                staged,
            });
        Ok(())
    }

    /// Stages a move without changing the source before the transaction commits.
    pub fn stage_move(&mut self, target: &Path, source: &Path) -> Result<()> {
        if target == source {
            return Ok(());
        }
        let name = format!("entry-{}", self.next_value);
        self.next_value += 1;
        let alias = same_directory_entry(source, target)?;
        copy_tree(source, &self.dir.join(&name))?;
        self.clear_prior_target(target);
        if alias {
            self.original_names.insert(name.clone(), source.to_owned());
        } else {
            self.stage_delete(source);
        }
        self.entries.push((name, target.to_path_buf()));
        Ok(())
    }

    /// Stages a file to publish after the other writes and deletions have been applied.
    pub(crate) fn stage_final_bytes(&mut self, target: &Path, bytes: &[u8]) -> Result<()> {
        let name = format!("final-{}", self.next_value);
        self.next_value += 1;
        let path = self.dir.join(&name);
        std::fs::write(&path, bytes).map_err(|error| Error::io(&path, error))?;
        self.clear_prior_target(target);
        self.final_entries.push((name, target.to_path_buf()));
        Ok(())
    }

    /// Commits: writes the manifest and the commit marker, then moves every staged version
    /// into place and removes the journal entry.
    pub fn commit(mut self) -> Result<()> {
        if let Some(objects) = &self.objects {
            let mut parts = Vec::new();
            let staged = self.dir.join("parts");
            if staged.exists() {
                collect_parts(&staged, Path::new(""), objects, &mut parts)?;
            }
            parts.append(&mut self.entries);
            self.entries = parts;
        }
        let manifest = Manifest {
            original_names: std::mem::take(&mut self.original_names),
            indexes: std::mem::take(&mut self.indexes),
            entries: std::mem::take(&mut self.entries),
            deletions: std::mem::take(&mut self.deletions),
            final_entries: std::mem::take(&mut self.final_entries),
        };
        // Guarantee DisjointKeys (including ancestor/descendant containment) across entries,
        // deletions, and final_entries so replay is idempotent on hierarchical filesystems.
        let mut targets: Vec<PathBuf> = manifest
            .entries
            .iter()
            .map(|(_, p)| normalize_target(p))
            .chain(manifest.deletions.iter().map(|p| normalize_target(p)))
            .chain(
                manifest
                    .final_entries
                    .iter()
                    .map(|(_, p)| normalize_target(p)),
            )
            .collect();
        // A missing parent can be created during replay. An occupied ancestor
        // cannot, so reject it before publishing the commit decision.
        for target in targets.iter().chain(manifest.indexes.keys()) {
            for parent in target
                .ancestors()
                .skip(1)
                .filter(|p| !p.as_os_str().is_empty())
            {
                if let Some(meta) = metadata(parent)? {
                    if !meta.is_dir() && !parent.is_dir() {
                        return Err(Error::Invalid(format!(
                            "not a directory: {}",
                            parent.display()
                        )));
                    }
                    break;
                }
            }
        }
        targets.sort_unstable();
        for pair in targets.windows(2) {
            if pair[0] == pair[1] || pair[1].starts_with(&pair[0]) {
                return Err(Error::Invalid(format!(
                    "overlapping target paths `{}` and `{}` in journal transaction",
                    pair[0].display(),
                    pair[1].display()
                )));
            }
        }
        let text = serde_json::to_vec(&manifest).map_err(|e| Error::Invalid(e.to_string()))?;
        let path = self.dir.join(MANIFEST);
        atomic_write(&path, &text).map_err(|error| Error::io(path, error))?;
        sync_tree(&self.dir)?;
        sync_parent(&self.dir)?;
        sync_parent(
            self.dir
                .parent()
                .ok_or_else(|| Error::Invalid("missing journal".into()))?,
        )?;
        if operation::provisional(&self.dir, &manifest)? {
            return Ok(());
        }
        crash_point("before-commit");
        let path = self.dir.join(COMMITTED);
        atomic_write(&path, b"").map_err(|error| Error::io(path, error))?;
        sync_directory(&self.dir)?;
        apply(&self.dir, &manifest, true)?;
        crash_point("before-cleanup");
        finish(&self.dir)?;
        Ok(())
    }

    /// Whether there are any staged changes to publish.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
            && self.deletions.is_empty()
            && self.final_entries.is_empty()
            && self.indexes.is_empty()
            && !self.dir.join("parts").is_dir()
    }

    /// Removes a path when this transaction is applied.
    pub fn stage_delete(&mut self, target: &Path) {
        self.clear_prior_target(target);
        self.deletions.push(target.to_path_buf());
    }

    /// Abandons the transaction: nothing staged is adopted.
    pub fn abort(self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Drop for Transaction {
    fn drop(&mut self) {
        if !self.dir.join(COMMITTED).exists() {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }
}

fn collect_parts(
    dir: &Path,
    relative: &Path,
    target: &Path,
    parts: &mut Vec<(String, PathBuf)>,
) -> Result<()> {
    for entry in fs::read_dir(dir.join(relative)).map_err(|e| Error::io(dir, e))? {
        let entry = entry.map_err(|e| Error::io(dir, e))?;
        let name = relative.join(entry.file_name());
        let metadata = entry.file_type().map_err(|e| Error::io(entry.path(), e))?;
        if metadata.is_dir() {
            collect_parts(dir, &name, target, parts)?;
        } else if metadata.is_file() {
            parts.push((format!("parts/{}", name.display()), target.join(name)));
        } else {
            return Err(Error::Invalid("unexpected staged object type".into()));
        }
    }
    Ok(())
}

fn finish(dir: &Path) -> Result<()> {
    // The applied transaction can now be discarded even if cleanup itself is interrupted.
    fs::remove_file(dir.join(COMMITTED)).map_err(|e| Error::io(dir, e))?;
    sync_directory(dir)?;
    fs::remove_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    sync_parent(dir)
}

fn apply(dir: &Path, manifest: &Manifest, faults: bool) -> Result<()> {
    for (i, (name, target)) in manifest.entries.iter().enumerate() {
        let staged = dir.join(name);
        // Already moved by an earlier, interrupted attempt.
        if metadata(&staged)?.is_none() {
            sync_parent(target)?;
            continue;
        }
        if let Some(original) = manifest.original_names.get(name)
            && metadata(original)?.is_some()
        {
            remove_path(original)?;
            sync_parent(original)?;
        }
        place(&staged, target, &dir.join(format!("{name}.previous")))?;
        sync_parent(target)?;
        if faults && i == 0 {
            crash_point("after-first");
        }
    }
    for target in &manifest.deletions {
        match std::fs::symlink_metadata(target) {
            Ok(_) => {
                remove_path(target)?;
                sync_parent(target)?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(Error::io(target, e)),
        }
    }
    for (path, changes) in &manifest.indexes {
        crate::index::Index::at(path).apply(dir, changes)?;
        sync_parent(path)?;
    }
    for (name, target) in &manifest.final_entries {
        let staged = dir.join(name);
        if metadata(&staged)?.is_some() {
            place(&staged, target, &dir.join(format!("{name}.previous")))?;
        }
        sync_parent(target)?;
    }
    Ok(())
}

/// Journal and writer lock for a metadata directory.
#[derive(Debug, Clone)]
pub struct Journal {
    root: PathBuf,
}

impl Journal {
    /// Uses the journal and writer lock in this metadata directory.
    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Takes the exclusive writer lock, released when its guard is dropped.
    pub fn lock(&self) -> Result<WriteLock> {
        fs::create_dir_all(&self.root).map_err(|e| Error::io(&self.root, e))?;
        #[cfg(unix)]
        let directory = {
            let dir = fs::File::open(&self.root).map_err(|e| Error::io(&self.root, e))?;
            dir.try_lock().map_err(|error| match error {
                std::fs::TryLockError::WouldBlock => Error::Locked(self.root.join("lock")),
                std::fs::TryLockError::Error(e) => Error::io(&self.root, e),
            })?;
            dir
        };
        let path = self.root.join("lock");
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .map_err(|error| Error::io(&path, error))?;
        match file.try_lock() {
            Ok(()) => Ok(WriteLock {
                #[cfg(unix)]
                directory,
                file,
            }),
            Err(std::fs::TryLockError::WouldBlock) => Err(Error::Locked(path)),
            Err(std::fs::TryLockError::Error(error)) => Err(Error::io(path, error)),
        }
    }

    /// Holds a consistent read interval without creating files or running recovery.
    pub fn read_lock(&self) -> Result<ReadLock> {
        #[cfg(unix)]
        let file = Some(fs::File::open(&self.root).map_err(|e| Error::io(&self.root, e))?);
        #[cfg(not(unix))]
        let file = match fs::File::open(self.root.join("lock")) {
            Ok(file) => Some(file),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(Error::io(&self.root, e)),
        };
        if let Some(file) = &file {
            file.try_lock_shared().map_err(|error| match error {
                std::fs::TryLockError::WouldBlock => Error::Locked(self.root.join("lock")),
                std::fs::TryLockError::Error(e) => Error::io(&self.root, e),
            })?;
        }
        Ok(ReadLock {
            file,
            pending: self.pending(),
        })
    }

    /// Whether new parts written through this handle already belong to a staged transaction.
    pub fn stages_objects(&self, store: &crate::SharedObjects) -> bool {
        store
            .store_path()
            .is_some_and(|p| p.starts_with(self.root.join("journal")))
    }

    /// Begins staging an adoption. Keep the writer lock held until it finishes.
    pub fn begin(&self, label: &str) -> Result<Transaction> {
        Transaction::begin(&self.root.join("journal"), label)
    }

    /// Rolls committed journal entries forward and discards uncommitted ones. Call with the
    /// writer lock held. Returns how many entries were rolled forward.
    pub fn recover(&self) -> Result<usize> {
        let root = self.root.join("journal");
        let mut rolled = operation::recover(&root)?;
        let entries = match std::fs::read_dir(&root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(error) => return Err(Error::io(root, error)),
        };
        for entry in entries {
            let entry = entry.map_err(|error| Error::io(&root, error))?;
            let dir = entry.path();
            if !entry
                .file_type()
                .map_err(|error| Error::io(&dir, error))?
                .is_dir()
            {
                continue;
            }
            if dir.join(COMMITTED).is_file() {
                let text = std::fs::read(dir.join(MANIFEST)).map_err(|e| Error::io(&dir, e))?;
                let manifest: Manifest = serde_json::from_slice(&text)
                    .map_err(|e| Error::Invalid(format!("{}: {e}", dir.display())))?;
                apply(&dir, &manifest, false)?;
                finish(&dir)?;
                rolled += 1;
                tracing::info!(journal = %dir.display(), "rolled a committed adoption forward");
                continue;
            }
            std::fs::remove_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
        }
        Ok(rolled)
    }

    /// Committed journal entries waiting to be rolled forward.
    pub fn pending(&self) -> usize {
        let root = self.root.join("journal");
        std::fs::read_dir(root)
            .map(|entries| {
                entries
                    .flatten()
                    .filter(|e| e.path().join(COMMITTED).is_file() || e.file_name() == "operation")
                    .count()
            })
            .unwrap_or(0)
    }
}

/// A shared interval for reading a worktree generation.
#[derive(Debug)]
pub struct ReadLock {
    file: Option<fs::File>,
    pending: usize,
}

impl Drop for ReadLock {
    fn drop(&mut self) {
        if let Some(file) = &self.file {
            let _ = file.unlock();
        }
    }
}

impl ReadLock {
    /// Number of operations requiring recovery. A caller must defer its read if nonzero.
    pub fn pending(&self) -> usize {
        self.pending
    }
}

/// Exclusive writer lock for a journal.
#[derive(Debug)]
pub struct WriteLock {
    #[cfg(unix)]
    directory: std::fs::File,
    file: std::fs::File,
}

impl Drop for WriteLock {
    fn drop(&mut self) {
        // A child process may briefly hold a copy of the descriptor before exec.
        let _ = self.file.unlock();
        #[cfg(unix)]
        let _ = self.directory.unlock();
    }
}

fn metadata(path: &Path) -> Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(Some(meta)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::io(path, e)),
    }
}

fn sync_directory(path: &Path) -> Result<()> {
    #[cfg(unix)]
    fs::File::open(path)
        .and_then(|f| crate::fs::sync_file(&f))
        .map_err(|e| Error::io(path, e))?;
    Ok(())
}

fn sync_parent(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        sync_directory(parent)?;
    }
    Ok(())
}

fn sync_tree(path: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(path).map_err(|e| Error::io(path, e))?;
    if meta.is_dir() {
        for entry in fs::read_dir(path).map_err(|e| Error::io(path, e))? {
            sync_tree(&entry.map_err(|e| Error::io(path, e))?.path())?;
        }
        sync_directory(path)
    } else if meta.is_file() {
        fs::File::open(path)
            .and_then(|f| crate::fs::sync_file(&f))
            .map_err(|e| Error::io(path, e))
    } else {
        Ok(())
    }
}

/// Create missing ancestors and persist each new directory entry.
fn create_parents(dir: &Path) -> Result<()> {
    if dir.is_dir() {
        return Ok(());
    }
    if let Some(parent) = dir.parent().filter(|p| !p.as_os_str().is_empty()) {
        create_parents(parent)?;
    }
    fs::create_dir(dir).map_err(|e| Error::io(dir, e))?;
    sync_parent(dir)
}

/// Replaces `target` with `staged` (a file or directory). A replaced directory is moved to
/// `backup` first and restored if the move fails.
fn place(staged: &Path, target: &Path, backup: &Path) -> Result<()> {
    if let Some(parent) = target.parent() {
        create_parents(parent)?;
    }
    let old = metadata(target)?;
    if metadata(staged)?.is_some_and(|m| m.is_dir())
        || old.as_ref().is_some_and(fs::Metadata::is_dir)
    {
        let had_old = old.is_some();
        if had_old {
            if metadata(backup)?.is_some() {
                remove_path(backup)?;
            }
            move_path(target, backup)?;
        }
        if let Err(e) = move_path(staged, target) {
            if had_old {
                let _ = move_path(backup, target);
            }
            return Err(e);
        }
        if had_old {
            let _ = remove_path(backup);
        }
        Ok(())
    } else {
        move_path(staged, target)
    }
}

fn remove_path(path: &Path) -> Result<()> {
    if fs::symlink_metadata(path)
        .map_err(|e| Error::io(path, e))?
        .is_dir()
    {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
    .map_err(|e| Error::io(path, e))
}

/// Renames `from` to `to`. When they are on different file systems, `from` is first copied
/// next to `to`, so the final step is still an atomic rename.
fn move_path(from: &Path, to: &Path) -> Result<()> {
    match std::fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => {
            let parent = to.parent().unwrap_or(Path::new("."));
            let staging = tempfile::Builder::new()
                .prefix(".ledger-")
                .tempdir_in(parent)
                .map_err(|e| Error::io(parent, e))?;
            let staged = staging.path().join("entry");
            copy_tree(from, &staged)?;
            sync_tree(&staged)?;
            std::fs::rename(&staged, to).map_err(|e| Error::io(to, e))?;
            remove_path(from)
        }
        Err(e) => Err(Error::io(to, e)),
    }
}

/// Copies a file or a directory tree (symlinks are copied as symlinks on Unix).
fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    let meta = std::fs::symlink_metadata(from).map_err(|e| Error::io(from, e))?;
    #[cfg(unix)]
    if meta.file_type().is_symlink() {
        let target = std::fs::read_link(from).map_err(|e| Error::io(from, e))?;
        return std::os::unix::fs::symlink(target, to).map_err(|e| Error::io(to, e));
    }
    if meta.is_dir() {
        std::fs::create_dir_all(to).map_err(|e| Error::io(to, e))?;
        for entry in std::fs::read_dir(from).map_err(|e| Error::io(from, e))? {
            let entry = entry.map_err(|e| Error::io(from, e))?;
            copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(from, to)
            .map(|_| ())
            .map_err(|e| Error::io(to, e))
    }
}

// Distinguish two spellings of one directory entry from two distinct hard links.
fn same_directory_entry(source: &Path, target: &Path) -> Result<bool> {
    if source.file_name() == target.file_name() || metadata(target)?.is_none() {
        return Ok(false);
    }
    let parent = |p: &Path| {
        let dir = p
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::canonicalize(dir).map_err(|e| Error::io(dir, e))
    };
    let dir = parent(source)?;
    if dir != parent(target)? {
        return Ok(false);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let Some(a) = metadata(source)? else {
            return Ok(false);
        };
        let Some(b) = metadata(target)? else {
            return Ok(false);
        };
        if (a.dev(), a.ino()) != (b.dev(), b.ino()) {
            return Ok(false);
        }
    }
    #[cfg(not(unix))]
    if fs::canonicalize(source).map_err(|e| Error::io(source, e))?
        != fs::canonicalize(target).map_err(|e| Error::io(target, e))?
    {
        return Ok(false);
    }
    let mut source_found = false;
    let mut target_found = false;
    for entry in fs::read_dir(&dir).map_err(|e| Error::io(&dir, e))? {
        let name = entry.map_err(|e| Error::io(&dir, e))?.file_name();
        source_found |= source.file_name() == Some(&name);
        target_found |= target.file_name() == Some(&name);
    }
    Ok(!(source_found && target_found))
}

fn normalize_target(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir
                if matches!(
                    out.components().next_back(),
                    Some(std::path::Component::Normal(_))
                ) =>
            {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn copy_tree_copies_files_directories_and_symlinks() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        std::fs::create_dir_all(src.join("sub")).unwrap();
        std::fs::write(src.join("sub/a.txt"), "a").unwrap();
        std::os::unix::fs::symlink("sub/a.txt", src.join("link")).unwrap();
        let dst = dir.path().join("dst");
        copy_tree(&src, &dst).unwrap();
        assert_eq!(std::fs::read_to_string(dst.join("sub/a.txt")).unwrap(), "a");
        assert_eq!(
            std::fs::read_link(dst.join("link")).unwrap(),
            Path::new("sub/a.txt")
        );
    }

    #[test]
    fn uncommitted_entries_are_discarded_and_committed_ones_rolled_forward() {
        let dir = tempfile::tempdir().unwrap();
        let journal = Journal::at(dir.path());
        let a = dir.path().join("a.txt");
        let b = dir.path().join("b.txt");
        std::fs::write(&a, "old a").unwrap();
        std::fs::write(&b, "old b").unwrap();

        // Staged, never committed: recovery leaves the old files.
        let mut t = journal.begin("test").unwrap();
        t.stage_bytes(&a, b"new a").unwrap();
        t.stage_bytes(&b, b"new b").unwrap();
        let staged_dir = t.dir.clone();
        std::mem::forget(t);
        assert_eq!(journal.recover().unwrap(), 0);
        assert!(!staged_dir.exists());
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "old a");

        // Committed, interrupted after the first file: recovery finishes the second.
        let mut t = journal.begin("test").unwrap();
        t.stage_bytes(&a, b"new a").unwrap();
        t.stage_bytes(&b, b"new b").unwrap();
        let manifest = Manifest {
            original_names: BTreeMap::new(),
            indexes: BTreeMap::new(),
            entries: t.entries.clone(),
            deletions: t.deletions.clone(),
            final_entries: t.final_entries.clone(),
        };
        std::fs::write(t.dir.join(MANIFEST), serde_json::to_vec(&manifest).unwrap()).unwrap();
        std::fs::write(t.dir.join(COMMITTED), b"").unwrap();
        let first_staged = t.entries[0].0.clone();
        place(&t.dir.join(&first_staged), &a, &t.dir.join("0.previous")).unwrap();
        assert_eq!(journal.pending(), 1);
        assert_eq!(
            std::fs::read_to_string(&b).unwrap(),
            "old b",
            "mixed before recovery"
        );
        assert_eq!(journal.recover().unwrap(), 1);
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "new a");
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "new b");
        assert_eq!(journal.pending(), 0);
    }
}

#[cfg(test)]
#[path = "tests/journal_recovery.rs"]
mod recovery_tests;
