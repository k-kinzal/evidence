//! Replaceable storage port for immutable ledger facts (records, branch manifests, heads).
//!
//! `FsFactStorage` stores facts in Git-friendly fan-out directories; `MemoryFactStorage`
//! stores facts purely in memory for zero-I/O testing and embedded use.

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::RwLock;

use crate::fs::{read_bounded, write_once};
use crate::objects::{list_at, split_path};
use crate::{Error, MAX_RECORD, ObjectId, Result};

/// Replaceable storage backend for immutable ledger fact bytes.
pub trait FactStorage: fmt::Debug + Send + Sync {
    /// Prepares the backend for writes.
    fn initialize(&self) -> Result<()>;

    /// Reads an immutable record by its content ID.
    fn read_record(&self, id: ObjectId) -> Result<Option<Vec<u8>>>;

    /// Lists all immutable record IDs held by this backend.
    fn list_records(&self) -> Result<Vec<ObjectId>>;

    /// Persists an immutable record (idempotent when identical bytes exist).
    fn write_record(&self, id: ObjectId, bytes: &[u8]) -> Result<bool>;

    /// Reads an immutable branch manifest by its line ID.
    fn read_branch(&self, id: ObjectId) -> Result<Option<Vec<u8>>>;

    /// Lists all branch manifest IDs held by this backend.
    fn list_branches(&self) -> Result<Vec<ObjectId>>;

    /// Persists an immutable branch manifest.
    fn write_branch(&self, id: ObjectId, bytes: &[u8]) -> Result<bool>;
}

/// Filesystem/Git-compatible fan-out directory storage for immutable ledger facts.
#[derive(Debug, Clone)]
pub struct FsFactStorage {
    root: PathBuf,
}

impl FsFactStorage {
    /// Opens a filesystem fact store rooted at `root`.
    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Root directory of this store.
    pub fn root(&self) -> &std::path::Path {
        &self.root
    }

    /// On-disk path for a record ID.
    pub fn record_path(&self, id: ObjectId) -> PathBuf {
        split_path(&self.root.join("records"), &id)
    }

    /// On-disk path for a branch manifest ID.
    pub fn branch_path(&self, id: ObjectId) -> PathBuf {
        split_path(&self.root.join("branches"), &id)
    }
}

impl FactStorage for FsFactStorage {
    fn initialize(&self) -> Result<()> {
        let path = self.root.join("records");
        std::fs::create_dir_all(&path).map_err(|e| Error::io(path, e))
    }

    fn read_record(&self, id: ObjectId) -> Result<Option<Vec<u8>>> {
        read_bounded(&self.record_path(id), MAX_RECORD)
    }

    fn list_records(&self) -> Result<Vec<ObjectId>> {
        Ok(list_at(&self.root.join("records"))?)
    }

    fn write_record(&self, id: ObjectId, bytes: &[u8]) -> Result<bool> {
        write_once(&self.record_path(id), bytes)
    }

    fn read_branch(&self, id: ObjectId) -> Result<Option<Vec<u8>>> {
        read_bounded(&self.branch_path(id), MAX_RECORD)
    }

    fn list_branches(&self) -> Result<Vec<ObjectId>> {
        Ok(list_at(&self.root.join("branches"))?)
    }

    fn write_branch(&self, id: ObjectId, bytes: &[u8]) -> Result<bool> {
        write_once(&self.branch_path(id), bytes)
    }
}

/// Pure in-memory implementation of [`FactStorage`] for zero-I/O verification and embedded use.
#[derive(Debug, Default)]
pub struct MemoryFactStorage {
    records: RwLock<BTreeMap<ObjectId, Vec<u8>>>,
    branches: RwLock<BTreeMap<ObjectId, Vec<u8>>>,
}

impl MemoryFactStorage {
    /// Creates an empty in-memory fact store.
    pub fn new() -> Self {
        Self::default()
    }
}

impl FactStorage for MemoryFactStorage {
    fn initialize(&self) -> Result<()> {
        Ok(())
    }

    fn read_record(&self, id: ObjectId) -> Result<Option<Vec<u8>>> {
        let guard = self
            .records
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(guard.get(&id).cloned())
    }

    fn list_records(&self) -> Result<Vec<ObjectId>> {
        let guard = self
            .records
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(guard.keys().copied().collect())
    }

    fn write_record(&self, id: ObjectId, bytes: &[u8]) -> Result<bool> {
        let mut guard = self
            .records
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(existing) = guard.get(&id) {
            if existing.as_slice() != bytes {
                return Err(Error::Invalid(format!("immutable record {id} is corrupt")));
            }
            return Ok(false);
        }
        guard.insert(id, bytes.to_vec());
        Ok(true)
    }

    fn read_branch(&self, id: ObjectId) -> Result<Option<Vec<u8>>> {
        let guard = self
            .branches
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(guard.get(&id).cloned())
    }

    fn list_branches(&self) -> Result<Vec<ObjectId>> {
        let guard = self
            .branches
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(guard.keys().copied().collect())
    }

    fn write_branch(&self, id: ObjectId, bytes: &[u8]) -> Result<bool> {
        let mut guard = self
            .branches
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(existing) = guard.get(&id) {
            if existing.as_slice() != bytes {
                return Err(Error::Invalid(format!("immutable branch {id} is corrupt")));
            }
            return Ok(false);
        }
        guard.insert(id, bytes.to_vec());
        Ok(true)
    }
}
