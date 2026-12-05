//! Filesystem operations for publishing and reading ledger data.

use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;

use crate::{Error, Result};

/// Reads a regular file up to a byte limit, or returns absence.
pub fn read_bounded(path: &Path, limit: usize) -> Result<Option<Vec<u8>>> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(Error::io(path, error)),
    };
    if !metadata.is_file() || metadata.len() > limit as u64 {
        return Err(Error::Invalid(format!("invalid file {}", path.display())));
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| {
            file.take((limit as u64).saturating_add(1))
                .read_to_end(&mut bytes)
        })
        .map_err(|error| Error::io(path, error))?;
    if bytes.len() > limit {
        return Err(Error::Invalid(format!("invalid file {}", path.display())));
    }
    Ok(Some(bytes))
}

/// Creates a file atomically. An existing file must contain identical bytes.
pub fn write_once(path: &Path, bytes: &[u8]) -> Result<bool> {
    let parent = path
        .parent()
        .ok_or_else(|| Error::Invalid("missing object directory".into()))?;
    fs::create_dir_all(parent).map_err(|error| Error::io(parent, error))?;
    let mut file =
        tempfile::NamedTempFile::new_in(parent).map_err(|error| Error::io(parent, error))?;
    file.write_all(bytes)
        .map_err(|error| Error::io(file.path(), error))?;
    match file.persist_noclobber(path) {
        Ok(_) => Ok(true),
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
            if read_bounded(path, bytes.len())?.as_deref() != Some(bytes) {
                return Err(Error::Invalid(format!(
                    "immutable file {} is corrupt",
                    path.display()
                )));
            }
            Ok(false)
        }
        Err(error) => Err(Error::io(path, error.error)),
    }
}

/// Synchronizes a file or directory descriptor to durable storage.
///
/// In debug/test builds, setting `EVIDENCE_TEST_FAST_IO=1` skips hardware flush barriers
/// (`F_FULLFSYNC` on macOS) so broad in-process verification loops run in seconds without
/// drive-cache contention. Release builds always perform a full sync.
pub(crate) fn sync_file(file: &fs::File) -> io::Result<()> {
    #[cfg(debug_assertions)]
    if std::env::var_os("EVIDENCE_TEST_FAST_IO").is_some() {
        return Ok(());
    }
    file.sync_all()
}

/// Writes `bytes` to `path` atomically.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(bytes)?;
    sync_file(tmp.as_file())?;
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
}
