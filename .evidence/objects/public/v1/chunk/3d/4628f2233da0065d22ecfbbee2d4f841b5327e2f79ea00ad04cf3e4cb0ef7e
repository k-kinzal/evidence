//! Resolving versions of subjects and references.
//!
//! Every reader of content goes through this module: it chooses the version (the captured
//! file of an editable subject, the adopted version of a produced one, or a fixed revision),
//! reads the bytes of that version, resolves a `path` inside a directory, applies the selector,
//! and hashes the fragment. The snapshot id and the fragment therefore always come from the
//! same bytes.

use std::borrow::Cow;
use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use evidence_ledger::objects::{ObjectId, ObjectKind, ObjectRef, Store};

use crate::format::{KnowledgeOrigin, RefVersion, Reference, Selector};
use crate::graph::DeclaredGraph;
use crate::reliability::Reliability;
use crate::state::{PinnedTarget, SnapshotStorage};
use crate::workspace::{Knowledge, Workspace};

/// Paths never included in directory snapshots.
pub(crate) fn snapshot_filter(rel: &Path) -> bool {
    rel.components()
        .all(|component| !component.as_os_str().eq_ignore_ascii_case(".git"))
}

/// Refuse destructive replacement when the directory contains data omitted from its snapshot.
pub(crate) fn check_replaceable(path: &Path) -> crate::Result<()> {
    visit_excluded(path, |child| {
        Err(crate::Error::Conflict(format!(
            "preserve unrecorded data at {} before replacing {}",
            child.display(),
            path.display()
        )))
    })
}

pub(crate) fn visit_excluded(
    path: &Path,
    mut visit: impl FnMut(&Path) -> crate::Result<()>,
) -> crate::Result<()> {
    let mut pending = vec![path.to_owned()];
    while let Some(dir) = pending.pop() {
        match std::fs::symlink_metadata(&dir) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => continue,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(crate::Error::io(&dir, e)),
        }
        for child in std::fs::read_dir(&dir).map_err(|e| crate::Error::io(&dir, e))? {
            let child = child.map_err(|e| crate::Error::io(&dir, e))?;
            if !snapshot_filter(Path::new(&child.file_name())) {
                visit(&child.path())?;
                continue;
            }
            if child
                .file_type()
                .map_err(|e| crate::Error::io(child.path(), e))?
                .is_dir()
            {
                pending.push(child.path());
            }
        }
    }
    Ok(())
}

/// Portable execute permission of a standalone file. Directory members carry it in the tree.
pub(crate) fn executable(path: &Path) -> Option<bool> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let meta = std::fs::symlink_metadata(path).ok()?;
        meta.is_file()
            .then(|| meta.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

pub(crate) fn restore_executable(path: &Path, executable: Option<bool>) -> crate::Result<()> {
    #[cfg(unix)]
    if let Some(executable) = executable {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = std::fs::metadata(path)
            .map_err(|e| crate::Error::io(path, e))?
            .permissions();
        let mode = permissions.mode();
        permissions.set_mode(if executable {
            mode | 0o111
        } else {
            mode & !0o111
        });
        std::fs::set_permissions(path, permissions).map_err(|e| crate::Error::io(path, e))?;
    }
    #[cfg(not(unix))]
    let _ = (path, executable);
    Ok(())
}

/// Hash of the subject as it is on disk, or `None` if it does not exist.
pub(crate) fn disk_snapshot(path: &Path) -> Option<ObjectId> {
    disk_object(path).map(|object| object.digest)
}

pub(crate) fn disk_object(path: &Path) -> Option<ObjectRef> {
    evidence_ledger::objects::hash_path_ref(path, &snapshot_filter).ok()
}

/// A cache hit is only a working-tree observation. Execution and inspection still
/// capture the subject bytes and verify the typed digest independently.
pub(crate) fn observed_disk(
    layout: &crate::layout::Layout,
    path: &Path,
    tx: Option<&mut evidence_ledger::journal::Transaction>,
) -> crate::Result<Option<ObjectRef>> {
    #[cfg(unix)]
    {
        let stamp = || directory_stamp(path).ok();
        let Some(before) = stamp() else {
            return Ok(disk_object(path));
        };
        let index = layout.index();
        let key = layout.relative(path);
        let cipher = layout
            .key()
            .filter(|_| layout.config().config.store.encryption_enabled());
        let context = [b"evidence-worktree-stat/v1\0".as_slice(), key.as_bytes()].concat();
        let cached = index.get("stat", &key)?.and_then(|bytes| match cipher {
            Some(key) => key.open(&context, &bytes).ok().map(|clear| clear.to_vec()),
            None => Some(bytes),
        });
        if let Some(bytes) = cached
            && let Ok((cached, object)) = serde_json::from_slice(&bytes)
            && before == cached
        {
            return Ok(Some(object));
        }
        let object = disk_object(path);
        if stamp() != Some(before) {
            return Err(crate::Error::Conflict(format!(
                "{} changed during capture",
                path.display()
            )));
        }
        if let (Some(object), Some(tx)) = (object, tx) {
            let bytes = serde_json::to_vec(&(before, object))
                .map_err(|e| crate::Error::Invalid(e.to_string()))?;
            let bytes = match cipher {
                Some(key) => key
                    .seal(&context, &bytes)
                    .map_err(|e| crate::Error::io(path, e))?,
                None => bytes,
            };
            tx.stage_index(&index, "stat", &key, Some(&bytes))?;
        }
        Ok(object)
    }
    #[cfg(not(unix))]
    {
        let _ = (layout, tx);
        Ok(disk_object(path))
    }
}

#[cfg(unix)]
fn directory_stamp(root: &Path) -> std::io::Result<ObjectId> {
    use std::os::unix::fs::MetadataExt as _;
    let mut digest = evidence_ledger::objects::Hasher::new();
    let mut pending = vec![root.to_owned()];
    while let Some(path) = pending.pop() {
        let metadata = std::fs::symlink_metadata(&path)?;
        let name = path.as_os_str().as_encoded_bytes();
        digest.update(&(name.len() as u64).to_be_bytes());
        digest.update(name);
        for value in [
            metadata.dev(),
            metadata.ino(),
            metadata.size(),
            u64::from(metadata.mode()),
        ] {
            digest.update(&value.to_be_bytes());
        }
        for value in [
            metadata.mtime(),
            metadata.mtime_nsec(),
            metadata.ctime(),
            metadata.ctime_nsec(),
        ] {
            digest.update(&value.to_be_bytes());
        }
        if metadata.is_dir() {
            let mut children = std::fs::read_dir(path)?
                .map(|e| e.map(|e| e.path()))
                .collect::<std::io::Result<Vec<_>>>()?;
            children.sort();
            pending.extend(
                children
                    .into_iter()
                    .filter(|p| p.strip_prefix(root).is_ok_and(snapshot_filter)),
            );
        }
    }
    Ok(digest.finish())
}

/// A resolved version of a subject: its snapshot id and where its bytes are.
#[derive(Debug, Clone)]
pub(crate) enum Version {
    /// A version in the object store (adopted content, a fixed revision).
    Stored(ObjectRef, Option<SnapshotStorage>),
    /// Immutable spill storage owned by this capture.
    Frozen(Arc<FrozenSnapshot>, SnapshotStorage),
    /// An editable subject as captured from disk. A file's bytes are read once, so the
    /// snapshot id and every fragment come from the same bytes.
    Captured {
        object: ObjectRef,
        path: PathBuf,
        bytes: Option<Arc<Vec<u8>>>,
        storage: SnapshotStorage,
    },
}

#[derive(Debug)]
pub(crate) struct FrozenSnapshot {
    pub(crate) root: ObjectRef,
    pub(crate) store: Store,
    _directory: tempfile::TempDir,
}

impl Version {
    /// Import an old public version into disposable storage for a read-only inspection.
    pub(crate) fn from_public(
        layout: &crate::layout::Layout,
        plain: crate::state::PublicSnapshot,
        expected: ObjectRef,
    ) -> crate::Result<Self> {
        let directory = tempfile::tempdir().map_err(|e| crate::Error::io("snapshot scratch", e))?;
        let store = Store::at(directory.path());
        let kind = crate::plain::snapshot_kind(plain);
        let digest = layout
            .shared_objects()
            .restore_snapshot(&store, plain.object, kind)?;
        let root = ObjectRef { kind, digest };
        if root != expected {
            return Err(crate::Error::Invalid(
                "unexpected public snapshot identity".into(),
            ));
        }
        Ok(Self::Frozen(
            Arc::new(FrozenSnapshot {
                root,
                store,
                _directory: directory,
            }),
            SnapshotStorage::Plain,
        ))
    }

    /// Snapshot id.
    pub(crate) fn snapshot(&self) -> ObjectId {
        self.object().digest
    }

    pub(crate) fn object(&self) -> ObjectRef {
        match self {
            Self::Stored(object, _) | Self::Captured { object, .. } => *object,
            Self::Frozen(snapshot, _) => snapshot.root,
        }
    }

    pub(crate) fn directory(&self) -> bool {
        self.object().kind == ObjectKind::Tree
    }

    /// A selected file or passage is independent of the rest of its container.
    pub(crate) fn matches_selection(
        &self,
        fragment: Option<ObjectId>,
        snapshot: ObjectId,
        directory: bool,
        previous_fragment: Option<ObjectId>,
    ) -> bool {
        fragment == previous_fragment
            && (fragment.is_some() || self.snapshot() == snapshot && self.directory() == directory)
    }

    pub(crate) fn storage(&self) -> Option<SnapshotStorage> {
        match self {
            Self::Stored(_, storage) => *storage,
            Self::Frozen(_, storage) | Self::Captured { storage, .. } => Some(*storage),
        }
    }

    pub(crate) fn read_store<'a>(&'a self, store: &'a Store) -> Cow<'a, Store> {
        if let Self::Frozen(snapshot, _) = self {
            Cow::Borrowed(&snapshot.store)
        } else {
            self.store(store)
        }
    }

    pub(crate) fn store<'a>(&self, store: &'a Store) -> std::borrow::Cow<'a, Store> {
        match self.storage() {
            Some(storage) => std::borrow::Cow::Owned(store.scoped(storage.into())),
            None => std::borrow::Cow::Borrowed(store),
        }
    }
}

/// Why a version or a fragment cannot be resolved. The `code` of each variant is stable.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum ResolveError {
    /// No such evidence in the workspace.
    #[error("unknown evidence `{0}`")]
    UnknownEvidence(String),
    /// An editable subject does not exist.
    #[error("subject {0} does not exist")]
    SubjectMissing(String),
    /// A produced subject was never produced.
    #[error("`{0}` has not been produced yet")]
    NeverProduced(String),
    /// A stored version is not in the object store.
    #[error("version {0} is not in the object store")]
    NotStored(String),
    /// The requested snapshot policy conflicts with its dependencies.
    #[error("{0}")]
    StorageConflict(String),
    /// A file inside a directory version does not exist, or the version cannot be read.
    #[error("cannot read {0}")]
    Unreadable(String),
    /// The version is not text.
    #[error("{0} is not text")]
    NotText(String),
    /// The selector does not resolve.
    #[error("{0}")]
    Select(#[from] span_select::SelectError),
}

impl ResolveError {
    /// Stable code.
    pub(crate) fn code(&self) -> &'static str {
        match self {
            Self::UnknownEvidence(_) => "unknown-evidence",
            Self::SubjectMissing(_) => "subject-missing",
            Self::NeverProduced(_) => "never-produced",
            Self::NotStored(_) => "revision-missing",
            Self::StorageConflict(_) => "storage-conflict",
            Self::Unreadable(_) => "unreadable",
            Self::NotText(_) => "not-text",
            Self::Select(_) => "range-unresolvable",
        }
    }
}

/// A resolved reference: the version, its snapshot, and the fragment hash.
#[derive(Debug, Clone)]
pub(crate) struct Resolved {
    pub(crate) version: Version,
    /// Hash of the selected part (`None` for a whole-subject reference).
    pub(crate) fragment: Option<ObjectId>,
}

/// Reads versions from a workspace and its object store.
#[derive(Debug)]
pub(crate) struct Resolver<'a> {
    pub(crate) ws: &'a Workspace,
    pub(crate) store: &'a Store,
    /// The storage class of each subject's current version, decided once per resolver. The
    /// workspace is borrowed for the resolver's whole life, so the definitions and states the
    /// class depends on cannot change underneath it.
    pub(crate) storage_classes: RefCell<HashMap<String, Option<SnapshotStorage>>>,
    pub(crate) selections: span_select::SelectionCache,
    captures: Option<RefCell<Captures>>,
    /// The graph queries select from, built when the first one is evaluated.
    graph: OnceCell<Result<DeclaredGraph, String>>,
    reliability: OnceCell<Reliability>,
}

/// Successful captures of ordinary editable files during one inspection. Directory and
/// large-file versions do not own their bytes and are never retained here.
#[derive(Debug, Default)]
struct Captures {
    files: HashMap<String, Version>,
    bytes: usize,
}

impl Captures {
    fn remember(&mut self, id: &str, version: &Version) {
        const MAX_BYTES: usize = 16 * 1024 * 1024;
        const MAX_FILES: usize = 4096;
        if let Version::Captured {
            bytes: Some(bytes), ..
        } = version
            && bytes.len() <= MAX_BYTES - self.bytes
            && self.files.len() < MAX_FILES
        {
            self.bytes += bytes.len();
            self.files.insert(id.to_owned(), version.clone());
        }
    }
}

impl<'a> Resolver<'a> {
    pub(crate) fn new(ws: &'a Workspace) -> Self {
        Self {
            ws,
            store: ws.store(),
            storage_classes: RefCell::new(HashMap::new()),
            selections: span_select::SelectionCache::default(),
            captures: None,
            graph: OnceCell::new(),
            reliability: OnceCell::new(),
        }
    }

    /// Shares file captures across the claims of only this read operation.
    pub(crate) fn for_inspection(ws: &'a Workspace) -> Self {
        Self {
            captures: Some(RefCell::default()),
            ..Self::new(ws)
        }
    }

    /// The evidence and entries `query` selects now.
    pub(crate) fn select(&self, query: &str) -> crate::Result<BTreeSet<PinnedTarget>> {
        self.graph
            .get_or_init(|| DeclaredGraph::load(self.ws).map_err(|e| e.to_string()))
            .as_ref()
            .map_err(|e| crate::Error::Invalid(e.clone()))?
            .select(query)
    }

    /// The entries marked `unreliable` and what rests on them, traced once per resolver.
    pub(crate) fn reliability(&self) -> &Reliability {
        self.reliability.get_or_init(|| Reliability::trace(self))
    }

    fn capture_cache(&self, knowledge: &Knowledge) -> Option<&RefCell<Captures>> {
        self.captures.as_ref().filter(|_| {
            self.ws
                .get(&knowledge.id)
                .is_some_and(|local| std::ptr::eq(local, knowledge))
        })
    }

    /// The current version of a subject: the captured file when editable, the
    /// adopted version when produced.
    pub(crate) fn current(&self, knowledge: &Knowledge) -> Result<Version, ResolveError> {
        match knowledge.definition.origin() {
            KnowledgeOrigin::Generated => {
                let Some(content) = knowledge.state.as_ref().and_then(|s| s.content.as_ref())
                else {
                    return Err(ResolveError::NeverProduced(knowledge.id.clone()));
                };
                self.stored(content.snapshot, Some(content.storage), content.directory)
            }
            KnowledgeOrigin::Written => {
                let captures = self.capture_cache(knowledge);
                if let Some(captures) = captures
                    && let Some(version) = captures.borrow().files.get(&knowledge.id)
                {
                    return Ok(version.clone());
                }
                let storage = crate::storage_policy::editable(self, knowledge)?;
                let version = capture(&knowledge.subject_path, &knowledge.subject_rel, storage)?;
                if let Some(captures) = captures {
                    captures.borrow_mut().remember(&knowledge.id, &version);
                }
                Ok(version)
            }
        }
    }

    /// The current snapshot id of a piece of knowledge (cheap for produced subjects).
    pub(crate) fn current_snapshot(&self, knowledge: &Knowledge) -> Option<ObjectId> {
        match knowledge.definition.origin() {
            KnowledgeOrigin::Generated => knowledge
                .state
                .as_ref()
                .and_then(|s| s.content.as_ref())
                .map(|c| c.snapshot),
            KnowledgeOrigin::Written => self
                .capture_cache(knowledge)
                .and_then(|captures| {
                    captures
                        .borrow()
                        .files
                        .get(&knowledge.id)
                        .map(Version::snapshot)
                })
                .or_else(|| disk_snapshot(&knowledge.subject_path)),
        }
    }

    /// A stored version, if the store has it.
    pub(crate) fn stored(
        &self,
        id: ObjectId,
        storage: Option<SnapshotStorage>,
        directory: bool,
    ) -> Result<Version, ResolveError> {
        let store = storage.map_or_else(|| self.store.clone(), |c| self.store.scoped(c.into()));
        let object = crate::state::snapshot_ref(id, directory);
        if store.contains_ref(object) {
            Ok(Version::Stored(object, storage))
        } else {
            Err(ResolveError::NotStored(id.short()))
        }
    }

    /// Fixed references name a digest, which can identify more than one physical copy.
    /// Use a recorded class when possible. A digest with competing classes is conservative.
    pub(crate) fn fixed(
        &self,
        knowledge: Option<&Knowledge>,
        id: ObjectId,
    ) -> Result<Version, ResolveError> {
        use evidence_ledger::objects::Storage;
        let storage = knowledge.and_then(|p| p.state.as_ref()).and_then(|state| {
            state
                .content
                .iter()
                .filter(|c| c.snapshot == id)
                .map(|c| Some(c.storage))
                .chain(
                    state
                        .pins
                        .values()
                        .filter(|p| p.content.snapshot == id)
                        .map(|p| p.content.storage),
                )
                .reduce(|a, b| if a == b { a } else { None })
                .flatten()
        });
        let encrypted = self.store.scoped(Storage::Encrypted).contains(&id);
        let storage = match storage {
            Some(SnapshotStorage::Plain) if encrypted => None,
            None if !encrypted && self.store.scoped(Storage::Plain).contains(&id) => {
                Some(SnapshotStorage::Plain)
            }
            storage => storage,
        };
        // A digest-only declaration is ambiguous when the store has both
        // kinds. A later adoption cannot choose a kind for the fixed revision.
        let store = storage.map_or_else(|| self.store.clone(), |c| self.store.scoped(c.into()));
        let object = store.reference(id).map_err(|e| match e {
            evidence_ledger::objects::Error::NotFound(_) => ResolveError::NotStored(id.short()),
            other => ResolveError::Unreadable(other.to_string()),
        })?;
        Ok(Version::Stored(object, storage))
    }

    /// The version a reference declared in `from_pair` resolves to.
    pub(crate) fn version_of(
        &self,
        from_knowledge: &Knowledge,
        reference: &Reference,
    ) -> Result<Version, ResolveError> {
        match reference.version() {
            RefVersion::Current => {
                let knowledge = self
                    .ws
                    .resolve_ref(from_knowledge, reference)
                    .ok_or_else(|| ResolveError::UnknownEvidence(reference.target.clone()))?;
                self.current(knowledge)
            }
            RefVersion::Revision(v) => {
                self.fixed(self.ws.resolve_ref(from_knowledge, reference), v)
            }
        }
    }

    /// Resolves a reference declared in `from_pair`: its version and the hash of the selected part.
    pub(crate) fn resolve(
        &self,
        from_knowledge: &Knowledge,
        reference: &Reference,
    ) -> Result<Resolved, ResolveError> {
        let version = self.version_of(from_knowledge, reference)?;
        let fragment = self.fragment(&version, reference.path(), reference.selector())?;
        Ok(Resolved { version, fragment })
    }

    /// Hash of the part of `version` that `path` and `selector` select (`None` when they
    /// select the whole subject).
    pub(crate) fn fragment(
        &self,
        version: &Version,
        path: Option<&str>,
        selector: Option<&Selector>,
    ) -> Result<Option<ObjectId>, ResolveError> {
        if path.is_none() && selector.is_none() {
            return Ok(None);
        }
        let Some(selector) = selector else {
            return self.object_at(version, path.unwrap_or_default()).map(Some);
        };
        let text = self.text_for(version, path)?;
        Ok(Some(ObjectId::of(
            self.selections.select(selector, &text)?.1.as_bytes(),
        )))
    }

    /// The text of a file of `version` (`path` inside a directory version).
    pub(crate) fn text(
        &self,
        version: &Version,
        path: Option<&str>,
    ) -> Result<String, ResolveError> {
        self.text_for(version, path).map(Cow::into_owned)
    }

    fn text_for<'v>(
        &self,
        version: &'v Version,
        path: Option<&str>,
    ) -> Result<Cow<'v, str>, ResolveError> {
        let not_text = || {
            ResolveError::NotText(path.map_or_else(|| version.snapshot().short(), str::to_owned))
        };
        if let Version::Captured {
            bytes: Some(bytes), ..
        } = version
            && path.is_none_or(str::is_empty)
        {
            return std::str::from_utf8(bytes)
                .map(Cow::Borrowed)
                .map_err(|_| not_text());
        }
        String::from_utf8(self.bytes(version, path)?)
            .map(Cow::Owned)
            .map_err(|_| not_text())
    }

    /// The bytes of a file of `version`.
    pub(crate) fn bytes(
        &self,
        version: &Version,
        path: Option<&str>,
    ) -> Result<Vec<u8>, ResolveError> {
        let path = path.filter(|p| !p.is_empty());
        match version {
            Version::Stored(_, _) | Version::Frozen(_, _) => {
                let store = version.read_store(self.store);
                let root = version.object();
                let object = store
                    .resolve_ref(root, path.unwrap_or_default())
                    .map_err(|_| ResolveError::Unreadable(describe(&root.digest, path)))?;
                if object.kind != ObjectKind::Blob {
                    return Err(ResolveError::Unreadable(describe(&root.digest, path)));
                }
                store
                    .read_blob(&object.digest)
                    .map_err(|_| ResolveError::Unreadable(describe(&root.digest, path)))
            }
            Version::Captured {
                path: root, bytes, ..
            } => match (path, bytes) {
                (None, Some(bytes)) => Ok(bytes.as_ref().clone()),
                (Some(_), Some(_)) => Err(ResolveError::Unreadable(
                    "a file has no child entries".into(),
                )),
                (Some(inner), None) if !evidence_ledger::portable_path(inner) => {
                    Err(ResolveError::Unreadable(inner.to_owned()))
                }
                (inner, _) => {
                    let file = inner.map_or_else(|| root.clone(), |p| root.join(p));
                    std::fs::read(&file)
                        .map_err(|_| ResolveError::Unreadable(file.display().to_string()))
                }
            },
        }
    }

    /// A path selects a file. A subtree with the same digest cannot stand in for it.
    fn object_at(&self, version: &Version, path: &str) -> Result<ObjectId, ResolveError> {
        let object = match version {
            Version::Stored(_, _) | Version::Frozen(_, _) => version
                .read_store(self.store)
                .resolve_ref(version.object(), path)
                .ok(),
            Version::Captured {
                path: root,
                bytes: None,
                ..
            } if evidence_ledger::portable_path(path) => disk_object(&root.join(path)),
            Version::Captured { .. } => None,
        };
        object
            .filter(|o| o.kind == ObjectKind::Blob)
            .map(|o| o.digest)
            .ok_or_else(|| ResolveError::Unreadable(describe(&version.snapshot(), Some(path))))
    }

    /// Stores a version in the object store (an editable subject is captured into it), and
    /// returns the stored version. A captured file is stored from the bytes already read.
    pub(crate) fn keep(
        &self,
        version: &Version,
    ) -> Result<Version, evidence_ledger::objects::Error> {
        let store = version.store(self.store);
        let object = match version {
            Version::Stored(_, _) => return Ok(version.clone()),
            Version::Frozen(snapshot, _) => {
                store.import(&snapshot.store, snapshot.root)?;
                snapshot.root
            }
            Version::Captured {
                bytes: Some(bytes), ..
            } => ObjectRef {
                kind: ObjectKind::Blob,
                digest: store.put_bytes(bytes)?,
            },
            Version::Captured { path, .. } => store.capture(path, &snapshot_filter)?,
        };
        Ok(Version::Stored(object, version.storage()))
    }
}

fn describe(id: &ObjectId, path: Option<&str>) -> String {
    match path {
        Some(p) => format!("{}:{p}", id.short()),
        None => id.short(),
    }
}

/// Captures an editable subject from disk.
pub(crate) fn capture(
    path: &Path,
    label: &str,
    storage: SnapshotStorage,
) -> Result<Version, ResolveError> {
    let meta = std::fs::symlink_metadata(path)
        .map_err(|_| ResolveError::SubjectMissing(label.to_owned()))?;
    if meta.is_file() && meta.len() <= evidence_ledger::objects::CHUNK_SIZE as u64 {
        let bytes = std::fs::read(path).map_err(|_| ResolveError::Unreadable(label.to_owned()))?;
        return Ok(Version::Captured {
            object: ObjectRef {
                kind: ObjectKind::Blob,
                digest: ObjectId::of(&bytes),
            },
            path: path.to_path_buf(),
            bytes: Some(Arc::new(bytes)),
            storage,
        });
    }
    let unreadable = || ResolveError::Unreadable(label.to_owned());
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        builder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    let directory = builder.tempdir().map_err(|_| unreadable())?;
    let store = Store::at(directory.path());
    let root = store
        .capture(path, &snapshot_filter)
        .map_err(|_| unreadable())?;
    Ok(Version::Frozen(
        Arc::new(FrozenSnapshot {
            root,
            store,
            _directory: directory,
        }),
        storage,
    ))
}
