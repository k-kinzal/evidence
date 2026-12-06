//! Replaceable storage ports for immutable ledger facts and chunked shared object parts.
//!
//! `FsFactStorage` stores facts in Git-friendly fan-out directories; `MemoryFactStorage` and
//! `MemoryPartStorage` store facts and shared parts purely in memory for zero-I/O simulation,
//! testing, and embedded use.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use crate::fs::{read_bounded, write_once};
use crate::objects::{list_at, split_path};
use crate::{Error, MAX_RECORD, ObjectId, Part, Result, Visibility};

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

/// Replaceable storage backend for immutable chunked shared object parts (manifests and chunks).
pub trait PartStorage: fmt::Debug + Send + Sync {
    /// Reads a part's raw bytes if present.
    fn read_part(&self, part: Part) -> Result<Option<Vec<u8>>>;

    /// Persists a part create-only; identical existing bytes return `Ok(false)`.
    fn write_part(&self, part: Part, bytes: &[u8]) -> Result<bool>;

    /// Reports whether the part is present in this store.
    fn contains_part(&self, part: Part) -> bool;

    /// Lists all part IDs held for a `(visibility, manifest)` namespace.
    fn list_parts(&self, visibility: Visibility, manifest: bool) -> Result<Vec<ObjectId>>;

    /// Removes a part during garbage collection. Returns `true` if removed.
    fn remove_part(&self, part: Part) -> Result<bool>;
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

/// Pure in-memory implementation of [`FactStorage`] for zero-I/O verification, simulation, and embedding.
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

    /// Overwrites raw bytes of a record directly (for corruption testing in simulations).
    pub fn corrupt_record_for_test(&self, id: ObjectId, bytes: Vec<u8>) {
        let mut guard = self
            .records
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.insert(id, bytes);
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

/// Filesystem implementation of [`PartStorage`] backed by `public/v1` and `confidential/v1`
/// fan-out directories (matching [`crate::SharedObjects::at`]).
#[derive(Debug, Clone)]
pub struct FsPartStorage {
    root: PathBuf,
    fallbacks: Vec<PathBuf>,
}

impl FsPartStorage {
    /// Opens a filesystem part store rooted at `root`.
    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            fallbacks: Vec::new(),
        }
    }

    pub(crate) fn with_fallbacks(mut self, fallbacks: Vec<PathBuf>) -> Self {
        self.fallbacks = fallbacks;
        self
    }

    fn chunks(&self, visibility: Visibility) -> crate::objects::ChunkStore {
        let dir = match visibility {
            Visibility::Public => "public/v1",
            Visibility::Confidential => "confidential/v1",
        };
        crate::objects::ChunkStore::new(self.root.join(dir), self.root.join("tmp"))
            .with_fallbacks(self.fallbacks.iter().map(|r| r.join(dir)).collect())
    }
}

impl PartStorage for FsPartStorage {
    fn read_part(&self, part: Part) -> Result<Option<Vec<u8>>> {
        match self
            .chunks(part.visibility)
            .read_part(part.manifest, &part.id)
        {
            Ok(bytes) => Ok(Some(bytes)),
            Err(crate::objects::Error::NotFound(_)) => Ok(None),
            Err(err) => Err(err.into()),
        }
    }

    fn write_part(&self, part: Part, bytes: &[u8]) -> Result<bool> {
        let existed = self.contains_part(part);
        self.chunks(part.visibility)
            .import_part(part.manifest, &part.id, bytes)?;
        Ok(!existed)
    }

    fn contains_part(&self, part: Part) -> bool {
        self.chunks(part.visibility)
            .read_part(part.manifest, &part.id)
            .is_ok()
    }

    fn list_parts(&self, visibility: Visibility, manifest: bool) -> Result<Vec<ObjectId>> {
        let dir = match visibility {
            Visibility::Public => "public/v1",
            Visibility::Confidential => "confidential/v1",
        };
        let kind = if manifest { "manifest" } else { "chunk" };
        let mut ids = BTreeSet::new();
        for base in std::iter::once(&self.root).chain(&self.fallbacks) {
            ids.extend(list_at(&base.join(dir).join(kind))?);
        }
        Ok(ids.into_iter().collect())
    }

    fn remove_part(&self, part: Part) -> Result<bool> {
        let dir = match part.visibility {
            Visibility::Public => "public/v1",
            Visibility::Confidential => "confidential/v1",
        };
        let kind = if part.manifest { "manifest" } else { "chunk" };
        let path = split_path(&self.root.join(dir).join(kind), &part.id);
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(Error::io(path, e)),
        }
    }
}

/// Pure in-memory implementation of [`PartStorage`] for zero-I/O chunked shared objects.
#[derive(Debug, Default)]
pub struct MemoryPartStorage {
    parts: RwLock<BTreeMap<Part, Vec<u8>>>,
}

impl MemoryPartStorage {
    /// Creates an empty in-memory shared part store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Overwrites raw bytes of a part directly (for corruption testing in simulations).
    pub fn corrupt_part_for_test(&self, part: Part, bytes: Vec<u8>) {
        let mut guard = self
            .parts
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.insert(part, bytes);
    }
}

impl PartStorage for MemoryPartStorage {
    fn read_part(&self, part: Part) -> Result<Option<Vec<u8>>> {
        let guard = self
            .parts
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(guard.get(&part).cloned())
    }

    fn write_part(&self, part: Part, bytes: &[u8]) -> Result<bool> {
        let mut guard = self
            .parts
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(existing) = guard.get(&part) {
            if existing.as_slice() != bytes {
                return Err(Error::Invalid(format!(
                    "immutable shared part {} is corrupt",
                    part.id
                )));
            }
            return Ok(false);
        }
        guard.insert(part, bytes.to_vec());
        Ok(true)
    }

    fn contains_part(&self, part: Part) -> bool {
        let guard = self
            .parts
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.contains_key(&part)
    }

    fn list_parts(&self, visibility: Visibility, manifest: bool) -> Result<Vec<ObjectId>> {
        let guard = self
            .parts
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(guard
            .keys()
            .filter(|p| p.visibility == visibility && p.manifest == manifest)
            .map(|p| p.id)
            .collect())
    }

    fn remove_part(&self, part: Part) -> Result<bool> {
        let mut guard = self
            .parts
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(guard.remove(&part).is_some())
    }
}

/// Layered [`PartStorage`] that writes to an ephemeral upper layer while reading through a base store.
#[derive(Debug)]
pub struct OverlayPartStorage {
    upper: Arc<dyn PartStorage>,
    base: Arc<dyn PartStorage>,
}

impl OverlayPartStorage {
    /// Creates an overlay storing new writes in `upper` and falling back to `base` on reads.
    pub fn new(upper: Arc<dyn PartStorage>, base: Arc<dyn PartStorage>) -> Self {
        Self { upper, base }
    }
}

impl PartStorage for OverlayPartStorage {
    fn read_part(&self, part: Part) -> Result<Option<Vec<u8>>> {
        if let Some(bytes) = self.upper.read_part(part)? {
            return Ok(Some(bytes));
        }
        self.base.read_part(part)
    }

    fn write_part(&self, part: Part, bytes: &[u8]) -> Result<bool> {
        if let Some(existing) = self.base.read_part(part)? {
            if existing.as_slice() != bytes {
                return Err(Error::Invalid(format!(
                    "immutable shared part {} is corrupt",
                    part.id
                )));
            }
            return Ok(false);
        }
        self.upper.write_part(part, bytes)
    }

    fn contains_part(&self, part: Part) -> bool {
        self.upper.contains_part(part) || self.base.contains_part(part)
    }

    fn list_parts(&self, visibility: Visibility, manifest: bool) -> Result<Vec<ObjectId>> {
        let mut ids: BTreeSet<ObjectId> = self
            .upper
            .list_parts(visibility, manifest)?
            .into_iter()
            .collect();
        ids.extend(self.base.list_parts(visibility, manifest)?);
        Ok(ids.into_iter().collect())
    }

    fn remove_part(&self, part: Part) -> Result<bool> {
        self.upper.remove_part(part)
    }
}

/// Participant-local mutable metadata (receipts and adopted heads) kept purely in memory.
#[derive(Debug, Default)]
pub(crate) struct MemoryLocalState {
    receipts: RwLock<BTreeSet<(String, ObjectId)>>,
    heads: RwLock<BTreeMap<(String, String), ObjectId>>,
}

impl MemoryLocalState {
    pub(crate) fn mark_receipt(&self, name: &str, id: ObjectId) {
        let mut guard = self
            .receipts
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.insert((name.to_owned(), id));
    }

    pub(crate) fn has_receipt(&self, name: &str, id: ObjectId) -> bool {
        let guard = self
            .receipts
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.contains(&(name.to_owned(), id))
    }

    pub(crate) fn set_head(&self, line: &str, id: &str, hash: ObjectId) {
        let mut guard = self
            .heads
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.insert((line.to_owned(), id.to_owned()), hash);
    }

    pub(crate) fn get_head(&self, line: &str, id: &str) -> Option<ObjectId> {
        let guard = self
            .heads
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.get(&(line.to_owned(), id.to_owned())).copied()
    }

    pub(crate) fn heads_for_line(&self, line: &str) -> BTreeMap<String, ObjectId> {
        let guard = self
            .heads
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard
            .iter()
            .filter(|((l, _), _)| l == line)
            .map(|((_, id), &hash)| (id.clone(), hash))
            .collect()
    }
}
