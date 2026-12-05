//! Participant-local indexed state, updated by the worktree journal.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// A local state database. Reads from a new participant leave its filesystem untouched.
#[derive(Debug, Clone)]
pub struct Index(PathBuf);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Change {
    pub(crate) table: String,
    pub(crate) key: String,
    pub(crate) staged: Option<String>,
}

impl Index {
    /// Opens a handle to the index at this path.
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self(path.into())
    }

    /// Path used by the journal to replay committed changes.
    pub fn path(&self) -> &Path {
        &self.0
    }

    fn reader(&self) -> Result<Option<Connection>> {
        match std::fs::metadata(&self.0) {
            Ok(_) => {
                let db = Connection::open_with_flags(&self.0, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
                db.busy_timeout(std::time::Duration::from_secs(5))?;
                Ok(Some(db))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Error::io(&self.0, e)),
        }
    }

    /// Looks up one value by namespace and key.
    pub fn get(&self, table: &str, key: &str) -> Result<Option<Vec<u8>>> {
        let Some(db) = self.reader()? else {
            return Ok(None);
        };
        Ok(db
            .query_row(
                "SELECT value FROM entries WHERE namespace=?1 AND key=?2",
                params![table, key],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// Number of participant-local entries in a namespace.
    pub fn count(&self, table: &str) -> Result<i64> {
        let Some(db) = self.reader()? else {
            return Ok(0);
        };
        Ok(db.query_row(
            "SELECT COUNT(*) FROM entries WHERE namespace=?1",
            [table],
            |row| row.get(0),
        )?)
    }

    /// Lists rows of one namespace in insertion order.
    pub fn entries(&self, table: &str) -> Result<Vec<(String, Vec<u8>)>> {
        let Some(db) = self.reader()? else {
            return Ok(Vec::new());
        };
        let mut query =
            db.prepare("SELECT key, value FROM entries WHERE namespace=?1 ORDER BY rowid")?;
        Ok(query
            .query_map([table], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Index range for keys beginning with a complete identifier and its separator.
    pub(crate) fn prefix(&self, table: &str, prefix: &str) -> Result<Vec<(String, Vec<u8>)>> {
        let Some(db) = self.reader()? else {
            return Ok(Vec::new());
        };
        let high = format!("{prefix}\u{10ffff}");
        let mut query = db.prepare("SELECT key,value FROM entries WHERE namespace=?1 AND key >= ?2 AND key < ?3 ORDER BY key")?;
        Ok(query
            .query_map(params![table, prefix, high], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Namespaces present in the participant-local index.
    pub fn namespaces(&self) -> Result<Vec<String>> {
        let Some(db) = self.reader()? else {
            return Ok(Vec::new());
        };
        let mut query = db.prepare("SELECT DISTINCT namespace FROM entries ORDER BY namespace")?;
        Ok(query
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub(crate) fn apply(&self, directory: &Path, changes: &[Change]) -> Result<()> {
        if let Some(parent) = self.0.parent() {
            std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
        }
        let mut db = Connection::open(&self.0)?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        #[cfg(debug_assertions)]
        let fast_io = std::env::var_os("EVIDENCE_TEST_FAST_IO").is_some();
        #[cfg(not(debug_assertions))]
        let fast_io = false;
        let sync_mode = if fast_io { "OFF" } else { "NORMAL" };
        db.execute_batch(&format!(
            "PRAGMA journal_mode = WAL; PRAGMA synchronous = {sync_mode};"
        ))?;
        let tx = db.transaction()?;
        tx.execute_batch("CREATE TABLE IF NOT EXISTS entries (
            namespace TEXT NOT NULL, key TEXT NOT NULL, value BLOB NOT NULL, UNIQUE(namespace,key))")?;
        for change in changes {
            if let Some(name) = &change.staged {
                let path = directory.join(name);
                let bytes = std::fs::read(&path).map_err(|e| Error::io(path, e))?;
                tx.execute(
                    "INSERT INTO entries(namespace,key,value) VALUES (?1,?2,?3)
                    ON CONFLICT(namespace,key) DO UPDATE SET value=excluded.value",
                    params![change.table, change.key, bytes],
                )?;
            } else {
                tx.execute(
                    "DELETE FROM entries WHERE namespace=?1 AND key=?2",
                    params![change.table, change.key],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }
}
