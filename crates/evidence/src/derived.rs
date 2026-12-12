//! Opaque derived records and snapshot retention tied to evidence inputs, with confidentiality
//! propagation and public history links.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read as _;
use std::path::{Path, PathBuf};

use evidence_ledger::Visibility;
use evidence_ledger::objects::Storage;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::format::{ObjectId, RefVersion, Selector};
use crate::layout::Layout;
use crate::snapshot::Resolver;
use crate::state::SnapshotStorage;
use crate::workspace::Workspace;
use crate::{Error, Knowledge, Result};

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

/// The identity and location of an exact text span resolved from a subject version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedSpan {
    /// Evidence ID of the selected subject.
    pub evidence: String,
    /// Snapshot of the subject containing the selection.
    pub snapshot: ObjectId,
    /// Storage class of the snapshot, if known.
    pub storage: Option<SnapshotStorage>,
    /// File selected inside a directory subject.
    pub path: Option<String>,
    /// Selector narrowing the file.
    pub select: Option<Selector>,
    /// Hash of the exact selected text, including whitespace.
    pub fragment: ObjectId,
}

impl SelectedSpan {
    /// The exact input version required by a derived record.
    pub fn version(&self) -> SnapshotRef {
        SnapshotRef {
            snapshot: self.snapshot,
            storage: self.storage,
        }
    }
}

/// One stored derived record returned by [`crate::Project::derived_records`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DerivedRecord {
    /// Owning namespace (e.g. an extension name).
    pub namespace: String,
    /// Evidence IDs owning this record.
    pub owners: BTreeSet<String>,
    /// Content identity and storage class of the stored record.
    pub object: SnapshotRef,
    /// Input snapshots this record depends on.
    pub inputs: Vec<SnapshotRef>,
    /// Verified bytes of the record.
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DerivedEntry {
    pub(crate) namespace: String,
    pub(crate) owners: BTreeSet<String>,
    pub(crate) object: SnapshotRef,
    pub(crate) inputs: Vec<SnapshotRef>,
}

fn index_path(layout: &Layout) -> PathBuf {
    layout.meta_dir().join("private").join("derived.json")
}

pub(crate) fn load(layout: &Layout) -> Result<Vec<DerivedEntry>> {
    let path = index_path(layout);
    let bytes = if let Some(bytes) = layout.index().get("derived", "all")? {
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

type Retentions = BTreeMap<String, BTreeMap<String, Vec<SnapshotRef>>>;

pub(crate) fn load_retentions(layout: &Layout) -> Result<Retentions> {
    let Some(bytes) = layout.index().get("retentions", "all")? else {
        return Ok(Retentions::new());
    };
    serde_json::from_slice(&bytes).map_err(|e| Error::Invalid(format!("retentions index: {e}")))
}

pub(crate) fn roots(
    index: &[DerivedEntry],
) -> impl Iterator<Item = (ObjectId, Option<Storage>)> + '_ {
    index.iter().flat_map(|entry| {
        std::iter::once(entry.object)
            .chain(entry.inputs.iter().copied())
            .map(SnapshotRef::root)
    })
}

pub(crate) fn retention_roots(
    retentions: &Retentions,
) -> impl Iterator<Item = (ObjectId, Option<Storage>)> + '_ {
    retentions
        .values()
        .flat_map(BTreeMap::values)
        .flatten()
        .copied()
        .map(SnapshotRef::root)
}

pub(crate) fn records(layout: &Layout, owner: &str, namespace: &str) -> Result<Vec<DerivedRecord>> {
    let mut results = Vec::new();
    let mut seen = BTreeSet::new();
    let store = layout.store()?;
    for entry in load(layout)? {
        if entry.namespace != namespace || !entry.owners.contains(owner) {
            continue;
        }
        let Some(storage) = entry.object.storage else {
            continue;
        };
        match store
            .scoped(storage.into())
            .read_blob(&entry.object.snapshot)
        {
            Ok(bytes) => {
                seen.insert(entry.object.snapshot);
                results.push(DerivedRecord {
                    namespace: entry.namespace,
                    owners: entry.owners,
                    object: entry.object,
                    inputs: entry.inputs,
                    bytes,
                });
            }
            Err(error) => {
                let error = Error::from(error);
                if !error.missing_object() {
                    return Err(error);
                }
            }
        }
    }
    // Also surface public linked derived records synced via the ledger history.
    if let Ok(links) = crate::history::linked_objects(layout, owner, Some(namespace)) {
        for (id, manifest) in links {
            if !seen.insert(id) {
                continue;
            }
            match read_link(layout, id, manifest) {
                Ok(bytes) => {
                    results.push(DerivedRecord {
                        namespace: namespace.to_owned(),
                        owners: BTreeSet::from([owner.to_owned()]),
                        object: SnapshotRef {
                            snapshot: id,
                            storage: Some(SnapshotStorage::Plain),
                        },
                        inputs: Vec::new(),
                        bytes,
                    });
                }
                Err(error) if error.missing_object() => {}
                Err(error) => return Err(error),
            }
        }
    }
    Ok(results)
}

pub(crate) type ObjectLinks = BTreeMap<ObjectId, ObjectId>;
pub(crate) type NamespacedLinks = BTreeMap<String, ObjectLinks>;

pub(crate) fn publish(
    layout: &Layout,
    index: &[DerivedEntry],
    knowledge: &Knowledge,
    mut known: impl FnMut(&str, ObjectId) -> Result<bool>,
    objects: &evidence_ledger::SharedObjects,
) -> Result<NamespacedLinks> {
    let mut links = NamespacedLinks::new();
    let mut store = None;
    for entry in index.iter().filter(|entry| {
        entry.object.storage == Some(SnapshotStorage::Plain) && entry.owners.contains(&knowledge.id)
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
        let manifest = objects.put(Visibility::Public, &*bytes)?;
        links
            .entry(entry.namespace.clone())
            .or_default()
            .insert(id, manifest);
    }
    Ok(links)
}

pub(crate) fn read_link(layout: &Layout, id: ObjectId, manifest: ObjectId) -> Result<Vec<u8>> {
    let objects = layout.ledger().object_store();
    let mut reader = objects.open(Visibility::Public, &manifest)?;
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
    derived: Vec<DerivedEntry>,
    retentions: BTreeMap<(String, String), Vec<SnapshotRef>>,
}

impl RecordTransaction<'_> {
    /// Knowledge in the locked worktree.
    pub fn knowledge(&self) -> &[Knowledge] {
        self.ws.knowledge()
    }

    /// The knowledge with this ID in the locked worktree.
    pub fn get(&self, id: &str) -> Option<&Knowledge> {
        self.ws.get(id)
    }

    /// Resolves and freezes the present version of `evidence` (file or directory) in the store.
    pub fn freeze_subject(&self, evidence: &str) -> Result<SnapshotRef> {
        let resolver = Resolver::new(self.ws);
        let knowledge = self
            .ws
            .get(evidence)
            .ok_or_else(|| Error::NotFound(evidence.to_owned()))?;
        let resolved = resolver
            .current(knowledge)
            .map_err(|e| Error::Invalid(format!("{evidence}: {e}")))?;
        let frozen = resolver.keep(&resolved)?;
        Ok(SnapshotRef {
            snapshot: frozen.snapshot(),
            storage: frozen.storage(),
        })
    }

    /// Retains exact input snapshots in the local store under `(namespace, owner)` without
    /// mutating the owner's distributed Ledger history.
    pub fn retain_snapshots(
        &mut self,
        namespace: &str,
        owner: &str,
        mut inputs: Vec<SnapshotRef>,
    ) -> Result<()> {
        if !crate::format::document::valid_id(namespace) || self.get(owner).is_none() {
            return Err(Error::Invalid(
                "retaining snapshots requires a valid namespace and known owner".into(),
            ));
        }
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
        let mut seen = std::collections::HashSet::new();
        inputs.retain(|input| seen.insert(*input));
        self.retentions
            .insert((namespace.to_owned(), owner.to_owned()), inputs);
        Ok(())
    }

    /// Resolves and freezes an exact text span from a subject at `revision` using Core's resolver.
    pub fn select_span(
        &self,
        evidence: &str,
        revision: RefVersion,
        path: Option<&str>,
        select: Option<&Selector>,
    ) -> Result<(SelectedSpan, String)> {
        let resolver = Resolver::new(self.ws);
        let knowledge = self.ws.get(evidence);
        let resolved = match revision {
            RefVersion::Current => {
                resolver.current(knowledge.ok_or_else(|| Error::NotFound(evidence.to_owned()))?)
            }
            RefVersion::Revision(id) => resolver.fixed(knowledge, id),
        }
        .map_err(|e| Error::Invalid(format!("{evidence}: {e}")))?;
        let frozen = resolver.keep(&resolved)?;
        let text = resolver
            .text(&frozen, path)
            .map_err(|e| Error::Invalid(format!("{evidence}: {e}")))?;
        let text = match select {
            Some(selector) => selector
                .extract(&text)
                .map_err(|e| Error::Invalid(format!("{evidence}: {e}")))?
                .to_owned(),
            None => text,
        };
        Ok((
            SelectedSpan {
                evidence: evidence.to_owned(),
                snapshot: frozen.snapshot(),
                storage: frozen.storage(),
                path: path.map(str::to_owned),
                select: select.cloned(),
                fragment: ObjectId::of(text.as_bytes()),
            },
            text,
        ))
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
        match std::fs::symlink_metadata(&path) {
            Ok(meta) if !meta.is_file() => {
                return Err(Error::Invalid(format!(
                    "{} is not a regular file",
                    path.display()
                )));
            }
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(Error::io(&path, e)),
            _ => {}
        }
        if self
            .knowledge()
            .iter()
            .any(|knowledge| path == knowledge.subject_path || path == knowledge.evid_path)
            || self.ws.templates().iter().any(|t| path == t.path)
        {
            return Err(Error::Invalid(format!(
                "{} is already an Evidence subject or definition",
                path.display()
            )));
        }
        self.files.insert(path, bytes);
        Ok(())
    }

    /// Adopts opaque derived bytes with their owners and exact input versions.
    ///
    /// Confidentiality propagates automatically from `inputs`: public only when every input
    /// is verified public; confidential otherwise. Missing inputs stop adoption.
    pub fn record_derived(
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
        self.stage_derived(namespace, owners, bytes, inputs)
    }

    fn stage_derived(
        &mut self,
        namespace: &str,
        owners: BTreeSet<String>,
        bytes: &[u8],
        mut inputs: Vec<SnapshotRef>,
    ) -> Result<SnapshotRef> {
        let owners: Option<BTreeSet<_>> = owners
            .into_iter()
            .map(|id| self.get(&id).map(|knowledge| knowledge.id.clone()))
            .collect();
        let Some(owners) = owners.filter(|owners| {
            crate::format::document::valid_id(namespace) && !owners.is_empty() && !inputs.is_empty()
        }) else {
            return Err(Error::Invalid(
                "a derived record requires a namespace, owners and inputs".into(),
            ));
        };
        let mut seen = std::collections::HashSet::new();
        inputs.retain(|input| seen.insert(*input));
        let storage = if inputs
            .iter()
            .all(|input| input.storage == Some(SnapshotStorage::Plain))
        {
            SnapshotStorage::Plain
        } else {
            SnapshotStorage::Encrypted
        };
        let snapshot = self.ws.store().scoped(storage.into()).put_bytes(bytes)?;
        let object = SnapshotRef {
            snapshot,
            storage: Some(storage),
        };
        self.derived.push(DerivedEntry {
            namespace: namespace.into(),
            owners,
            object,
            inputs,
        });
        Ok(object)
    }
}

pub(crate) fn transact<T>(
    layout: &Layout,
    now: Timestamp,
    action: impl FnOnce(&mut RecordTransaction<'_>) -> Result<T>,
) -> Result<T> {
    let _lock = layout.lock()?;
    let layout = &layout.writable()?;
    layout.journal().recover()?;
    let ws = Workspace::discover(layout, true)?;
    let mut record = RecordTransaction {
        layout,
        ws: &ws,
        files: BTreeMap::new(),
        derived: Vec::new(),
        retentions: BTreeMap::new(),
    };
    let value = action(&mut record)?;
    let mut tx = layout.journal().begin("derived")?;
    if !record.retentions.is_empty() {
        let mut retentions = load_retentions(layout)?;
        for ((namespace, owner), inputs) in record.retentions {
            let by_owner = retentions.entry(namespace).or_default();
            if inputs.is_empty() {
                by_owner.remove(&owner);
            } else {
                by_owner.insert(owner, inputs);
            }
        }
        retentions.retain(|_, by_owner| !by_owner.is_empty());
        let bytes = serde_json::to_vec(&retentions).map_err(|e| Error::Invalid(e.to_string()))?;
        tx.stage_index(&layout.index(), "retentions", "all", Some(&bytes))?;
    }
    if !record.derived.is_empty() {
        let mut index = load(layout)?;
        let mut owners = BTreeSet::new();
        for entry in record.derived {
            if !index.contains(&entry) {
                owners.extend(entry.owners.iter().cloned());
                index.push(entry);
            }
        }
        if !owners.is_empty() {
            let bytes = serde_json::to_vec(&index).map_err(|e| Error::Invalid(e.to_string()))?;
            tx.stage_index(&layout.index(), "derived", "all", Some(&bytes))?;
            let old = index_path(layout);
            if old.exists() {
                tx.stage_delete(&old);
            }
            let staged = layout.staging(&mut tx)?;
            let mut work = crate::history::Worktree::open(&staged)?;
            let mut locks = crate::adoption::AdoptedSubjects::load(layout)?;
            // Record new derived definitions together with the templates and inputs that
            // rendered them, so their identities are adopted in the same transaction.
            let mut sources: Vec<_> = owners.iter().cloned().collect();
            while let Some(id) = sources.pop() {
                if let Some(origin) = ws.get(&id).and_then(|p| p.derivation()) {
                    owners.insert(origin.template.clone());
                    if owners.insert(origin.input.clone()) {
                        sources.push(origin.input.clone());
                    }
                }
            }
            let skip = ws
                .knowledge()
                .iter()
                .map(|p| p.id.clone())
                .chain(ws.templates().iter().map(|t| t.id.clone()))
                .chain(work.current_heads().into_keys())
                .filter(|id| !owners.contains(id))
                .collect();
            work.stage_edits(&ws, now, &skip, &index, &mut locks, &mut tx)?;
        }
    }
    for (path, bytes) in record.files {
        tx.stage_bytes(&path, &bytes)?;
    }
    tx.commit()?;
    Ok(value)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::collections::BTreeSet;
    use std::fs;

    use crate::format::RefVersion;
    use crate::state::SnapshotStorage;
    use crate::{Error, PinOptions, Project};

    #[test]
    fn stage_file_rejects_outside_reserved_and_existing_evidence_paths() {
        let outside = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut project = Project::init(root).unwrap();
        fs::write(root.join("note.md"), "Claim text.\n").unwrap();
        fs::write(
            root.join("note.md.evid"),
            format!(
                "\"$schema\" = \"{}\"\nid = 'note'\n",
                crate::format::EVID_SCHEMA_URL
            ),
        )
        .unwrap();
        fs::create_dir_all(root.join(".git")).unwrap();

        project
            .record(|tx| {
                // Outside worktree
                assert!(matches!(
                    tx.stage_file(&outside.path().join("escape.txt"), b"x".to_vec()),
                    Err(Error::Invalid(_))
                ));
                // Inside .evidence
                assert!(matches!(
                    tx.stage_file(&root.join(".evidence/leak.txt"), b"x".to_vec()),
                    Err(Error::Invalid(_))
                ));
                // Inside .git
                assert!(matches!(
                    tx.stage_file(&root.join(".git/hook"), b"x".to_vec()),
                    Err(Error::Invalid(_))
                ));
                // Clobbering subject or definition
                assert!(matches!(
                    tx.stage_file(&root.join("note.md"), b"x".to_vec()),
                    Err(Error::Invalid(_))
                ));
                assert!(matches!(
                    tx.stage_file(&root.join("note.md.evid"), b"x".to_vec()),
                    Err(Error::Invalid(_))
                ));
                // Valid companion file inside worktree succeeds
                tx.stage_file(&root.join("note.sidecar"), b"{}".to_vec())?;
                Ok(())
            })
            .unwrap();
        assert_eq!(fs::read(root.join("note.sidecar")).unwrap(), b"{}");
    }

    #[test]
    fn record_derived_propagates_confidentiality_and_validates_inputs() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut project = Project::init(root).unwrap();
        fs::write(root.join("pub.md"), "Public line.\n").unwrap();
        fs::write(
            root.join("pub.md.evid"),
            format!(
                "\"$schema\" = \"{}\"\nid = 'pub'\nvisibility = \"public\"\n",
                crate::format::EVID_SCHEMA_URL
            ),
        )
        .unwrap();
        fs::write(root.join("priv.md"), "Secret line.\n").unwrap();
        fs::write(
            root.join("priv.md.evid"),
            format!(
                "\"$schema\" = \"{}\"\nid = 'priv'\nvisibility = \"confidential\"\n",
                crate::format::EVID_SCHEMA_URL
            ),
        )
        .unwrap();
        project
            .pin(&PinOptions {
                targets: vec!["pub".into(), "priv".into()],
                ..PinOptions::default()
            })
            .unwrap();

        let pub_owner = BTreeSet::from(["pub".to_owned()]);
        let priv_owner = BTreeSet::from(["priv".to_owned()]);

        // Validation errors: invalid namespace, empty owners, unknown owner, empty inputs
        let pub_snap = project
            .record(|tx| {
                let (span, _) = tx.select_span("pub", RefVersion::Current, None, None)?;
                let snap = span.version();
                assert!(matches!(
                    tx.record_derived("Bad Namespace", pub_owner.clone(), b"{}", vec![snap]),
                    Err(Error::Invalid(_))
                ));
                assert!(matches!(
                    tx.record_derived("derived", BTreeSet::new(), b"{}", vec![snap]),
                    Err(Error::Invalid(_))
                ));
                assert!(matches!(
                    tx.record_derived(
                        "derived",
                        BTreeSet::from(["ghost".to_owned()]),
                        b"{}",
                        vec![snap],
                    ),
                    Err(Error::Invalid(_))
                ));
                assert!(matches!(
                    tx.record_derived("derived", pub_owner.clone(), b"{}", vec![]),
                    Err(Error::Invalid(_))
                ));
                // Missing input snapshot produces Error::Conflict
                let mut bogus = snap;
                bogus.snapshot = evidence_ledger::objects::ObjectId::of(b"never-stored");
                assert!(matches!(
                    tx.record_derived("derived", pub_owner.clone(), b"{}", vec![bogus]),
                    Err(Error::Conflict(_))
                ));
                Ok(snap)
            })
            .unwrap();

        // All-plain input => public derived record
        let stored_pub = project
            .record(|tx| {
                tx.record_derived(
                    "derived-pub",
                    pub_owner.clone(),
                    br#"{"ok":true}"#,
                    vec![pub_snap],
                )
            })
            .unwrap();
        assert_eq!(stored_pub.storage, Some(SnapshotStorage::Plain));

        // Confidential input => forced encrypted derived record
        let stored_priv = project
            .record(|tx| {
                let (span, _) = tx.select_span("priv", RefVersion::Current, None, None)?;
                tx.record_derived(
                    "derived-priv",
                    priv_owner.clone(),
                    br#"{"secret":true}"#,
                    vec![pub_snap, span.version()],
                )
            })
            .unwrap();
        assert_eq!(stored_priv.storage, Some(SnapshotStorage::Encrypted));

        // Unknown input storage (None) => forced encrypted derived record
        let mut unknown_input = pub_snap;
        unknown_input.storage = None;
        let stored_unknown = project
            .record(|tx| {
                tx.record_derived(
                    "derived-unk",
                    pub_owner.clone(),
                    br#"{"unknown":true}"#,
                    vec![unknown_input],
                )
            })
            .unwrap();
        assert_eq!(stored_unknown.storage, Some(SnapshotStorage::Encrypted));

        assert_eq!(
            project.derived_records("pub", "derived-pub").unwrap()[0].bytes,
            br#"{"ok":true}"#
        );
        assert_eq!(
            project.derived_records("priv", "derived-priv").unwrap()[0].bytes,
            br#"{"secret":true}"#
        );
    }
}
