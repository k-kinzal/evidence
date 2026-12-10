use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Write, copy, sink};
use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::objects::{
    self, ChunkReader, ChunkStore, EntryKind, ObjectId, ObjectKind, Store, Tree, VerifyReport,
};
use crate::storage::{MemoryPartStorage, OverlayPartStorage, PartStorage};
use crate::{Error, Result};

/// Confidentiality class of a shared object space, independent of client record semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    /// Publicly readable content and Merkle directory trees.
    Public,
    /// Confidential content protected by encryption or dependency-possession grants.
    Confidential,
}

/// Address of a manifest or chunk in a shared object store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Part {
    /// Confidentiality class of the object space.
    pub visibility: Visibility,
    /// True for a manifest, false for a data chunk.
    pub manifest: bool,
    /// Digest of this part.
    pub id: ObjectId,
}

impl Part {
    fn manifest(visibility: Visibility, id: ObjectId) -> Self {
        Self {
            visibility,
            manifest: true,
            id,
        }
    }
}

/// Integrity and availability summary of shared objects in a (possibly partial) replica.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SharedVerifyReport {
    /// Objects and parts checked.
    pub checked: usize,
    /// Referenced objects absent from this replica (normal in a partial replica).
    pub missing: Vec<ObjectId>,
    /// Objects whose stored bytes failed digest or structural verification.
    pub corrupt: Vec<ObjectId>,
}

#[derive(Debug, Clone)]
enum SharedBackend {
    Fs {
        root: PathBuf,
        fallbacks: Vec<PathBuf>,
    },
    Port(Arc<dyn PartStorage>),
}

/// Chunked objects shared through Git, a peer, or a replaceable [`PartStorage`] backend.
#[derive(Debug, Clone)]
pub struct SharedObjects {
    backend: SharedBackend,
    reserved_names: &'static [&'static str],
}

impl SharedObjects {
    /// Opens a shared object directory without creating it.
    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self {
            backend: SharedBackend::Fs {
                root: root.into(),
                fallbacks: Vec::new(),
            },
            reserved_names: &[],
        }
    }

    /// Creates a pure in-memory shared object store for zero-I/O simulation and embedded use.
    pub fn in_memory() -> Self {
        Self::with_storage(Arc::new(MemoryPartStorage::new()))
    }

    /// Creates a shared object store backed by a replaceable [`PartStorage`] port.
    pub fn with_storage(storage: Arc<dyn PartStorage>) -> Self {
        Self {
            backend: SharedBackend::Port(storage),
            reserved_names: &[],
        }
    }

    pub(crate) fn overlay(&self, root: PathBuf) -> Self {
        match &self.backend {
            SharedBackend::Fs {
                root: base,
                fallbacks,
            } => {
                let fallbacks = std::iter::once(base.clone())
                    .chain(fallbacks.iter().cloned())
                    .collect();
                Self {
                    backend: SharedBackend::Fs { root, fallbacks },
                    reserved_names: self.reserved_names,
                }
            }
            SharedBackend::Port(base) => self.overlay_memory_with(Arc::clone(base)),
        }
    }

    pub(crate) fn overlay_memory(&self) -> Self {
        match &self.backend {
            SharedBackend::Port(base) => self.overlay_memory_with(Arc::clone(base)),
            SharedBackend::Fs { root, fallbacks } => {
                let fs_base: Arc<dyn PartStorage> = Arc::new(
                    crate::storage::FsPartStorage::at(root.clone())
                        .with_fallbacks(fallbacks.clone()),
                );
                self.overlay_memory_with(fs_base)
            }
        }
    }

    fn overlay_memory_with(&self, base: Arc<dyn PartStorage>) -> Self {
        let upper: Arc<dyn PartStorage> = Arc::new(MemoryPartStorage::new());
        Self {
            backend: SharedBackend::Port(Arc::new(OverlayPartStorage::new(upper, base))),
            reserved_names: self.reserved_names,
        }
    }

    pub(crate) fn store_path(&self) -> Option<&std::path::Path> {
        match &self.backend {
            SharedBackend::Fs { root, .. } => Some(root),
            SharedBackend::Port(_) => None,
        }
    }

    /// Only parts reachable from published versions are transferable.
    pub fn published_parts(
        &self,
        roots: impl IntoIterator<Item = ObjectRoot>,
    ) -> Result<HashSet<Part>> {
        let mut parts = HashSet::new();
        let mut trees = HashSet::new();
        let mut pending: Vec<_> = roots.into_iter().collect();
        while let Some(root) = pending.pop() {
            let key = Part::manifest(root.visibility, root.id);
            let first = parts.insert(key);
            let tree = root.visibility == Visibility::Public
                && root.kind == ObjectKind::Tree
                && trees.insert(key);
            if !first && !tree {
                continue;
            }
            let chunks = self.chunks(root.visibility);
            if !chunks.contains(&root.id) {
                continue;
            }
            for id in chunks.manifest_chunks(&root.id)? {
                parts.insert(Part {
                    id,
                    manifest: false,
                    ..key
                });
            }
            if tree {
                let reader = chunks.open(&root.id)?;
                let size = reader.size();
                if let Ok((tree, ids)) = read_tree(reader, size, self.reserved_names) {
                    pending.extend(tree.entries().iter().zip(ids).map(|(entry, id)| {
                        ObjectRoot::public(
                            id,
                            if entry.kind == EntryKind::Tree {
                                ObjectKind::Tree
                            } else {
                                ObjectKind::Blob
                            },
                        )
                    }));
                }
            }
        }
        Ok(parts)
    }

    /// Rejects client-reserved path components when reading or publishing shared trees.
    #[must_use]
    pub fn with_reserved_names(mut self, names: &'static [&'static str]) -> Self {
        self.reserved_names = names;
        self
    }

    fn chunks(&self, visibility: Visibility) -> ChunkStore {
        match &self.backend {
            SharedBackend::Fs { root, fallbacks } => {
                let dir = match visibility {
                    Visibility::Public => "public/v1",
                    Visibility::Confidential => "confidential/v1",
                };
                ChunkStore::new(root.join(dir), root.join("tmp"))
                    .with_fallbacks(fallbacks.iter().map(|r| r.join(dir)).collect())
            }
            SharedBackend::Port(storage) => {
                ChunkStore::with_storage(Arc::clone(storage), visibility)
            }
        }
    }

    /// Reports whether the address of a shared object is available locally.
    pub fn contains(&self, visibility: Visibility, id: &ObjectId) -> bool {
        self.chunks(visibility).contains(id)
    }

    /// Opens a shared byte stream, with its length and content digest.
    pub fn open(
        &self,
        visibility: Visibility,
        id: &ObjectId,
    ) -> std::result::Result<ChunkReader, objects::Error> {
        self.chunks(visibility).open(id)
    }

    /// Stores a byte stream and returns its shared address.
    pub fn put(
        &self,
        visibility: Visibility,
        input: impl Read,
    ) -> std::result::Result<ObjectId, objects::Error> {
        self.chunks(visibility).put(input)
    }

    /// Publishes the address only after the producer has written the complete stream.
    pub fn write_stream<E: From<objects::Error>>(
        &self,
        visibility: Visibility,
        produce: impl FnOnce(&mut dyn Write) -> std::result::Result<(), E>,
    ) -> std::result::Result<ObjectId, E> {
        let chunks = self.chunks(visibility);
        let mut writer = chunks.writer();
        produce(&mut writer)?;
        Ok(writer.finish()?)
    }

    /// Verifies the complete streams in one visibility space.
    pub fn verify_visibility(
        &self,
        visibility: Visibility,
    ) -> std::result::Result<VerifyReport, objects::Error> {
        self.chunks(visibility).verify()
    }

    /// Reads and verifies a protocol part, returning absence for missing content.
    pub fn read(&self, key: Part) -> Result<Option<Vec<u8>>> {
        match self.chunks(key.visibility).read_part(key.manifest, &key.id) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(objects::Error::NotFound(_)) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    pub(crate) fn write(&self, key: Part, bytes: &[u8]) -> Result<()> {
        self.chunks(key.visibility)
            .import_part(key.manifest, &key.id, bytes)?;
        Ok(())
    }

    /// Checks all available shared manifests and chunk parts.
    pub fn verify(&self) -> Result<VerifyReport> {
        let mut all = VerifyReport::default();
        for visibility in [Visibility::Public, Visibility::Confidential] {
            let report = self.chunks(visibility).verify_available()?;
            all.checked += report.checked;
            all.corrupt.extend(report.corrupt);
        }
        Ok(all)
    }

    /// Verifies referenced roots, distinguishing partial-replica absence (`missing`) from
    /// integrity failures (`corrupt`).
    pub fn verify_roots(
        &self,
        roots: impl IntoIterator<Item = ObjectRoot>,
    ) -> Result<SharedVerifyReport> {
        let available = self.verify()?;
        let mut report = SharedVerifyReport {
            checked: available.checked,
            missing: Vec::new(),
            corrupt: available.corrupt,
        };
        let mut seen = HashMap::new();
        let public_chunks = self.chunks(Visibility::Public);
        let confidential_chunks = self.chunks(Visibility::Confidential);
        for root in roots {
            report.checked += 1;
            match root.visibility {
                Visibility::Public => {
                    match import(
                        None,
                        &public_chunks,
                        (root.kind, root.id),
                        None,
                        &mut seen,
                        0,
                        self.reserved_names,
                    ) {
                        Ok(_) => {}
                        Err(Error::Object(objects::Error::NotFound(_))) => {
                            report.missing.push(root.id);
                        }
                        Err(_) => {
                            report.corrupt.push(root.id);
                        }
                    }
                }
                Visibility::Confidential => match confidential_chunks.open(&root.id) {
                    Ok(mut reader) => {
                        if let Err(err) = copy(&mut reader, &mut sink()) {
                            let is_missing = err.kind() == std::io::ErrorKind::NotFound
                                || err
                                    .get_ref()
                                    .and_then(|e| e.downcast_ref::<objects::Error>())
                                    .is_some_and(objects::Error::is_missing);
                            if is_missing {
                                report.missing.push(root.id);
                            } else {
                                report.corrupt.push(root.id);
                            }
                        }
                    }
                    Err(objects::Error::NotFound(_)) => report.missing.push(root.id),
                    Err(_) => report.corrupt.push(root.id),
                },
            }
        }
        report.missing.sort_unstable();
        report.missing.dedup();
        report.corrupt.sort_unstable();
        report.corrupt.dedup();
        Ok(report)
    }

    /// Removes shared manifests and chunks unreachable from `live_roots`.
    pub fn gc(&self, live_roots: impl IntoIterator<Item = ObjectRoot>) -> Result<usize> {
        let live = self.published_parts(live_roots)?;
        let mut removed = 0;
        for visibility in [Visibility::Public, Visibility::Confidential] {
            let keep_manifests: HashSet<ObjectId> = live
                .iter()
                .filter(|p| p.visibility == visibility && p.manifest)
                .map(|p| p.id)
                .collect();
            let keep_chunks: HashSet<ObjectId> = live
                .iter()
                .filter(|p| p.visibility == visibility && !p.manifest)
                .map(|p| p.id)
                .collect();
            removed += self.chunks(visibility).gc(&keep_manifests, &keep_chunks)?;
        }
        Ok(removed)
    }
}

/// Reference to a shared public object or confidential stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ObjectRoot {
    /// Confidentiality class of the referenced object space.
    pub visibility: Visibility,
    /// Shared manifest digest.
    pub id: ObjectId,
    /// Content kind (blobs or Merkle trees for public objects; opaque blob stream when confidential).
    pub kind: ObjectKind,
}

impl ObjectRoot {
    /// Manifest visibility and address.
    pub fn manifest(self) -> (Visibility, ObjectId) {
        (self.visibility, self.id)
    }

    /// Names the shared manifest of a public file or directory.
    pub fn public(id: ObjectId, kind: ObjectKind) -> Self {
        Self {
            visibility: Visibility::Public,
            id,
            kind,
        }
    }

    /// Names a confidential shared stream by its manifest.
    pub fn confidential(id: ObjectId) -> Self {
        Self {
            visibility: Visibility::Confidential,
            id,
            kind: ObjectKind::Blob,
        }
    }
}

impl SharedObjects {
    /// Copies the object closure into this store, verifying parts as they arrive.
    /// Returns false if the source does not have all the required content.
    pub fn copy_from(
        &self,
        roots: impl IntoIterator<Item = ObjectRoot>,
        mut get: impl FnMut(Part) -> Result<Option<Vec<u8>>>,
    ) -> Result<bool> {
        let mut work: Vec<_> = roots
            .into_iter()
            .map(|root| {
                (
                    Part::manifest(root.visibility, root.id),
                    root.visibility == Visibility::Public && root.kind == ObjectKind::Tree,
                )
            })
            .collect();
        let mut seen = HashSet::new();
        let mut trees = HashSet::new();
        let mut complete = true;
        while let Some((key, directory)) = work.pop() {
            let first = seen.insert(key);
            if first && self.read(key)?.is_none() {
                if let Some(bytes) = get(key)? {
                    self.write(key, &bytes)?;
                } else {
                    complete = false;
                    seen.remove(&key);
                    continue;
                }
            }
            if !key.manifest {
                continue;
            }
            let chunks = self.chunks(key.visibility);
            let mut directory_ready = true;
            if first || directory {
                for id in chunks.manifest_chunks(&key.id)? {
                    let part = Part {
                        manifest: false,
                        id,
                        ..key
                    };
                    if self.read(part)?.is_none() {
                        if let Some(bytes) = get(part)? {
                            self.write(part, &bytes)?;
                        } else {
                            complete = false;
                            directory_ready = false;
                            continue;
                        }
                    }
                    seen.insert(part);
                }
            }
            if directory && directory_ready && trees.insert(key.id) {
                let reader = chunks.open(&key.id)?;
                let size = reader.size();
                let (tree, ids) = read_tree(reader, size, self.reserved_names)?;
                work.extend(
                    tree.entries()
                        .iter()
                        .zip(ids)
                        .map(|(entry, id)| (Part { id, ..key }, entry.kind == EntryKind::Tree)),
                );
            }
        }
        Ok(complete)
    }

    /// Publishes a public object closure, returning the root manifest ID.
    pub fn publish_snapshot(
        &self,
        store: &Store,
        kind: ObjectKind,
        id: ObjectId,
    ) -> Result<ObjectId> {
        if kind == ObjectKind::Tree {
            validate_store_tree_symlinks(store, id, self.reserved_names)?;
        }
        export(
            store,
            &self.chunks(Visibility::Public),
            (kind, id),
            &mut HashMap::new(),
            0,
            self.reserved_names,
        )
    }

    /// Reads the logical identity advertised by a shared public manifest.
    pub fn snapshot_id(&self, manifest: ObjectId, kind: ObjectKind) -> Result<ObjectId> {
        let chunks = self.chunks(Visibility::Public);
        let reader = chunks.open(&manifest)?;
        if kind == ObjectKind::Tree {
            let size = reader.size();
            let (tree, _) = read_tree(reader, size, self.reserved_names)?;
            Ok(tree.id())
        } else {
            Ok(reader.digest())
        }
    }

    /// Lists the relative paths and logical content IDs of files in a shared directory.
    /// Only directory data is needed, so a partial replica can list files it cannot open.
    pub fn files(&self, root: ObjectId) -> Result<BTreeMap<String, ObjectId>> {
        Ok(self
            .entries(root)?
            .into_iter()
            .filter_map(|(path, (kind, id))| (kind != EntryKind::Tree).then_some((path, id)))
            .collect())
    }

    /// Enumerates every path in a shared tree, including empty directories.
    pub fn entries(&self, root: ObjectId) -> Result<BTreeMap<String, (EntryKind, ObjectId)>> {
        let mut entries = BTreeMap::new();
        let mut pending = vec![(String::new(), root, 0)];
        while let Some((parent, address, depth)) = pending.pop() {
            let (tree, children) = self.directory(address, depth)?;
            for (entry, address) in tree.entries().iter().zip(children) {
                let path = format!("{parent}{}", entry.name);
                if entry.kind == EntryKind::Tree {
                    pending.push((format!("{path}/"), address, depth + 1));
                }
                entries.insert(path, (entry.kind, entry.id));
            }
        }
        Ok(entries)
    }

    /// Resolves a file in a shared directory to its shared address.
    /// Only directories on the requested path need to be available.
    pub fn resolve_file(&self, root: ObjectId, path: &str) -> Result<Option<ObjectId>> {
        let mut current = root;
        let mut components = path.split('/').enumerate().peekable();
        while let Some((depth, name)) = components.next() {
            let (tree, children) = self.directory(current, depth)?;
            let Some((entry, address)) = tree
                .entries()
                .iter()
                .zip(children)
                .find(|(entry, _)| entry.name == name)
            else {
                return Ok(None);
            };
            match (entry.kind == EntryKind::Tree, components.peek().is_some()) {
                (true, true) => current = address,
                (false, false) => return Ok(Some(address)),
                _ => return Ok(None),
            }
        }
        Ok(None)
    }

    fn directory(&self, address: ObjectId, depth: usize) -> Result<(Tree, Vec<ObjectId>)> {
        if depth > MAX_DEPTH {
            return Err(Error::Invalid(
                "snapshot exceeds the directory depth limit".into(),
            ));
        }
        let reader = self.open(Visibility::Public, &address)?;
        let size = reader.size();
        read_tree(reader, size, self.reserved_names)
    }

    /// Restores a verified shared public object closure into the local store.
    pub fn restore_snapshot(
        &self,
        store: &Store,
        manifest: ObjectId,
        kind: ObjectKind,
    ) -> Result<ObjectId> {
        import(
            Some(store),
            &self.chunks(Visibility::Public),
            (kind, manifest),
            None,
            &mut HashMap::new(),
            0,
            self.reserved_names,
        )
    }

    /// Checks available public chunks and verifies the supplied complete snapshot roots.
    pub fn verify_snapshots(
        &self,
        roots: impl IntoIterator<Item = (ObjectKind, ObjectId)>,
    ) -> Result<VerifyReport> {
        let chunks = self.chunks(Visibility::Public);
        let mut report = chunks.verify()?;
        let mut seen = HashMap::new();
        for root in roots {
            if import(None, &chunks, root, None, &mut seen, 0, self.reserved_names).is_err() {
                report.corrupt.push(root.1);
            }
        }
        report.corrupt.sort_unstable();
        report.corrupt.dedup();
        Ok(report)
    }
}

const TREE_MAGIC: &[u8; 8] = b"EVPTREE1";
const MAX_DEPTH: usize = 256;

fn invalid() -> Error {
    Error::Invalid("invalid shared public snapshot".into())
}

fn export(
    store: &Store,
    chunks: &ChunkStore,
    object: (ObjectKind, ObjectId),
    seen: &mut HashMap<(ObjectKind, ObjectId), ObjectId>,
    depth: usize,
    reserved_names: &[&str],
) -> Result<ObjectId> {
    if depth > MAX_DEPTH {
        return Err(invalid());
    }
    if let Some(manifest) = seen.get(&object) {
        return Ok(*manifest);
    }
    let (kind, id) = object;
    let manifest = match kind {
        ObjectKind::Blob => {
            let manifest = chunks.put(store.open_blob(&id)?)?;
            if chunks.open(&manifest)?.digest() != id {
                return Err(invalid());
            }
            manifest
        }
        ObjectKind::Tree => {
            let tree = store.read_tree(&id)?;
            let encoded = tree.encode();
            if ObjectId::of(&encoded) != id {
                return Err(invalid());
            }
            validate_tree(&tree, reserved_names)?;
            let mut children = Vec::with_capacity(32 * tree.entries().len());
            for entry in tree.entries() {
                if entry.kind == EntryKind::Symlink {
                    let target = store.read_blob(&entry.id)?;
                    let target = std::str::from_utf8(&target).map_err(|_| invalid())?;
                    if !crate::objects::is_safe_symlink_target(target, depth + 1, reserved_names) {
                        return Err(invalid());
                    }
                }
                let manifest = export(
                    store,
                    chunks,
                    (entry_kind(entry.kind), entry.id),
                    seen,
                    depth + 1,
                    reserved_names,
                )?;
                children.extend_from_slice(manifest.as_bytes());
            }
            let len = (encoded.len() as u64).to_be_bytes();
            chunks.put(
                TREE_MAGIC
                    .as_slice()
                    .chain(len.as_slice())
                    .chain(encoded.as_slice())
                    .chain(children.as_slice()),
            )?
        }
    };
    seen.insert(object, manifest);
    Ok(manifest)
}

fn entry_kind(kind: EntryKind) -> ObjectKind {
    if kind == EntryKind::Tree {
        ObjectKind::Tree
    } else {
        ObjectKind::Blob
    }
}

/// Checks portable entry names for trees that cross participant boundaries.
pub fn validate_tree(tree: &Tree, reserved_names: &[&str]) -> Result<()> {
    let mut names = HashSet::new();
    for entry in tree.entries() {
        let name = entry.name.to_lowercase();
        if reserved_names
            .iter()
            .any(|reserved| name.eq_ignore_ascii_case(reserved))
            || !names.insert(name)
            || entry.name.contains(['\\', ':'])
        {
            return Err(invalid());
        }
    }
    Ok(())
}

/// Reads and checks a shared public directory and its child manifest IDs.
fn read_tree(
    mut reader: impl Read,
    size: u64,
    reserved_names: &[&str],
) -> Result<(Tree, Vec<ObjectId>)> {
    let mut magic = [0; 8];
    let mut len = [0; 8];
    reader
        .read_exact(&mut magic)
        .map_err(|e| stream_error(&e))?;
    reader.read_exact(&mut len).map_err(|e| stream_error(&e))?;
    let len = u64::from_be_bytes(len);
    // Cap decoded directory metadata, independently of the size of the regular files it lists.
    if &magic != TREE_MAGIC || len > 64 * 1024 * 1024 || len > size.saturating_sub(16) {
        return Err(invalid());
    }
    let mut encoded = Vec::new();
    reader
        .by_ref()
        .take(len)
        .read_to_end(&mut encoded)
        .map_err(|e| stream_error(&e))?;
    let tree = Tree::decode(&encoded).map_err(|_| invalid())?;
    validate_tree(&tree, reserved_names)?;
    if tree.encode() != encoded || size != 16 + len + (tree.entries().len() as u64) * 32 {
        return Err(invalid());
    }
    let mut children = Vec::with_capacity(tree.entries().len());
    for _ in tree.entries() {
        let mut id = [0; 32];
        reader.read_exact(&mut id).map_err(|e| stream_error(&e))?;
        children.push(ObjectId::from_bytes(id));
    }
    if reader.read(&mut [0]).map_err(|e| stream_error(&e))? != 0 {
        return Err(invalid());
    }
    Ok((tree, children))
}

fn stream_error(error: &std::io::Error) -> Error {
    Error::Invalid(format!("shared snapshot stream: {error}"))
}

fn import(
    store: Option<&Store>,
    chunks: &ChunkStore,
    object: (ObjectKind, ObjectId),
    expected: Option<ObjectId>,
    seen: &mut HashMap<(ObjectKind, ObjectId), ObjectId>,
    depth: usize,
    reserved_names: &[&str],
) -> Result<ObjectId> {
    if depth > MAX_DEPTH {
        return Err(invalid());
    }
    let (kind, id) = object;
    let snapshot = if let Some(snapshot) = seen.get(&object) {
        *snapshot
    } else {
        let mut reader = chunks.open(&id)?;
        let snapshot = match kind {
            ObjectKind::Blob => {
                let snapshot = reader.digest();
                if expected.is_some_and(|expected| expected != snapshot) {
                    return Err(invalid());
                }
                if let Some(store) = store {
                    if store.put_reader(reader)? != snapshot {
                        return Err(invalid());
                    }
                } else {
                    copy(&mut reader, &mut sink()).map_err(|e| stream_error(&e))?;
                }
                snapshot
            }
            ObjectKind::Tree => {
                let size = reader.size();
                let (tree, children) = read_tree(reader, size, reserved_names)?;
                let snapshot = tree.id();
                if expected.is_some_and(|expected| expected != snapshot) {
                    return Err(invalid());
                }
                for (entry, manifest) in tree.entries().iter().zip(children) {
                    if entry.kind == EntryKind::Symlink {
                        let link_reader = chunks.open(&manifest)?;
                        if link_reader.size() > 4096 {
                            return Err(invalid());
                        }
                        let mut target_bytes = Vec::new();
                        link_reader
                            .take(4097)
                            .read_to_end(&mut target_bytes)
                            .map_err(|e| stream_error(&e))?;
                        if target_bytes.len() > 4096 {
                            return Err(invalid());
                        }
                        let target = std::str::from_utf8(&target_bytes).map_err(|_| invalid())?;
                        if !crate::objects::is_safe_symlink_target(
                            target,
                            depth + 1,
                            reserved_names,
                        ) {
                            return Err(invalid());
                        }
                    }
                    import(
                        store,
                        chunks,
                        (entry_kind(entry.kind), manifest),
                        Some(entry.id),
                        seen,
                        depth + 1,
                        reserved_names,
                    )?;
                }
                if depth == 0 {
                    validate_shared_tree_symlinks(chunks, id, reserved_names)?;
                }
                if let Some(store) = store {
                    store.put_tree(&tree)?;
                }
                snapshot
            }
        };
        seen.insert(object, snapshot);
        snapshot
    };
    if expected.is_some_and(|expected| expected != snapshot) {
        return Err(invalid());
    }
    Ok(snapshot)
}

fn validate_store_tree_symlinks(
    store: &Store,
    root: ObjectId,
    reserved_names: &[&str],
) -> Result<()> {
    let mut symlinks = Vec::new();
    collect_store_symlinks(store, root, &mut Vec::new(), &mut symlinks, 0)?;
    for (parent_path, target) in &symlinks {
        crate::objects::validate_resolved_symlink(
            parent_path,
            target,
            reserved_names,
            &|path| lookup_store_symlink(store, root, path),
            0,
        )
        .map_err(|_| invalid())?;
    }
    Ok(())
}

fn collect_store_symlinks(
    store: &Store,
    tree_id: ObjectId,
    prefix: &mut Vec<String>,
    out: &mut Vec<(Vec<String>, String)>,
    depth: usize,
) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err(invalid());
    }
    for entry in store.read_tree(&tree_id)?.entries() {
        match entry.kind {
            EntryKind::Tree => {
                prefix.push(entry.name.clone());
                collect_store_symlinks(store, entry.id, prefix, out, depth + 1)?;
                prefix.pop();
            }
            EntryKind::Symlink => {
                let bytes = store.read_blob(&entry.id)?;
                if bytes.len() > 4096 {
                    return Err(invalid());
                }
                let target = String::from_utf8(bytes).map_err(|_| invalid())?;
                out.push((prefix.clone(), target));
            }
            EntryKind::File | EntryKind::Executable => {}
        }
    }
    Ok(())
}

fn lookup_store_symlink(
    store: &Store,
    root: ObjectId,
    components: &[String],
) -> std::result::Result<Option<String>, objects::Error> {
    let mut current = root;
    let Some((last, dirs)) = components.split_last() else {
        return Ok(None);
    };
    for dir in dirs {
        let tree = store.read_tree(&current)?;
        let Some(entry) = tree.get(dir) else {
            return Ok(None);
        };
        if entry.kind != EntryKind::Tree {
            return Ok(None);
        }
        current = entry.id;
    }
    let tree = store.read_tree(&current)?;
    let Some(entry) = tree.get(last) else {
        return Ok(None);
    };
    if entry.kind != EntryKind::Symlink {
        return Ok(None);
    }
    let bytes = store.read_blob(&entry.id)?;
    if bytes.len() > 4096 {
        return Err(objects::Error::Corrupt("symlink target exceeds size limit"));
    }
    let target = String::from_utf8(bytes)
        .map_err(|_| objects::Error::Corrupt("symlink target is not UTF-8"))?;
    Ok(Some(target))
}

fn validate_shared_tree_symlinks(
    chunks: &ChunkStore,
    root_manifest: ObjectId,
    reserved_names: &[&str],
) -> Result<()> {
    let mut symlinks = Vec::new();
    collect_shared_symlinks(
        chunks,
        root_manifest,
        &mut Vec::new(),
        &mut symlinks,
        0,
        reserved_names,
    )?;
    for (parent_path, target) in &symlinks {
        crate::objects::validate_resolved_symlink(
            parent_path,
            target,
            reserved_names,
            &|path| lookup_shared_symlink(chunks, root_manifest, path, reserved_names),
            0,
        )
        .map_err(|_| invalid())?;
    }
    Ok(())
}

fn collect_shared_symlinks(
    chunks: &ChunkStore,
    manifest_id: ObjectId,
    prefix: &mut Vec<String>,
    out: &mut Vec<(Vec<String>, String)>,
    depth: usize,
    reserved_names: &[&str],
) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err(invalid());
    }
    let reader = chunks.open(&manifest_id)?;
    let size = reader.size();
    let (tree, children) = read_tree(reader, size, reserved_names)?;
    for (entry, child_manifest) in tree.entries().iter().zip(children) {
        match entry.kind {
            EntryKind::Tree => {
                prefix.push(entry.name.clone());
                collect_shared_symlinks(
                    chunks,
                    child_manifest,
                    prefix,
                    out,
                    depth + 1,
                    reserved_names,
                )?;
                prefix.pop();
            }
            EntryKind::Symlink => {
                let link_reader = chunks.open(&child_manifest)?;
                if link_reader.size() > 4096 {
                    return Err(invalid());
                }
                let mut bytes = Vec::new();
                link_reader
                    .take(4097)
                    .read_to_end(&mut bytes)
                    .map_err(|e| stream_error(&e))?;
                if bytes.len() > 4096 {
                    return Err(invalid());
                }
                let target = String::from_utf8(bytes).map_err(|_| invalid())?;
                out.push((prefix.clone(), target));
            }
            EntryKind::File | EntryKind::Executable => {}
        }
    }
    Ok(())
}

fn lookup_shared_symlink(
    chunks: &ChunkStore,
    root_manifest: ObjectId,
    components: &[String],
    reserved_names: &[&str],
) -> std::result::Result<Option<String>, objects::Error> {
    let mut current = root_manifest;
    let Some((last, dirs)) = components.split_last() else {
        return Ok(None);
    };
    for dir in dirs {
        let reader = chunks.open(&current)?;
        let size = reader.size();
        let (tree, children) = read_tree(reader, size, reserved_names)
            .map_err(|_| objects::Error::Corrupt("invalid shared tree"))?;
        let Some((entry, child)) = tree
            .entries()
            .iter()
            .zip(children)
            .find(|(e, _)| e.name == *dir)
        else {
            return Ok(None);
        };
        if entry.kind != EntryKind::Tree {
            return Ok(None);
        }
        current = child;
    }
    let reader = chunks.open(&current)?;
    let size = reader.size();
    let (tree, children) = read_tree(reader, size, reserved_names)
        .map_err(|_| objects::Error::Corrupt("invalid shared tree"))?;
    let Some((entry, child)) = tree
        .entries()
        .iter()
        .zip(children)
        .find(|(e, _)| e.name == *last)
    else {
        return Ok(None);
    };
    if entry.kind != EntryKind::Symlink {
        return Ok(None);
    }
    let link_reader = chunks.open(&child)?;
    if link_reader.size() > 4096 {
        return Err(objects::Error::Corrupt("symlink target exceeds size limit"));
    }
    let mut bytes = Vec::new();
    link_reader
        .take(4097)
        .read_to_end(&mut bytes)
        .map_err(|_| objects::Error::Corrupt("invalid symlink stream"))?;
    if bytes.len() > 4096 {
        return Err(objects::Error::Corrupt("symlink target exceeds size limit"));
    }
    let target = String::from_utf8(bytes)
        .map_err(|_| objects::Error::Corrupt("symlink target is not UTF-8"))?;
    Ok(Some(target))
}

#[cfg(test)]
#[path = "tests/shared.rs"]
mod tests;
