use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Write, copy, sink};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::objects::{
    self, ChunkReader, ChunkStore, EntryKind, ObjectId, ObjectKind, Store, Tree, VerifyReport,
};
use crate::{Error, Result};

/// Namespace for shared objects with a common format and confidentiality policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Domain {
    /// Plaintext files and Merkle directories.
    Plain,
    /// Sealed replay content.
    Replay,
    /// Sealed pin content.
    Pins,
}

/// Address of a manifest or chunk in a shared object store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Part {
    /// Storage namespace.
    pub domain: Domain,
    /// True for a manifest, false for a data chunk.
    pub manifest: bool,
    /// Digest of this part.
    pub id: ObjectId,
}

impl Part {
    fn manifest(domain: Domain, id: ObjectId) -> Self {
        Self {
            domain,
            manifest: true,
            id,
        }
    }
}

/// Chunked objects shared through Git or a peer.
#[derive(Debug, Clone)]
pub struct SharedObjects {
    root: PathBuf,
    fallbacks: Vec<PathBuf>,
    reserved_names: &'static [&'static str],
}

impl SharedObjects {
    /// Opens a shared object directory without creating it.
    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            fallbacks: Vec::new(),
            reserved_names: &[],
        }
    }

    pub(crate) fn overlay(&self, root: PathBuf) -> Self {
        let fallbacks = std::iter::once(self.root.clone())
            .chain(self.fallbacks.iter().cloned())
            .collect();
        Self {
            root,
            fallbacks,
            reserved_names: self.reserved_names,
        }
    }

    pub(crate) fn store_path(&self) -> &std::path::Path {
        &self.root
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
            let key = Part::manifest(root.domain, root.id);
            let first = parts.insert(key);
            let tree = root.kind == ObjectKind::Tree && trees.insert(key);
            if !first && !tree {
                continue;
            }
            let chunks = self.chunks(root.domain);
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
                        ObjectRoot::plain(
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

    fn chunks(&self, domain: Domain) -> ChunkStore {
        let dir = match domain {
            Domain::Plain => "plain/v1",
            Domain::Replay => "replay/v1",
            Domain::Pins => "pins/v1",
        };
        ChunkStore::new(self.root.join(dir), self.root.join("tmp"))
            .with_fallbacks(self.fallbacks.iter().map(|root| root.join(dir)).collect())
    }

    /// Reports whether the address of a shared object is available locally.
    pub fn contains(&self, domain: Domain, id: &ObjectId) -> bool {
        self.chunks(domain).contains(id)
    }

    /// Opens a shared byte stream, with its length and content digest.
    pub fn open(
        &self,
        domain: Domain,
        id: &ObjectId,
    ) -> std::result::Result<ChunkReader, objects::Error> {
        self.chunks(domain).open(id)
    }

    /// Stores a byte stream and returns its shared address.
    pub fn put(
        &self,
        domain: Domain,
        input: impl Read,
    ) -> std::result::Result<ObjectId, objects::Error> {
        self.chunks(domain).put(input)
    }

    /// Publishes the address only after the producer has written the complete stream.
    pub fn write_stream<E: From<objects::Error>>(
        &self,
        domain: Domain,
        produce: impl FnOnce(&mut dyn Write) -> std::result::Result<(), E>,
    ) -> std::result::Result<ObjectId, E> {
        let chunks = self.chunks(domain);
        let mut writer = chunks.writer();
        produce(&mut writer)?;
        Ok(writer.finish()?)
    }

    /// Verifies the complete streams in one namespace.
    pub fn verify_domain(
        &self,
        domain: Domain,
    ) -> std::result::Result<VerifyReport, objects::Error> {
        self.chunks(domain).verify()
    }

    /// Reads and verifies a protocol part, returning absence for missing content.
    pub fn read(&self, key: Part) -> Result<Option<Vec<u8>>> {
        match self.chunks(key.domain).read_part(key.manifest, &key.id) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(objects::Error::NotFound(_)) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    pub(crate) fn write(&self, key: Part, bytes: &[u8]) -> Result<()> {
        self.chunks(key.domain)
            .import_part(key.manifest, &key.id, bytes)?;
        Ok(())
    }

    /// Checks all available shared manifests and chunk parts.
    pub fn verify(&self) -> Result<VerifyReport> {
        let mut all = VerifyReport::default();
        for domain in [Domain::Plain, Domain::Replay, Domain::Pins] {
            let report = self.chunks(domain).verify_available()?;
            all.checked += report.checked;
            all.corrupt.extend(report.corrupt);
        }
        Ok(all)
    }
}

/// Reference to a shared snapshot or a sealed stream.
#[derive(Debug, Clone, Copy)]
pub struct ObjectRoot {
    domain: Domain,
    id: ObjectId,
    kind: ObjectKind,
}

impl ObjectRoot {
    /// Manifest namespace and address.
    pub fn manifest(self) -> (Domain, ObjectId) {
        (self.domain, self.id)
    }

    /// Names the shared manifest of a plaintext file or directory.
    pub fn plain(id: ObjectId, kind: ObjectKind) -> Self {
        Self {
            domain: Domain::Plain,
            id,
            kind,
        }
    }

    /// Names a sealed replay stream by its manifest.
    pub fn replay(id: ObjectId) -> Self {
        Self {
            domain: Domain::Replay,
            id,
            kind: ObjectKind::Blob,
        }
    }

    /// Names a sealed pin stream by its manifest.
    pub fn pins(id: ObjectId) -> Self {
        Self {
            domain: Domain::Pins,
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
                    Part::manifest(root.domain, root.id),
                    root.kind == ObjectKind::Tree,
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
            let chunks = self.chunks(key.domain);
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

    /// Publishes a plaintext object closure, returning the root manifest ID.
    pub fn publish_snapshot(
        &self,
        store: &Store,
        kind: ObjectKind,
        id: ObjectId,
    ) -> Result<ObjectId> {
        export(
            store,
            &self.chunks(Domain::Plain),
            (kind, id),
            &mut HashMap::new(),
            0,
            self.reserved_names,
        )
    }

    /// Reads the logical identity advertised by a shared plaintext manifest.
    pub fn snapshot_id(&self, manifest: ObjectId, kind: ObjectKind) -> Result<ObjectId> {
        let chunks = self.chunks(Domain::Plain);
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
        let mut files = BTreeMap::new();
        let mut pending = vec![(String::new(), root, 0)];
        while let Some((parent, address, depth)) = pending.pop() {
            let (tree, children) = self.directory(address, depth)?;
            for (entry, address) in tree.entries().iter().zip(children) {
                let path = format!("{parent}{}", entry.name);
                if entry.kind == EntryKind::Tree {
                    pending.push((format!("{path}/"), address, depth + 1));
                } else {
                    files.insert(path, entry.id);
                }
            }
        }
        Ok(files)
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
        let reader = self.open(Domain::Plain, &address)?;
        let size = reader.size();
        read_tree(reader, size, self.reserved_names)
    }

    /// Restores a verified shared plaintext object closure into the local store.
    pub fn restore_snapshot(
        &self,
        store: &Store,
        manifest: ObjectId,
        kind: ObjectKind,
    ) -> Result<ObjectId> {
        import(
            Some(store),
            &self.chunks(Domain::Plain),
            (kind, manifest),
            None,
            &mut HashMap::new(),
            0,
            self.reserved_names,
        )
    }

    /// Checks available plaintext chunks and verifies the supplied complete snapshot roots.
    pub fn verify_snapshots(
        &self,
        roots: impl IntoIterator<Item = (ObjectKind, ObjectId)>,
    ) -> Result<VerifyReport> {
        let chunks = self.chunks(Domain::Plain);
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
    Error::Invalid("invalid shared plaintext snapshot".into())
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

/// Reads and checks a shared plaintext directory and its child manifest IDs.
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
    let tree = Tree::decode(&encoded)?;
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

#[cfg(test)]
#[path = "tests/shared.rs"]
mod tests;
