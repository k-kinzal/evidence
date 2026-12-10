//! Undo journal for dependent adoptions evaluated under one exclusive writer lock.
use std::fs;
use std::path::{Path, PathBuf};

use super::{
    COMMITTED, Journal, MANIFEST, Manifest, apply, atomic_write, crash_point, metadata, move_path,
    sync_directory, sync_parent, sync_tree,
};
use crate::{Error, Result};

const OPERATION: &str = "operation";

/// Preserve the pre-operation value before making a provisional change visible to
/// subsequent steps. Readers hold the shared reader lock. The one operation
/// marker decides whether recovery keeps these changes or walks the undo log.
pub(super) fn provisional(dir: &Path, manifest: &Manifest) -> Result<bool> {
    let root = dir
        .parent()
        .ok_or_else(|| Error::Invalid("missing journal".into()))?
        .join(OPERATION);
    if !root.exists() {
        return Ok(false);
    }
    let undo = tempfile::Builder::new()
        .prefix("saving-")
        .tempdir_in(&root)
        .map_err(|e| Error::io(&root, e))?;
    let mut restore = Manifest::default();
    let mut created_dirs = std::collections::BTreeSet::new();
    let targets: std::collections::BTreeSet<_> = manifest
        .entries
        .iter()
        .chain(&manifest.final_entries)
        .map(|(name, p)| manifest.original_names.get(name).unwrap_or(p))
        .chain(&manifest.deletions)
        .collect();
    for (n, path) in targets.into_iter().enumerate() {
        for parent in path.ancestors().skip(1) {
            if metadata(parent)?.is_some() {
                break;
            }
            created_dirs.insert(parent.to_owned());
        }
        if metadata(path)?.is_some() {
            let name = format!("file-{n}");
            if let Some((_, target)) = manifest
                .entries
                .iter()
                .find(|(entry, _)| manifest.original_names.get(entry) == Some(path))
            {
                restore.original_names.insert(name.clone(), target.clone());
            }
            restore.entries.push((name, path.clone()));
        } else {
            restore.deletions.push(path.clone());
        }
    }
    let mut next = 0;
    for (path, changes) in &manifest.indexes {
        if metadata(path)?.is_none() {
            restore.deletions.push(path.clone());
            // Remove SQLite WAL/SHM sidecar files created alongside a brand-new database.
            for suffix in ["-wal", "-shm"] {
                let mut sidecar = path.as_os_str().to_os_string();
                sidecar.push(suffix);
                restore.deletions.push(PathBuf::from(sidecar));
            }
            continue;
        }
        let index = crate::index::Index::at(path);
        let keys: std::collections::BTreeSet<_> =
            changes.iter().map(|c| (&c.table, &c.key)).collect();
        for (table, key) in keys {
            let staged = if let Some(bytes) = index.get(table, key)? {
                let name = format!("row-{next}");
                next += 1;
                fs::write(undo.path().join(&name), bytes).map_err(|e| Error::io(undo.path(), e))?;
                Some(name)
            } else {
                None
            };
            restore
                .indexes
                .entry(path.clone())
                .or_default()
                .push(crate::index::Change {
                    table: table.clone(),
                    key: key.clone(),
                    staged,
                });
        }
    }
    if !created_dirs.is_empty() {
        let dirs = serde_json::to_vec(&created_dirs).map_err(|e| Error::Invalid(e.to_string()))?;
        atomic_write(&undo.path().join("directories"), &dirs)
            .map_err(|e| Error::io(undo.path(), e))?;
    }
    let bytes = serde_json::to_vec(&restore).map_err(|e| Error::Invalid(e.to_string()))?;
    atomic_write(&undo.path().join(MANIFEST), &bytes).map_err(|e| Error::io(undo.path(), e))?;
    sync_tree(undo.path())?;
    let number = next_sequence_number(&root)?;
    let ready = root.join(format!("{number:020}"));
    fs::rename(undo.path(), &ready).map_err(|e| Error::io(&ready, e))?;
    sync_directory(&root)?;
    let install = || {
        for (name, path) in &restore.entries {
            move_path(path, &ready.join(name))?;
            sync_directory(&ready)?;
            sync_parent(path)?;
        }
        apply(dir, manifest, false)
    };
    if let Err(error) = install() {
        if let Err(undo_error) = rollback(&ready) {
            atomic_write(&root.join("FAILED"), b"").map_err(|e| Error::io(&root, e))?;
            return Err(undo_error);
        }
        return Err(error);
    }
    Ok(true)
}

pub(super) fn recover(root: &Path) -> Result<usize> {
    let retired = root.join("completed-operation");
    if metadata(&retired)?.is_some() {
        fs::remove_dir_all(&retired).map_err(|e| Error::io(&retired, e))?;
        sync_parent(&retired)?;
    }
    let dir = root.join(OPERATION);
    if !dir.is_dir() {
        return Ok(0);
    }
    if dir.join("FAILED").is_file() {
        return Err(Error::Invalid(
            "previous operation rollback failed; manual inspection required".into(),
        ));
    }
    if dir.join(COMMITTED).is_file() {
        retire(&dir)?;
        return Ok(1);
    }
    // Replay each inverse exactly once, newest first. A removed staged file
    // means its rename already succeeded. Database row restoration is idempotent.
    let mut entries = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|e| Error::io(&dir, e))? {
        let entry = entry.map_err(|e| Error::io(&dir, e))?;
        if entry
            .file_name()
            .to_string_lossy()
            .bytes()
            .all(|c| c.is_ascii_digit())
        {
            entries.push(entry.path());
        }
    }
    entries.sort();
    for entry in entries.into_iter().rev() {
        rollback(&entry)?;
    }
    retire(&dir)?;
    Ok(0)
}

fn rollback(entry: &Path) -> Result<()> {
    let path = entry.join(MANIFEST);
    let bytes = fs::read(&path).map_err(|e| Error::io(&path, e))?;
    let undo: Manifest =
        serde_json::from_slice(&bytes).map_err(|e| Error::Invalid(e.to_string()))?;
    apply(entry, &undo, false)?;
    let directories = entry.join("directories");
    if directories.exists() {
        let bytes = fs::read(&directories).map_err(|e| Error::io(&directories, e))?;
        let dirs: Vec<PathBuf> =
            serde_json::from_slice(&bytes).map_err(|e| Error::Invalid(e.to_string()))?;
        for dir in dirs.into_iter().rev() {
            match fs::remove_dir(&dir) {
                Ok(()) => sync_parent(&dir)?,
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::NotFound | std::io::ErrorKind::DirectoryNotEmpty
                    ) => {}
                Err(e) => return Err(Error::io(dir, e)),
            }
        }
    }
    // Move the completed inverse out of the replay sequence atomically.
    let done = entry.with_extension("done");
    fs::rename(entry, &done).map_err(|e| Error::io(entry, e))?;
    sync_parent(entry)?;
    Ok(())
}

fn next_sequence_number(root: &Path) -> Result<u64> {
    let mut max = None::<u64>;
    for entry in fs::read_dir(root).map_err(|e| Error::io(root, e))? {
        let entry = entry.map_err(|e| Error::io(root, e))?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let stem = name.strip_suffix(".done").unwrap_or(&name);
        if !stem.is_empty()
            && stem.bytes().all(|b| b.is_ascii_digit())
            && let Ok(n) = stem.parse::<u64>()
        {
            max = Some(max.map_or(n, |cur| cur.max(n)));
        }
    }
    Ok(max.map_or(0, |n| n.saturating_add(1)))
}

fn retire(dir: &Path) -> Result<()> {
    let retired = dir.with_file_name("completed-operation");
    fs::rename(dir, &retired).map_err(|e| Error::io(dir, e))?;
    sync_parent(&retired)?;
    fs::remove_dir_all(&retired).map_err(|e| Error::io(&retired, e))?;
    sync_parent(&retired)
}

impl Journal {
    /// Runs dependent adoptions under the caller's exclusive lock with one
    /// durable commit decision. Recover an interrupted operation before starting.
    pub fn operation<T, E: From<Error>>(
        &self,
        evaluate: impl FnOnce() -> std::result::Result<T, E>,
    ) -> std::result::Result<T, E> {
        let root = self.root.join("journal");
        fs::create_dir_all(&root).map_err(|e| Error::io(&root, e))?;
        let dir = root.join(OPERATION);
        fs::create_dir(&dir).map_err(|e| Error::io(&dir, e))?;
        sync_directory(&root)?;
        match evaluate() {
            Ok(result) => {
                if dir.join("FAILED").exists() {
                    recover(&root)?;
                    return Err(Error::Invalid("an adoption failed during rollback".into()).into());
                }
                crash_point("before-commit");
                atomic_write(&dir.join(COMMITTED), b"").map_err(|e| Error::io(&dir, e))?;
                sync_directory(&dir)?;
                crash_point("after-first");
                crash_point("before-cleanup");
                retire(&dir)?;
                Ok(result)
            }
            Err(error) => {
                recover(&root)?;
                Err(error)
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn sequence_numbers_advance_monotonically_across_existing_and_done_entries() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(next_sequence_number(dir.path()).unwrap(), 0);
        fs::write(dir.path().join("00000000000000000000.done"), b"").unwrap();
        assert_eq!(next_sequence_number(dir.path()).unwrap(), 1);
        fs::write(dir.path().join("00000000000000000004"), b"").unwrap();
        assert_eq!(next_sequence_number(dir.path()).unwrap(), 5);
        fs::write(dir.path().join("notes.txt"), b"").unwrap();
        assert_eq!(next_sequence_number(dir.path()).unwrap(), 5);
    }
}
