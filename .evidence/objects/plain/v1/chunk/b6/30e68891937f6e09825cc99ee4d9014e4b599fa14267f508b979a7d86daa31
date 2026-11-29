//! Serve an Evidence peer as a Core extension.

use std::path::Path;

use evidence::{Error, Extension, Result, distributed};

/// Serve the records of a worktree or bare peer over TCP.
/// The request is a listen address, and the call serves in the foreground.
#[derive(Debug, Default)]
pub struct Daemon;

impl Extension for Daemon {
    type Request = String;
    type Response = ();
    type Error = Error;

    fn call(&self, directory: &Path, listen: String) -> Result<()> {
        let directory = std::fs::canonicalize(directory).map_err(|source| Error::Io {
            path: directory.to_owned(),
            source,
        })?;
        distributed::serve(&directory, &listen)
    }
}
