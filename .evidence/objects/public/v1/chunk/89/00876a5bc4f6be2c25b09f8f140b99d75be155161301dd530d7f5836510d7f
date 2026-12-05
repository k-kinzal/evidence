use std::fs::{self, DirBuilder, File};
use std::io::{Read, Write};
use std::path::Path;

use zeroize::Zeroizing;

use crate::objects::EncryptionKey;
use crate::{Error, Result};

/// Checks a key directory or creates it with owner-only permissions when requested.
pub fn prepare_key_directory(dir: &Path, create: bool) -> Result<bool> {
    match fs::symlink_metadata(dir) {
        Ok(info) if !info.is_dir() => {
            return Err(Error::Invalid(
                "private key directory is not a real directory".into(),
            ));
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && !create => return Ok(false),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let mut builder = DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt as _;
                builder.mode(0o700);
            }
            match builder.create(dir) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    if !fs::symlink_metadata(dir)
                        .map_err(|e| Error::io(dir, e))?
                        .is_dir()
                    {
                        return Err(Error::Invalid(
                            "private key directory is not a real directory".into(),
                        ));
                    }
                }
                Err(e) => return Err(Error::io(dir, e)),
            }
        }
        Err(e) => return Err(Error::io(dir, e)),
    }
    Ok(true)
}

/// Generates and installs a key in a prepared directory, reusing a concurrent writer's key.
pub fn create_key(path: &Path) -> Result<EncryptionKey> {
    let dir = path
        .parent()
        .ok_or_else(|| Error::Invalid("missing key directory".into()))?;
    let mut bytes = Zeroizing::new([0; 32]);
    getrandom::fill(bytes.as_mut())
        .map_err(|_| Error::Invalid("system randomness unavailable".into()))?;
    let mut temporary = tempfile::NamedTempFile::new_in(dir).map_err(|e| Error::io(dir, e))?;
    temporary
        .as_file_mut()
        .write_all(bytes.as_ref())
        .and_then(|()| crate::fs::sync_file(temporary.as_file()))
        .map_err(|e| Error::io(path, e))?;
    match temporary.persist_noclobber(path) {
        Ok(_) => Ok(EncryptionKey::new(bytes)),
        Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => read_key(path)?
            .ok_or_else(|| Error::Invalid(format!("key disappeared at {}", path.display()))),
        Err(e) => Err(Error::io(path, e.error)),
    }
}

/// Reads a key from a prepared directory, verifying its type, size, and permissions.
pub fn read_key(path: &Path) -> Result<Option<EncryptionKey>> {
    let info = match fs::symlink_metadata(path) {
        Ok(info) => info,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::io(path, e)),
    };
    if !info.is_file() || info.len() != 32 {
        return Err(Error::Invalid(format!("invalid key at {}", path.display())));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if info.permissions().mode() & 0o077 != 0 {
            return Err(Error::Invalid(format!(
                "{} must be readable only by its owner",
                path.display()
            )));
        }
    }
    let mut key = Zeroizing::new([0; 32]);
    File::open(path)
        .and_then(|mut file| file.read_exact(key.as_mut()))
        .map_err(|e| Error::io(path, e))?;
    Ok(Some(EncryptionKey::new(key)))
}
