use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};

use tempfile::NamedTempFile;

use super::tree::{EntryKind, Tree, TreeEntry};
use super::{EncryptionKey, Error, Hasher, ObjectId};

/// Kind of a stored object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectKind {
    /// Raw file content.
    Blob,
    /// A directory listing ([`Tree`]).
    Tree,
}

/// A logical object address. Blobs and trees can have identical canonical bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ObjectRef {
    /// How to interpret the bytes.
    pub kind: ObjectKind,
    /// SHA-256 of the object's canonical bytes.
    pub digest: ObjectId,
}

impl ObjectRef {
    fn entry(kind: EntryKind, digest: ObjectId) -> Self {
        let kind = if kind == EntryKind::Tree {
            ObjectKind::Tree
        } else {
            ObjectKind::Blob
        };
        Self { kind, digest }
    }
}

impl ObjectKind {
    fn dir(self) -> &'static str {
        match self {
            Self::Blob => "blob",
            Self::Tree => "tree",
        }
    }
}

/// Decides which paths are included when snapshotting a directory.
///
/// The argument is the path relative to the snapshot root. Return `false` to skip the entry
/// (and, for directories, everything below it).
pub type Filter<'a> = &'a dyn Fn(&Path) -> bool;

/// Includes every entry.
pub fn include_all(_: &Path) -> bool {
    true
}

/// Result of [`Store::verify`].
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct VerifyReport {
    /// Number of objects checked.
    pub checked: usize,
    /// Objects whose content no longer matches their id, or that cannot be read.
    pub corrupt: Vec<ObjectId>,
}

/// Result of [`Store::prune`].
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PruneReport {
    /// Number of objects kept because they are reachable from a root.
    pub kept: usize,
    /// Objects removed.
    pub removed: Vec<ObjectId>,
    /// Total bytes freed.
    pub bytes_freed: u64,
}

#[cfg(unix)]
type FileStamps = std::collections::HashMap<(ObjectId, u64, u64), (u64, i64, i64, i64, i64)>;

/// A content-addressed object store rooted at a directory.
///
/// Layout: `<root>/blob/<2 hex>/<62 hex>` and `<root>/tree/<2 hex>/<62 hex>`, plus a `tmp`
/// directory for atomic writes. Objects are immutable once written; writing an object that
/// already exists is a cheap no-op.
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
    encrypted: Option<Encrypted>,
    storage: Option<Storage>,
    reserved_names: &'static [&'static str],
    #[cfg(unix)]
    verified: std::sync::Arc<std::sync::Mutex<FileStamps>>,
}

/// Physical storage of a snapshot and its objects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Storage {
    /// Objects stored as plaintext.
    Plain,
    /// Objects sealed with the local encryption key.
    Encrypted,
}

#[derive(Debug, Clone)]
struct Encrypted {
    key: EncryptionKey,
    index: PathBuf,
    write: bool,
}

impl Store {
    /// Opens (and creates, if needed) a store at `root`.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, Error> {
        let root = root.into();
        for dir in ["blob", "tree", "tmp"] {
            fs::create_dir_all(root.join(dir)).map_err(|e| Error::io(&root, e))?;
        }
        Ok(Self::at(root))
    }

    /// References a store without creating its directories until the first write.
    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            encrypted: None,
            storage: None,
            reserved_names: &[".git"],
            #[cfg(unix)]
            verified: std::sync::Arc::default(),
        }
    }

    /// Rejects symlink targets referencing client-reserved path components during materialization.
    #[must_use]
    pub fn with_reserved_names(mut self, names: &'static [&'static str]) -> Self {
        self.reserved_names = names;
        self
    }

    /// Enables authenticated reads of encrypted objects and optionally encrypts new writes.
    /// Keep the logical-id index private. Stored ciphertexts are named by their own SHA-256.
    pub fn with_encryption(
        mut self,
        key: EncryptionKey,
        index: PathBuf,
        write: bool,
    ) -> Result<Self, Error> {
        self.encrypted = Some(Encrypted { key, index, write });
        Ok(self)
    }

    /// The store root directory.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Returns a view that reads and writes only in the specified storage class.
    #[must_use]
    pub fn scoped(&self, storage: Storage) -> Self {
        Self {
            storage: Some(storage),
            ..self.clone()
        }
    }

    fn read_encrypted(&self) -> Option<&Encrypted> {
        self.encrypted
            .as_ref()
            .filter(|_| self.storage != Some(Storage::Plain))
    }

    fn write_encrypted(&self) -> Result<Option<&Encrypted>, Error> {
        match self.storage {
            Some(Storage::Plain) => Ok(None),
            Some(Storage::Encrypted) => self
                .encrypted
                .as_ref()
                .map(Some)
                .ok_or(Error::EncryptionUnavailable),
            None => Ok(self.encrypted.as_ref().filter(|e| e.write)),
        }
    }

    fn object_path(&self, kind: ObjectKind, id: &ObjectId) -> PathBuf {
        split_path(&self.root.join(kind.dir()), id)
    }

    fn index_path(encrypted: &Encrypted, kind: ObjectKind, id: &ObjectId) -> PathBuf {
        split_path(&encrypted.index.join(kind.dir()), id)
    }

    fn sealed_path(&self, kind: ObjectKind, id: &ObjectId) -> PathBuf {
        split_path(&self.root.join("sealed").join(kind.dir()), id)
    }

    fn sealed_id(
        encrypted: &Encrypted,
        kind: ObjectKind,
        id: &ObjectId,
    ) -> Result<Option<ObjectId>, Error> {
        let path = Self::index_path(encrypted, kind, id);
        match fs::read_to_string(&path) {
            Ok(text) => text
                .parse()
                .map(Some)
                .map_err(|_| Error::Corrupt("invalid encrypted object index")),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Error::io(path, e)),
        }
    }

    /// Returns the kind of a stored object, or `None` if it is not in the store.
    pub fn kind(&self, id: &ObjectId) -> Option<ObjectKind> {
        let mut kinds = [ObjectKind::Blob, ObjectKind::Tree]
            .into_iter()
            .filter(|kind| {
                self.contains_ref(ObjectRef {
                    kind: *kind,
                    digest: *id,
                })
            });
        let kind = kinds.next()?;
        kinds.next().is_none().then_some(kind)
    }

    /// Whether a particular typed object exists in the selected storage class.
    pub fn contains_ref(&self, object: ObjectRef) -> bool {
        (self.storage != Some(Storage::Encrypted)
            && self.object_path(object.kind, &object.digest).is_file())
            || self
                .read_encrypted()
                .is_some_and(|e| Self::index_path(e, object.kind, &object.digest).is_file())
    }

    /// Whether the object exists in the store.
    pub fn contains(&self, id: &ObjectId) -> bool {
        [ObjectKind::Blob, ObjectKind::Tree]
            .into_iter()
            .any(|kind| self.contains_ref(ObjectRef { kind, digest: *id }))
    }

    /// Stores bytes as a blob.
    pub fn put_bytes(&self, bytes: &[u8]) -> Result<ObjectId, Error> {
        self.put_reader(bytes)
    }

    /// Streams a reader into the store as a blob.
    pub fn put_reader(&self, mut reader: impl Read) -> Result<ObjectId, Error> {
        if let Some(encrypted) = self.write_encrypted()? {
            return self.put_encrypted(encrypted, ObjectKind::Blob, reader);
        }
        let tmp_dir = self.root.join("tmp");
        fs::create_dir_all(&tmp_dir).map_err(|e| Error::io(&tmp_dir, e))?;
        let mut tmp = NamedTempFile::new_in(&tmp_dir).map_err(|e| Error::io(&tmp_dir, e))?;
        let mut hasher = Hasher::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(Error::io(tmp.path(), e)),
            };
            hasher.update(&buf[..n]);
            tmp.write_all(&buf[..n])
                .map_err(|e| Error::io(tmp.path(), e))?;
        }
        let id = hasher.finish();
        persist_addressed(tmp, &self.object_path(ObjectKind::Blob, &id), id)?;
        Ok(id)
    }

    /// Stores a canonical directory listing.
    pub fn put_tree(&self, tree: &Tree) -> Result<ObjectId, Error> {
        let encoded = tree.encode();
        if let Some(encrypted) = self.write_encrypted()? {
            return self.put_encrypted(encrypted, ObjectKind::Tree, encoded.as_slice());
        }
        let id = ObjectId::of(&encoded);
        let path = self.object_path(ObjectKind::Tree, &id);
        if path.is_file() {
            checked_file(&path, id)?;
            return Ok(id);
        }
        let tmp_dir = self.root.join("tmp");
        fs::create_dir_all(&tmp_dir).map_err(|e| Error::io(&tmp_dir, e))?;
        let mut tmp = NamedTempFile::new_in(&tmp_dir).map_err(|e| Error::io(&tmp_dir, e))?;
        tmp.write_all(&encoded)
            .map_err(|e| Error::io(tmp.path(), e))?;
        persist_addressed(tmp, &path, id)?;
        Ok(id)
    }

    fn put_encrypted(
        &self,
        encrypted: &Encrypted,
        kind: ObjectKind,
        reader: impl Read,
    ) -> Result<ObjectId, Error> {
        let tmp_dir = self.root.join("tmp");
        fs::create_dir_all(&tmp_dir).map_err(|e| Error::io(&tmp_dir, e))?;
        let mut tmp = NamedTempFile::new_in(&tmp_dir).map_err(|e| Error::io(&tmp_dir, e))?;
        let (id, sealed) = encrypted
            .key
            .encrypt_object(reader, &mut tmp, kind.dir().as_bytes())
            .map_err(|e| Error::io(tmp.path(), e))?;
        let index = Self::index_path(encrypted, kind, &id);
        if let Some(existing) = Self::sealed_id(encrypted, kind, &id)? {
            self.decrypt(encrypted, kind, &id, &existing, io::sink())?;
            return Ok(id);
        }
        crate::fs::sync_file(tmp.as_file()).map_err(|e| Error::io(tmp.path(), e))?;
        persist_addressed(tmp, &self.sealed_path(kind, &sealed), sealed)?;
        let index_dir = encrypted.index.join(kind.dir());
        fs::create_dir_all(&index_dir).map_err(|e| Error::io(&index_dir, e))?;
        let mut reference =
            NamedTempFile::new_in(&index_dir).map_err(|e| Error::io(&index_dir, e))?;
        reference
            .write_all(sealed.to_string().as_bytes())
            .map_err(|e| Error::io(reference.path(), e))?;
        crate::fs::sync_file(reference.as_file()).map_err(|e| Error::io(reference.path(), e))?;
        if !persist_once(reference, &index)? {
            let existing = Self::sealed_id(encrypted, kind, &id)?
                .ok_or(Error::Corrupt("missing encrypted object index"))?;
            if existing != sealed {
                let path = self.sealed_path(kind, &sealed);
                fs::remove_file(&path).map_err(|e| Error::io(&path, e))?;
                self.decrypt(encrypted, kind, &id, &existing, io::sink())?;
            }
        }
        Ok(id)
    }

    /// Stores a file or a directory (recursively) and returns the id of the blob or tree.
    pub fn put_path(&self, path: &Path) -> Result<ObjectId, Error> {
        self.put_path_filtered(path, &include_all)
    }

    /// Like [`Store::put_path`], skipping entries for which `filter` returns `false`.
    pub fn put_path_filtered(&self, path: &Path, filter: Filter<'_>) -> Result<ObjectId, Error> {
        Ok(self.capture(path, filter)?.digest)
    }

    /// Captures a path and its kind in the same traversal.
    pub fn capture(&self, path: &Path, filter: Filter<'_>) -> Result<ObjectRef, Error> {
        let (kind, digest) = snapshot(path, Path::new(""), filter, &mut StoreSink(self))?;
        Ok(ObjectRef::entry(kind, digest))
    }

    /// Imports the typed closure from another store, verifying content as it is read.
    pub fn import(&self, source: &Self, object: ObjectRef) -> Result<(), Error> {
        match object.kind {
            ObjectKind::Blob => {
                self.put_reader(source.open_blob(&object.digest)?)?;
            }
            ObjectKind::Tree => {
                let tree = source.read_tree(&object.digest)?;
                for entry in tree.entries() {
                    self.import(source, ObjectRef::entry(entry.kind, entry.id))?;
                }
                self.put_tree(&tree)?;
            }
        }
        Ok(())
    }

    /// Opens a blob for reading.
    pub fn open_blob(&self, id: &ObjectId) -> Result<File, Error> {
        self.open_object(ObjectKind::Blob, id)
    }

    /// Reads a whole blob into memory.
    pub fn read_blob(&self, id: &ObjectId) -> Result<Vec<u8>, Error> {
        self.read_object(ObjectKind::Blob, id)
    }

    /// Reads and decodes a tree.
    pub fn read_tree(&self, id: &ObjectId) -> Result<Tree, Error> {
        let bytes = self.read_object(ObjectKind::Tree, id)?;
        let tree = Tree::decode(&bytes)?;
        if tree.encode() != bytes {
            return Err(Error::Corrupt("noncanonical tree"));
        }
        Ok(tree)
    }

    fn open_object(&self, kind: ObjectKind, id: &ObjectId) -> Result<File, Error> {
        if let Some(encrypted) = self.read_encrypted()
            && let Some(sealed) = Self::sealed_id(encrypted, kind, id)?
        {
            let dir = self.root.join("tmp");
            fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
            let mut file = tempfile::tempfile_in(&dir).map_err(|e| Error::io(&dir, e))?;
            self.decrypt(encrypted, kind, id, &sealed, &mut file)?;
            file.rewind().map_err(|e| Error::io(&dir, e))?;
            return Ok(file);
        }
        let path = self.plain_path(kind, id)?;
        let mut file = open_plain(&path, *id)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt as _;
            let stamp = |file: &File| -> Result<_, Error> {
                let m = file.metadata().map_err(|e| Error::io(&path, e))?;
                Ok((
                    (*id, m.dev(), m.ino()),
                    (
                        m.len(),
                        m.mtime(),
                        m.mtime_nsec(),
                        m.ctime(),
                        m.ctime_nsec(),
                    ),
                ))
            };
            let (key, before) = stamp(&file)?;
            if self
                .verified
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get(&key)
                == Some(&before)
            {
                return Ok(file);
            }
            verify_file(&mut file, &path, *id)?;
            if stamp(&file)? != (key, before) {
                return Err(Error::DigestMismatch(*id));
            }
            let mut verified = self
                .verified
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if verified.len() >= 4096 {
                verified.clear();
            }
            verified.insert(key, before);
        }
        #[cfg(not(unix))]
        verify_file(&mut file, &path, *id)?;
        Ok(file)
    }

    fn plain_path(&self, kind: ObjectKind, id: &ObjectId) -> Result<PathBuf, Error> {
        if self.storage == Some(Storage::Encrypted) {
            return Err(Error::NotFound(*id));
        }
        Ok(self.object_path(kind, id))
    }

    fn read_object(&self, kind: ObjectKind, id: &ObjectId) -> Result<Vec<u8>, Error> {
        let mut bytes = Vec::new();
        if let Some(encrypted) = self.read_encrypted()
            && let Some(sealed) = Self::sealed_id(encrypted, kind, id)?
        {
            self.decrypt(encrypted, kind, id, &sealed, &mut bytes)?;
        } else {
            let path = self.plain_path(kind, id)?;
            open_plain(&path, *id)?
                .read_to_end(&mut bytes)
                .map_err(|error| Error::io(&path, error))?;
            if ObjectId::of(&bytes) != *id {
                return Err(Error::DigestMismatch(*id));
            }
        }
        Ok(bytes)
    }

    fn decrypt(
        &self,
        encrypted: &Encrypted,
        kind: ObjectKind,
        id: &ObjectId,
        sealed: &ObjectId,
        out: impl Write,
    ) -> Result<(), Error> {
        let path = self.sealed_path(kind, sealed);
        let file = File::open(&path).map_err(|e| Error::io(&path, e))?;
        let (actual, actual_sealed) = encrypted
            .key
            .decrypt_object(file, out, kind.dir().as_bytes())
            .map_err(|e| Error::io(&path, e))?;
        if actual != *id || actual_sealed != *sealed {
            return Err(Error::Corrupt("encrypted object digest mismatch"));
        }
        Ok(())
    }

    /// Resolves a `/`-separated path inside a tree to the id of the entry it names.
    ///
    /// An empty path returns `id` itself.
    pub fn resolve(&self, id: &ObjectId, path: &str) -> Result<(ObjectKind, ObjectId), Error> {
        let object = self.resolve_ref(self.reference(*id)?, path)?;
        Ok((object.kind, object.digest))
    }

    /// Resolves a digest supplied without a kind when exactly one kind is stored.
    pub fn reference(&self, digest: ObjectId) -> Result<ObjectRef, Error> {
        let kind = self.kind(&digest).ok_or_else(|| {
            if self.contains(&digest) {
                Error::Corrupt("ambiguous snapshot kind")
            } else {
                Error::NotFound(digest)
            }
        })?;
        Ok(ObjectRef { kind, digest })
    }

    /// Resolves a path from a typed root.
    pub fn resolve_ref(&self, root: ObjectRef, path: &str) -> Result<ObjectRef, Error> {
        let mut current = root.digest;
        let mut kind = root.kind;
        for component in path.split('/').filter(|c| !c.is_empty()) {
            if kind != ObjectKind::Tree {
                return Err(Error::PathNotFound(path.to_owned()));
            }
            let tree = self.read_tree(&current)?;
            let entry = tree
                .get(component)
                .ok_or_else(|| Error::PathNotFound(path.to_owned()))?;
            current = entry.id;
            kind = if entry.kind == EntryKind::Tree {
                ObjectKind::Tree
            } else {
                ObjectKind::Blob
            };
        }
        Ok(ObjectRef {
            kind,
            digest: current,
        })
    }

    /// Writes an object back to the filesystem at `dest` (which must not exist).
    pub fn materialize(&self, id: &ObjectId, dest: &Path) -> Result<(), Error> {
        self.materialize_ref(self.reference(*id)?, dest)
    }

    /// Materializes a typed reference even when another kind has the same digest.
    pub fn materialize_ref(&self, object: ObjectRef, dest: &Path) -> Result<(), Error> {
        let id = &object.digest;
        match object.kind {
            ObjectKind::Blob => self.materialize_entry(EntryKind::File, id, dest),
            ObjectKind::Tree => {
                self.validate_tree_symlinks(id)?;
                self.materialize_entry(EntryKind::Tree, id, dest)
            }
        }
    }

    fn validate_tree_symlinks(&self, root_tree: &ObjectId) -> Result<(), Error> {
        let mut symlinks = Vec::new();
        self.collect_tree_symlinks(root_tree, &mut Vec::new(), &mut symlinks, 0)?;
        for (parent_path, target) in &symlinks {
            validate_resolved_symlink(
                parent_path,
                target,
                self.reserved_names,
                &|path| self.lookup_symlink_in_tree(root_tree, path),
                0,
            )?;
        }
        Ok(())
    }

    fn collect_tree_symlinks(
        &self,
        tree_id: &ObjectId,
        prefix: &mut Vec<String>,
        out: &mut Vec<(Vec<String>, String)>,
        depth: usize,
    ) -> Result<(), Error> {
        if depth > 256 {
            return Err(Error::Corrupt("directory tree exceeds depth limit"));
        }
        for entry in self.read_tree(tree_id)?.entries() {
            match entry.kind {
                EntryKind::Tree => {
                    prefix.push(entry.name.clone());
                    self.collect_tree_symlinks(&entry.id, prefix, out, depth + 1)?;
                    prefix.pop();
                }
                EntryKind::Symlink => {
                    let bytes = self.read_blob(&entry.id)?;
                    if bytes.len() > 4096 {
                        return Err(Error::Corrupt("symlink target exceeds size limit"));
                    }
                    let target = String::from_utf8(bytes)
                        .map_err(|_| Error::Corrupt("symlink target is not UTF-8"))?;
                    out.push((prefix.clone(), target));
                }
                EntryKind::File | EntryKind::Executable => {}
            }
        }
        Ok(())
    }

    fn lookup_symlink_in_tree(
        &self,
        root_tree: &ObjectId,
        components: &[String],
    ) -> Result<Option<String>, Error> {
        let mut current = *root_tree;
        let Some((last, dirs)) = components.split_last() else {
            return Ok(None);
        };
        for dir in dirs {
            let tree = self.read_tree(&current)?;
            let Some(entry) = tree.get(dir) else {
                return Ok(None);
            };
            if entry.kind != EntryKind::Tree {
                return Ok(None);
            }
            current = entry.id;
        }
        let tree = self.read_tree(&current)?;
        let Some(entry) = tree.get(last) else {
            return Ok(None);
        };
        if entry.kind != EntryKind::Symlink {
            return Ok(None);
        }
        let bytes = self.read_blob(&entry.id)?;
        if bytes.len() > 4096 {
            return Err(Error::Corrupt("symlink target exceeds size limit"));
        }
        let target =
            String::from_utf8(bytes).map_err(|_| Error::Corrupt("symlink target is not UTF-8"))?;
        Ok(Some(target))
    }

    fn materialize_entry(&self, kind: EntryKind, id: &ObjectId, dest: &Path) -> Result<(), Error> {
        self.materialize_entry_at(kind, id, dest, 0)
    }

    fn materialize_entry_at(
        &self,
        kind: EntryKind,
        id: &ObjectId,
        dest: &Path,
        depth: usize,
    ) -> Result<(), Error> {
        match kind {
            EntryKind::Tree => {
                fs::create_dir(dest).map_err(|e| Error::io(dest, e))?;
                for entry in self.read_tree(id)?.entries() {
                    self.materialize_entry_at(
                        entry.kind,
                        &entry.id,
                        &dest.join(&entry.name),
                        depth + 1,
                    )?;
                }
            }
            EntryKind::File | EntryKind::Executable => {
                let mut src = self.open_blob(id)?;
                let mut out = File::create_new(dest).map_err(|e| Error::io(dest, e))?;
                io::copy(&mut src, &mut out).map_err(|e| Error::io(dest, e))?;
                if kind == EntryKind::Executable {
                    set_executable(dest)?;
                }
            }
            EntryKind::Symlink => {
                let target = self.read_blob(id)?;
                let target = String::from_utf8(target)
                    .map_err(|_| Error::Corrupt("symlink target is not UTF-8"))?;
                if !is_safe_symlink_target(&target, depth, self.reserved_names) {
                    return Err(Error::Corrupt(
                        "symlink target escapes tree root or references reserved directory",
                    ));
                }
                make_symlink(&target, dest)?;
            }
        }
        Ok(())
    }

    /// Iterates over all object ids of the given kind.
    pub fn list(&self, kind: ObjectKind) -> Result<Vec<ObjectId>, Error> {
        let mut out = if self.storage == Some(Storage::Encrypted) {
            Vec::new()
        } else {
            list_at(&self.root.join(kind.dir()))?
        };
        if let Some(encrypted) = self.read_encrypted() {
            out.extend(list_at(&encrypted.index.join(kind.dir()))?);
        }
        out.sort();
        out.dedup();
        Ok(out)
    }

    /// Re-hashes every object and reports those that do not match their id.
    pub fn verify(&self) -> Result<VerifyReport, Error> {
        let mut report = VerifyReport::default();
        for store in self.storage_views() {
            for kind in [ObjectKind::Blob, ObjectKind::Tree] {
                for id in store.list(kind)? {
                    report.checked += 1;
                    if store.verify_object(kind, &id).is_err() {
                        report.corrupt.push(id);
                    }
                }
            }
        }
        Ok(report)
    }

    fn verify_object(&self, kind: ObjectKind, id: &ObjectId) -> Result<(), Error> {
        if kind == ObjectKind::Tree {
            self.read_tree(id)?;
        } else if let Some(encrypted) = self.read_encrypted()
            && let Some(sealed) = Self::sealed_id(encrypted, kind, id)?
        {
            self.decrypt(encrypted, kind, id, &sealed, io::sink())?;
        } else {
            self.open_object(kind, id)?;
        }
        Ok(())
    }

    /// Returns every object reachable from `roots` (following trees). Missing roots are ignored.
    pub fn reachable(
        &self,
        roots: impl IntoIterator<Item = ObjectId>,
    ) -> Result<HashSet<ObjectId>, Error> {
        Ok(self
            .reachable_versions(roots)?
            .into_iter()
            .map(|object| object.digest)
            .collect())
    }

    fn reachable_versions(
        &self,
        roots: impl IntoIterator<Item = ObjectId>,
    ) -> Result<HashSet<ObjectRef>, Error> {
        self.reachable_roots(roots.into_iter().map(|digest| (digest, None)))
    }

    fn reachable_roots(
        &self,
        roots: impl IntoIterator<Item = (ObjectId, Option<ObjectKind>)>,
    ) -> Result<HashSet<ObjectRef>, Error> {
        let mut stack: Vec<_> = roots
            .into_iter()
            .flat_map(|(digest, selected)| {
                [ObjectKind::Blob, ObjectKind::Tree]
                    .into_iter()
                    .filter(move |kind| selected.is_none_or(|s| s == *kind))
                    .map(move |kind| ObjectRef { kind, digest })
            })
            .filter(|object| self.contains_ref(*object))
            .collect();
        let mut seen = HashSet::new();
        while let Some(object) = stack.pop() {
            if seen.insert(object) && object.kind == ObjectKind::Tree {
                for entry in self.read_tree(&object.digest)?.entries() {
                    stack.push(ObjectRef::entry(entry.kind, entry.id));
                }
            }
        }
        Ok(seen)
    }

    /// Removes every object not reachable from `roots`. Also clears stale temporary files.
    pub fn prune(&self, roots: impl IntoIterator<Item = ObjectId>) -> Result<PruneReport, Error> {
        self.prune_versions(roots.into_iter().map(|id| (id, None)))
    }

    /// Prunes physical copies independently. A root without recorded storage can retain
    /// a copy in either class, including the descendants of a directory in that class.
    pub fn prune_versions(
        &self,
        roots: impl IntoIterator<Item = (ObjectId, Option<Storage>)>,
    ) -> Result<PruneReport, Error> {
        self.prune_roots(roots.into_iter().map(|(id, class)| (id, None, class)))
    }

    /// Prunes by root kind and storage class. A missing kind denotes historical data.
    pub fn prune_roots(
        &self,
        roots: impl IntoIterator<Item = (ObjectId, Option<ObjectKind>, Option<Storage>)>,
    ) -> Result<PruneReport, Error> {
        let roots: Vec<_> = roots.into_iter().collect();
        let mut report = PruneReport::default();
        let mut plans = Vec::new();
        for store in self.storage_views() {
            let keep = store.reachable_roots(roots.iter().filter_map(|(id, kind, storage)| {
                (storage.is_none() || *storage == store.storage).then_some((*id, *kind))
            }))?;
            plans.push((store, keep));
        }
        for (store, keep) in plans {
            store.remove_unreachable(&keep, &mut report)?;
        }
        let tmp = self.root.join("tmp");
        if let Ok(entries) = fs::read_dir(&tmp) {
            for entry in entries.flatten() {
                let _ = fs::remove_file(entry.path());
            }
        }
        Ok(report)
    }

    fn storage_views(&self) -> impl Iterator<Item = Self> + '_ {
        [Storage::Plain, Storage::Encrypted]
            .into_iter()
            .filter(|class| self.storage.is_none_or(|selected| selected == *class))
            .map(|class| self.scoped(class))
    }

    fn remove_unreachable(
        &self,
        keep: &HashSet<ObjectRef>,
        report: &mut PruneReport,
    ) -> Result<(), Error> {
        for kind in [ObjectKind::Blob, ObjectKind::Tree] {
            for id in self.list(kind)? {
                if keep.contains(&ObjectRef { kind, digest: id }) {
                    report.kept += 1;
                    continue;
                }
                if self.storage == Some(Storage::Plain) {
                    report.bytes_freed += remove(&self.object_path(kind, &id))?;
                } else if let Some(encrypted) = self.read_encrypted()
                    && let Some(sealed) = Self::sealed_id(encrypted, kind, &id)?
                {
                    report.bytes_freed += remove(&self.sealed_path(kind, &sealed))?;
                    remove(&Self::index_path(encrypted, kind, &id))?;
                }
                report.removed.push(id);
            }
        }
        Ok(())
    }
}

pub(crate) fn split_path(dir: &Path, id: &ObjectId) -> PathBuf {
    let hex = id.to_hex();
    dir.join(&hex[..2]).join(&hex[2..])
}

pub(super) fn persist_once(tmp: NamedTempFile, dest: &Path) -> Result<bool, Error> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    match tmp.persist_noclobber(dest) {
        Ok(_) => Ok(true),
        Err(error)
            if error.error.kind() == io::ErrorKind::AlreadyExists
                && fs::symlink_metadata(dest).is_ok_and(|metadata| metadata.is_file()) =>
        {
            Ok(false)
        }
        Err(error) => Err(Error::io(dest, error.error)),
    }
}

fn persist_addressed(tmp: NamedTempFile, path: &Path, id: ObjectId) -> Result<(), Error> {
    if !persist_once(tmp, path)? {
        checked_file(path, id)?;
    }
    Ok(())
}

fn open_plain(path: &Path, id: ObjectId) -> Result<File, Error> {
    let io_error = |error: io::Error| match error.kind() {
        io::ErrorKind::NotFound => Error::NotFound(id),
        _ => Error::io(path, error),
    };
    let metadata = fs::symlink_metadata(path).map_err(io_error)?;
    if !metadata.is_file() {
        return Err(Error::Corrupt("object is not a regular file"));
    }
    File::open(path).map_err(io_error)
}

fn checked_file(path: &Path, id: ObjectId) -> Result<File, Error> {
    let mut file = open_plain(path, id)?;
    verify_file(&mut file, path, id)?;
    Ok(file)
}

fn verify_file(file: &mut File, path: &Path, id: ObjectId) -> Result<(), Error> {
    let io_error = |error| Error::io(path, error);
    let mut hasher = Hasher::new();
    io::copy(file, &mut hasher).map_err(io_error)?;
    if hasher.finish() != id {
        return Err(Error::DigestMismatch(id));
    }
    file.rewind().map_err(io_error)?;
    Ok(())
}

pub(crate) fn list_at(dir: &Path) -> Result<Vec<ObjectId>, Error> {
    let mut out = Vec::new();
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(Error::io(dir, e)),
    };
    for prefix in entries {
        let prefix = prefix.map_err(|e| Error::io(dir, e))?;
        let prefix_name = prefix.file_name().to_string_lossy().into_owned();
        if prefix_name.len() != 2 || !prefix.file_type().map_err(|e| Error::io(dir, e))?.is_dir() {
            continue;
        }
        let path = prefix.path();
        for obj in fs::read_dir(&path).map_err(|e| Error::io(&path, e))? {
            let obj = obj.map_err(|e| Error::io(&path, e))?;
            let name = obj.file_name().to_string_lossy().into_owned();
            if let Ok(id) = format!("sha256:{prefix_name}{name}").parse() {
                out.push(id);
            }
        }
    }
    Ok(out)
}

fn remove(path: &Path) -> Result<u64, Error> {
    let size = fs::metadata(path).map_or(0, |m| m.len());
    match fs::remove_file(path) {
        Ok(()) => Ok(size),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(0),
        Err(e) => Err(Error::io(path, e)),
    }
}

/// Computes the id a file or directory would get in a store, without storing anything.
pub fn hash_path(path: &Path) -> Result<ObjectId, Error> {
    hash_path_filtered(path, &include_all)
}

/// Like [`hash_path`], skipping entries for which `filter` returns `false`.
pub fn hash_path_filtered(path: &Path, filter: Filter<'_>) -> Result<ObjectId, Error> {
    Ok(hash_path_ref(path, filter)?.digest)
}

/// Computes the same typed address as [`Store::capture`] without storing the content.
pub fn hash_path_ref(path: &Path, filter: Filter<'_>) -> Result<ObjectRef, Error> {
    let (kind, digest) = snapshot(path, Path::new(""), filter, &mut HashSink)?;
    Ok(ObjectRef::entry(kind, digest))
}

trait Sink {
    fn blob(&mut self, path: &Path) -> Result<ObjectId, Error>;
    fn bytes(&mut self, bytes: &[u8]) -> Result<ObjectId, Error>;
    fn tree(&mut self, tree: &Tree) -> Result<ObjectId, Error>;
}

struct HashSink;

impl Sink for HashSink {
    fn blob(&mut self, path: &Path) -> Result<ObjectId, Error> {
        let mut file = File::open(path).map_err(|e| Error::io(path, e))?;
        let mut hasher = Hasher::new();
        io::copy(&mut file, &mut hasher).map_err(|e| Error::io(path, e))?;
        Ok(hasher.finish())
    }

    fn bytes(&mut self, bytes: &[u8]) -> Result<ObjectId, Error> {
        Ok(ObjectId::of(bytes))
    }

    fn tree(&mut self, tree: &Tree) -> Result<ObjectId, Error> {
        Ok(tree.id())
    }
}

struct StoreSink<'a>(&'a Store);

impl Sink for StoreSink<'_> {
    fn blob(&mut self, path: &Path) -> Result<ObjectId, Error> {
        let file = File::open(path).map_err(|e| Error::io(path, e))?;
        self.0.put_reader(file)
    }

    fn bytes(&mut self, bytes: &[u8]) -> Result<ObjectId, Error> {
        self.0.put_bytes(bytes)
    }

    fn tree(&mut self, tree: &Tree) -> Result<ObjectId, Error> {
        self.0.put_tree(tree)
    }
}

fn snapshot(
    path: &Path,
    rel: &Path,
    filter: Filter<'_>,
    sink: &mut dyn Sink,
) -> Result<(EntryKind, ObjectId), Error> {
    let meta = fs::symlink_metadata(path).map_err(|e| Error::io(path, e))?;
    let file_type = meta.file_type();
    if file_type.is_symlink() {
        let target = fs::read_link(path).map_err(|e| Error::io(path, e))?;
        let target = target
            .to_str()
            .ok_or_else(|| Error::InvalidName(target.display().to_string()))?;
        return Ok((EntryKind::Symlink, sink.bytes(target.as_bytes())?));
    }
    if file_type.is_dir() {
        let mut entries = Vec::new();
        for entry in fs::read_dir(path).map_err(|e| Error::io(path, e))? {
            let entry = entry.map_err(|e| Error::io(path, e))?;
            let name = entry.file_name();
            let name = name
                .to_str()
                .ok_or_else(|| Error::InvalidName(name.to_string_lossy().into_owned()))?
                .to_owned();
            let child_rel = rel.join(&name);
            if !filter(&child_rel) {
                continue;
            }
            let (kind, id) = snapshot(&entry.path(), &child_rel, filter, sink)?;
            entries.push(TreeEntry { name, kind, id });
        }
        let tree = Tree::new(entries)?;
        return Ok((EntryKind::Tree, sink.tree(&tree)?));
    }
    let kind = if is_executable(&meta) {
        EntryKind::Executable
    } else {
        EntryKind::File
    };
    Ok((kind, sink.blob(path)?))
}

#[cfg(unix)]
fn is_executable(meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_: &fs::Metadata) -> bool {
    false
}

#[cfg(unix)]
fn set_executable(path: &Path) -> Result<(), Error> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = fs::metadata(path)
        .map_err(|e| Error::io(path, e))?
        .permissions();
    perms.set_mode(perms.mode() | 0o111);
    fs::set_permissions(path, perms).map_err(|e| Error::io(path, e))
}

#[cfg(not(unix))]
fn set_executable(_: &Path) -> Result<(), Error> {
    Ok(())
}

/// Validates that a symlink target inside a tree at `depth` stays within the tree root
/// and does not traverse into reserved directories.
pub(crate) fn is_safe_symlink_target(target: &str, depth: usize, reserved_names: &[&str]) -> bool {
    if target.is_empty()
        || target.len() > 4096
        || target.starts_with('/')
        || target.contains(['\\', ':', '\0'])
        || target.chars().any(char::is_control)
    {
        return false;
    }
    let mut cur_depth: usize = depth.saturating_sub(1);
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if cur_depth == 0 {
                    return false;
                }
                cur_depth -= 1;
            }
            name => {
                if reserved_names
                    .iter()
                    .any(|reserved| name.eq_ignore_ascii_case(reserved))
                {
                    return false;
                }
                cur_depth += 1;
            }
        }
    }
    true
}

pub(crate) type SymlinkLookup<'a> = &'a dyn Fn(&[String]) -> Result<Option<String>, Error>;

/// Resolves a symlink target component-by-component inside a tree, following intermediate
/// symlinks to block multi-hop escapes (`sub/hop -> ".."` + `sub/escape -> "hop/../outside"`),
/// symlink cycles, and reserved directory traversal.
pub(crate) fn validate_resolved_symlink(
    parent_path: &[String],
    target: &str,
    reserved_names: &[&str],
    lookup_symlink: SymlinkLookup<'_>,
    hops: usize,
) -> Result<(), Error> {
    const MAX_SYMLINK_HOPS: usize = 16;
    if hops > MAX_SYMLINK_HOPS
        || !is_safe_symlink_target(target, parent_path.len() + 1, reserved_names)
    {
        return Err(Error::Corrupt(
            "symlink target escapes tree root or references reserved directory",
        ));
    }
    let mut cwd: Vec<String> = parent_path.to_vec();
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if cwd.pop().is_none() {
                    return Err(Error::Corrupt(
                        "symlink target escapes tree root or references reserved directory",
                    ));
                }
            }
            name => {
                if reserved_names
                    .iter()
                    .any(|reserved| name.eq_ignore_ascii_case(reserved))
                {
                    return Err(Error::Corrupt(
                        "symlink target escapes tree root or references reserved directory",
                    ));
                }
                let mut probe = cwd.clone();
                probe.push(name.to_owned());
                if let Some(next_target) = lookup_symlink(&probe)? {
                    let resolved = resolve_symlink_path(
                        &cwd,
                        &next_target,
                        reserved_names,
                        lookup_symlink,
                        hops + 1,
                    )?;
                    cwd = resolved;
                } else {
                    cwd = probe;
                }
            }
        }
    }
    Ok(())
}

fn resolve_symlink_path(
    parent_path: &[String],
    target: &str,
    reserved_names: &[&str],
    lookup_symlink: SymlinkLookup<'_>,
    hops: usize,
) -> Result<Vec<String>, Error> {
    const MAX_SYMLINK_HOPS: usize = 16;
    if hops > MAX_SYMLINK_HOPS
        || !is_safe_symlink_target(target, parent_path.len() + 1, reserved_names)
    {
        return Err(Error::Corrupt(
            "symlink target escapes tree root or references reserved directory",
        ));
    }
    let mut cwd: Vec<String> = parent_path.to_vec();
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if cwd.pop().is_none() {
                    return Err(Error::Corrupt(
                        "symlink target escapes tree root or references reserved directory",
                    ));
                }
            }
            name => {
                if reserved_names
                    .iter()
                    .any(|reserved| name.eq_ignore_ascii_case(reserved))
                {
                    return Err(Error::Corrupt(
                        "symlink target escapes tree root or references reserved directory",
                    ));
                }
                let mut probe = cwd.clone();
                probe.push(name.to_owned());
                if let Some(next_target) = lookup_symlink(&probe)? {
                    cwd = resolve_symlink_path(
                        &cwd,
                        &next_target,
                        reserved_names,
                        lookup_symlink,
                        hops + 1,
                    )?;
                } else {
                    cwd = probe;
                }
            }
        }
    }
    Ok(cwd)
}

#[cfg(unix)]
fn make_symlink(target: &str, dest: &Path) -> Result<(), Error> {
    std::os::unix::fs::symlink(target, dest).map_err(|e| Error::io(dest, e))
}

#[cfg(not(unix))]
fn make_symlink(_target: &str, dest: &Path) -> Result<(), Error> {
    Err(Error::io(
        dest,
        io::Error::new(
            io::ErrorKind::Unsupported,
            "symbolic links are unsupported on this platform",
        ),
    ))
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn removing_an_object_twice_counts_the_bytes_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("object");
        let contents = b"stored object\n";
        fs::write(&path, contents).unwrap();

        assert_eq!(remove(&path).unwrap(), contents.len() as u64);
        assert!(!path.exists());
        assert_eq!(remove(&path).unwrap(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn setting_executable_permissions_is_idempotent() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("run.sh");
        fs::write(&path, b"#!/bin/sh\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();

        for _ in 0..2 {
            set_executable(&path).unwrap();
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o751
            );
        }
    }
}
