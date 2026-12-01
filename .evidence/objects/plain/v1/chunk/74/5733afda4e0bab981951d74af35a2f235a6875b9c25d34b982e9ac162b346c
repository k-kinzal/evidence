//! Opaque records derived from evidence, with local roots and public history links.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read as _;
use std::path::{Path, PathBuf};

use evidence_ledger::objects::Storage;
use serde::{Deserialize, Serialize};

use crate::format::{ObjectId, SnapshotStorage};
use crate::layout::Layout;
use crate::workspace::Workspace;
use crate::{Error, Pair, Result};

/// The identity and storage class of an input version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SnapshotRef {
    /// Content identity of the version.
    pub snapshot: ObjectId,
    /// Storage class, if established.
    pub storage: Option<SnapshotStorage>,
}

impl SnapshotRef {
    fn root(self) -> (ObjectId, Option<Storage>) {
        (self.snapshot, self.storage.map(Into::into))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Attachment {
    namespace: String,
    owners: BTreeSet<String>,
    object: SnapshotRef,
    inputs: Vec<SnapshotRef>,
}

fn index_path(layout: &Layout) -> PathBuf {
    layout.meta_dir().join("private").join("attachments.json")
}

pub(crate) fn load(layout: &Layout) -> Result<Vec<Attachment>> {
    let path = index_path(layout);
    let bytes = if let Some(bytes) = layout.index().get("attachments", "all")? {
        bytes
    } else {
        match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(Error::io(&path, e)),
        }
    };
    serde_json::from_slice(&bytes).map_err(|e| Error::Invalid(format!("{}: {e}", path.display())))
}

pub(crate) fn roots(
    index: &[Attachment],
) -> impl Iterator<Item = (ObjectId, Option<Storage>)> + '_ {
    index.iter().flat_map(|entry| {
        std::iter::once(entry.object)
            .chain(entry.inputs.iter().copied())
            .map(SnapshotRef::root)
    })
}

pub(crate) type ObjectLinks = BTreeMap<ObjectId, ObjectId>;
pub(crate) type NamespacedLinks = BTreeMap<String, ObjectLinks>;

pub(crate) fn publish(
    layout: &Layout,
    index: &[Attachment],
    pair: &Pair,
    mut known: impl FnMut(&str, ObjectId) -> Result<bool>,
    objects: &evidence_ledger::SharedObjects,
) -> Result<NamespacedLinks> {
    let mut links = NamespacedLinks::new();
    let mut store = None;
    for entry in index.iter().filter(|entry| {
        entry.object.storage == Some(SnapshotStorage::Plain) && entry.owners.contains(&pair.id)
    }) {
        let id = entry.object.snapshot;
        if known(&entry.namespace, id)? {
            continue;
        }
        if store.is_none() {
            store = Some(layout.store()?.scoped(Storage::Plain));
        }
        let Some(store) = &store else { continue };
        let bytes = match store.read_blob(&id) {
            Ok(bytes) => bytes,
            Err(error) => {
                tracing::debug!(%error, %id, "linked object unavailable");
                continue;
            }
        };
        let manifest = objects.put(evidence_ledger::Domain::Plain, &*bytes)?;
        links
            .entry(entry.namespace.clone())
            .or_default()
            .insert(id, manifest);
    }
    Ok(links)
}

pub(crate) fn read_link(layout: &Layout, id: ObjectId, manifest: ObjectId) -> Result<Vec<u8>> {
    let objects = layout.ledger().object_store();
    let mut reader = objects.open(evidence_ledger::Domain::Plain, &manifest)?;
    if reader.digest() != id {
        return Err(Error::Store(
            evidence_ledger::objects::Error::DigestMismatch(id),
        ));
    }
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .map_err(|error| match error.into_inner() {
            Some(inner) => match inner.downcast::<evidence_ledger::objects::Error>() {
                Ok(error) => Error::from(*error),
                Err(inner) => Error::io("linked object", std::io::Error::other(inner)),
            },
            None => Error::Invalid(format!("could not read linked object {id}")),
        })?;
    Ok(bytes)
}

/// An exclusive project transaction over one refreshed evidence graph.
#[derive(Debug)]
pub struct RecordTransaction<'a> {
    pub(crate) layout: &'a Layout,
    pub(crate) ws: &'a Workspace,
    files: BTreeMap<PathBuf, Vec<u8>>,
    attachments: Vec<Attachment>,
}

impl RecordTransaction<'_> {
    /// Pairs in the locked worktree.
    pub fn pairs(&self) -> &[Pair] {
        self.ws.pairs()
    }

    /// The pair with this ID in the locked worktree.
    pub fn pair(&self, id: &str) -> Option<&Pair> {
        self.ws.get(id)
    }

    /// Stages a companion file inside the project for this transaction.
    pub fn stage_file(&mut self, path: &Path, bytes: Vec<u8>) -> Result<()> {
        let parent = path
            .parent()
            .ok_or_else(|| Error::Invalid("missing file parent".into()))?;
        let parent = parent.canonicalize().map_err(|e| Error::io(parent, e))?;
        let root = self.layout.root();
        let name = path
            .file_name()
            .ok_or_else(|| Error::Invalid("missing file name".into()))?;
        if !parent.starts_with(root)
            || parent.starts_with(self.layout.meta_dir())
            || parent.strip_prefix(root).is_ok_and(|p| {
                p.components()
                    .any(|c| crate::layout::reserved_path_name(c.as_os_str()))
            })
        {
            return Err(Error::Invalid(format!(
                "{}: expected a companion file inside the worktree",
                path.display()
            )));
        }
        let path = parent.join(name);
        if self
            .pairs()
            .iter()
            .any(|pair| path == pair.subject_path || path == pair.evid_path)
        {
            return Err(Error::Invalid(format!(
                "{} is already an Evidence subject or definition",
                path.display()
            )));
        }
        self.files.insert(path, bytes);
        Ok(())
    }

    /// Adopts opaque bytes with their owners and exact input versions.
    ///
    /// Missing inputs stop adoption. Unknown storage classes force local encryption.
    /// A replay can cite the original artifact as its input.
    pub fn record_attachment(
        &mut self,
        namespace: &str,
        owners: BTreeSet<String>,
        bytes: &[u8],
        inputs: Vec<SnapshotRef>,
    ) -> Result<SnapshotRef> {
        for input in &inputs {
            let present = match input.storage {
                Some(storage) => self
                    .ws
                    .store()
                    .scoped(storage.into())
                    .contains(&input.snapshot),
                None => self.ws.store().contains(&input.snapshot),
            };
            if !present {
                return Err(Error::Conflict(format!(
                    "snapshot {} is no longer available",
                    input.snapshot
                )));
            }
        }
        self.stage_attachment(namespace, owners, bytes, inputs, None)
    }

    /// Registers a recovered record whose bytes and input classes have been verified by its
    /// reader. Input snapshots may be absent in this replica. Recovery preserves the prior
    /// storage restriction and keeps any available inputs reachable.
    pub fn recover_attachment(
        &mut self,
        namespace: &str,
        owners: BTreeSet<String>,
        bytes: &[u8],
        inputs: Vec<SnapshotRef>,
        storage: SnapshotStorage,
    ) -> Result<SnapshotRef> {
        self.stage_attachment(namespace, owners, bytes, inputs, Some(storage))
    }

    fn stage_attachment(
        &mut self,
        namespace: &str,
        owners: BTreeSet<String>,
        bytes: &[u8],
        mut inputs: Vec<SnapshotRef>,
        existing_storage: Option<SnapshotStorage>,
    ) -> Result<SnapshotRef> {
        if !crate::format::document::valid_id(namespace)
            || owners.is_empty()
            || inputs.is_empty()
            || owners.iter().any(|id| self.pair(id).is_none())
        {
            return Err(Error::Invalid(
                "an attachment requires a namespace, owners and inputs".into(),
            ));
        }
        let mut seen = std::collections::HashSet::new();
        inputs.retain(|input| seen.insert(*input));
        let storage = if existing_storage != Some(SnapshotStorage::Encrypted)
            && inputs
                .iter()
                .all(|input| input.storage == Some(SnapshotStorage::Plain))
        {
            SnapshotStorage::Plain
        } else {
            SnapshotStorage::Encrypted
        };
        let object = self.restore_blob(bytes, storage)?;
        self.attachments.push(Attachment {
            namespace: namespace.into(),
            owners,
            object,
            inputs,
        });
        Ok(object)
    }

    /// Restores verified bytes to the specified storage class without adopting a record.
    pub fn restore_blob(&self, bytes: &[u8], storage: SnapshotStorage) -> Result<SnapshotRef> {
        let snapshot = self.ws.store().scoped(storage.into()).put_bytes(bytes)?;
        Ok(SnapshotRef {
            snapshot,
            storage: Some(storage),
        })
    }
}

pub(crate) fn transact<T>(
    layout: &Layout,
    action: impl FnOnce(&mut RecordTransaction<'_>) -> Result<T>,
) -> Result<T> {
    let _lock = layout.lock()?;
    let layout = &layout.writable()?;
    layout.journal().recover()?;
    let ws = Workspace::load(layout)?;
    let mut record = RecordTransaction {
        layout,
        ws: &ws,
        files: BTreeMap::new(),
        attachments: Vec::new(),
    };
    let value = action(&mut record)?;
    let mut tx = layout.journal().begin("attachments")?;
    if !record.attachments.is_empty() {
        let mut index = load(layout)?;
        let mut owners = BTreeSet::new();
        for attachment in record.attachments {
            if !index.contains(&attachment) {
                owners.extend(attachment.owners.iter().cloned());
                index.push(attachment);
            }
        }
        if !owners.is_empty() {
            let bytes = serde_json::to_vec(&index).map_err(|e| Error::Invalid(e.to_string()))?;
            tx.stage_index(&layout.index(), "attachments", "all", Some(&bytes))?;
            let old = index_path(layout);
            if old.exists() {
                tx.stage_delete(&old);
            }
            let staged = layout.staging(&mut tx)?;
            let mut work = crate::distributed::Worktree::open(&staged)?;
            let mut locks = crate::adoption::AdoptedSubjects::load(layout)?;
            let skip = ws
                .pairs()
                .iter()
                .map(|p| p.id.clone())
                .chain(work.current_heads().into_keys())
                .filter(|id| !owners.contains(id))
                .collect();
            work.stage_edits(
                &ws,
                jiff::Timestamp::now(),
                &skip,
                &index,
                &mut locks,
                &mut tx,
            )?;
        }
    }
    for (path, bytes) in record.files {
        tx.stage_bytes(&path, &bytes)?;
    }
    tx.commit()?;
    Ok(value)
}

pub(crate) fn open_local(
    layout: &Layout,
    key: ObjectId,
    context: &[u8],
    ciphertext: &[u8],
) -> Result<Option<zeroize::Zeroizing<Vec<u8>>>> {
    layout
        .key()
        .filter(|owner| owner.id() == key)
        .map(|owner| {
            owner
                .open(context, ciphertext)
                .map_err(|error| Error::io("sealed local data", error))
        })
        .transpose()
}

impl RecordTransaction<'_> {
    /// Seals a small value with the local project key and caller-provided context.
    pub fn seal_local(&self, context: &[u8], bytes: &[u8]) -> Result<(ObjectId, Vec<u8>)> {
        let key = self
            .layout
            .key()
            .ok_or_else(|| Error::Invalid("project key unavailable".into()))?;
        let sealed = key
            .seal(context, bytes)
            .map_err(|error| Error::io("sealed local data", error))?;
        Ok((key.id(), sealed))
    }

    /// Opens a locally sealed value if this worktree holds its key.
    pub fn open_local(
        &self,
        key: ObjectId,
        context: &[u8],
        ciphertext: &[u8],
    ) -> Result<Option<zeroize::Zeroizing<Vec<u8>>>> {
        open_local(self.layout, key, context, ciphertext)
    }
}
