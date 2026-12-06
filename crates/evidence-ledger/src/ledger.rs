use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::marker::PhantomData;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::fs::{read_bounded, write_once};
use crate::objects::split_path;
use crate::storage::{FactStorage, FsFactStorage, MemoryFactStorage, MemoryLocalState};
use crate::{
    Error, MAX_RECORD, ObjectId, Record, Result, SharedObjects, canonical_json, decode_record,
    encode_record, valid_name,
};

const AUTHORED: &str = "_authored";

/// Immutable starting point for a branch line. The address commits to all three fields.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BranchManifest {
    /// Display name fixed at creation.
    pub name: String,
    /// Random creation nonce to distinguish independent branches.
    pub nonce: ObjectId,
    /// Starting version for each identifier.
    pub seed: BTreeMap<String, ObjectId>,
}

impl BranchManifest {
    /// Creates a new branch manifest with a cryptographically random creation nonce.
    pub fn new(name: impl Into<String>, seed: BTreeMap<String, ObjectId>) -> Result<Self> {
        Self::new_with(name, seed, &mut crate::entropy::OsEntropy)
    }

    /// Creates a new branch manifest using an injected [`crate::Entropy`] source.
    pub fn new_with(
        name: impl Into<String>,
        seed: BTreeMap<String, ObjectId>,
        entropy: &mut dyn crate::Entropy,
    ) -> Result<Self> {
        let mut nonce = [0u8; 32];
        entropy.fill(&mut nonce)?;
        Ok(Self {
            name: name.into(),
            nonce: ObjectId::of(&nonce),
            seed,
        })
    }

    fn bytes(&self) -> Result<Vec<u8>> {
        if !valid_name(&self.name)
            || self.name == crate::MAIN
            || self
                .seed
                .keys()
                .any(|id| !crate::record::valid_record_id(id))
        {
            return Err(Error::Invalid("invalid branch manifest".into()));
        }
        let value = serde_json::to_value((1, &self.name, self.nonce, &self.seed))
            .map_err(crate::record::invalid_json)?;
        let bytes = canonical_json(&value)?;
        if bytes.len() > MAX_RECORD {
            return Err(Error::Invalid("invalid branch manifest".into()));
        }
        Ok(bytes)
    }

    /// Permanent line identity.
    pub fn line(&self) -> Result<ObjectId> {
        Ok(ObjectId::of(&self.bytes()?))
    }
}

/// The store for immutable records and shared objects, backed by replaceable storage ports.
#[derive(Debug, Clone)]
pub struct Ledger<R> {
    root: PathBuf,
    facts: Arc<dyn FactStorage>,
    pub(crate) memory_meta: Option<Arc<MemoryLocalState>>,
    record: PhantomData<fn() -> R>,
    objects: Option<SharedObjects>,
    journal: Option<crate::journal::Journal>,
}

impl<R: Record> Ledger<R> {
    /// Uses a filesystem ledger directory directly. Opening the handle performs no I/O.
    pub fn at(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        let facts: Arc<dyn FactStorage> = Arc::new(FsFactStorage::at(&root));
        Self {
            root,
            facts,
            memory_meta: None,
            record: PhantomData,
            objects: None,
            journal: None,
        }
    }

    /// Creates a pure in-memory ledger backed by [`MemoryFactStorage`] and in-memory [`SharedObjects`].
    pub fn in_memory() -> Self {
        Self::with_backends(
            Arc::new(MemoryFactStorage::new()),
            SharedObjects::in_memory().with_reserved_names(R::RESERVED_NAMES),
        )
    }

    /// Creates a port-backed ledger using explicit [`FactStorage`] and [`SharedObjects`] backends
    /// without touching the filesystem. Ideal for embedded runtimes and deterministic simulation.
    pub fn with_backends(facts: Arc<dyn FactStorage>, objects: SharedObjects) -> Self {
        Self {
            root: PathBuf::from(":memory:"),
            facts,
            memory_meta: Some(Arc::new(MemoryLocalState::default())),
            record: PhantomData,
            objects: Some(objects.with_reserved_names(R::RESERVED_NAMES)),
            journal: None,
        }
    }

    /// Replaces the immutable fact storage backend and routes writes and local metadata
    /// through the injected port instead of touching local filesystem paths.
    #[must_use]
    pub fn with_storage(mut self, facts: Arc<dyn FactStorage>) -> Self {
        self.facts = facts;
        if self.memory_meta.is_none() {
            self.memory_meta = Some(Arc::new(MemoryLocalState::default()));
        }
        self
    }

    /// Reports whether this ledger operates purely through injected storage ports without local disk metadata.
    pub fn is_in_memory(&self) -> bool {
        self.memory_meta.is_some()
    }

    /// Chooses the physical object store used by this participant.
    #[must_use]
    pub fn with_objects(mut self, objects: SharedObjects) -> Self {
        self.objects = Some(objects);
        self
    }

    /// Associates this ledger with the repository's single consistency boundary (lock & journal).
    #[must_use]
    pub fn with_journal(mut self, journal: crate::journal::Journal) -> Self {
        self.journal = Some(journal);
        self
    }

    /// The single lock/journal coordinating this ledger.
    pub fn coordination_journal(&self) -> crate::journal::Journal {
        self.journal
            .clone()
            .unwrap_or_else(|| crate::journal::Journal::at(self.local_dir()))
    }

    /// Guards a protocol request against reading an in-progress or interrupted adoption.
    pub fn read_scope(&self) -> Result<Option<crate::journal::ReadLock>> {
        if self.is_in_memory() {
            return Ok(None);
        }
        let guard = self
            .journal
            .as_ref()
            .map(crate::journal::Journal::read_lock)
            .transpose()?;
        if guard.as_ref().is_some_and(|guard| guard.pending() != 0) {
            return Err(Error::Invalid("worktree recovery is pending".into()));
        }
        Ok(guard)
    }

    /// Prepares the record store for an empty participant.
    pub fn initialize(&self) -> Result<()> {
        self.facts.initialize()
    }

    /// Path of the ledger directory.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Directory for mutable state local to this participant.
    pub(crate) fn local_dir(&self) -> PathBuf {
        self.root.join("local")
    }

    fn record_path(&self, id: ObjectId) -> PathBuf {
        split_path(&self.root.join("records"), &id)
    }

    /// Reads a record by address and verifies its encoding.
    pub fn record(&self, id: ObjectId) -> Result<Option<R>> {
        self.facts
            .read_record(id)?
            .map(|bytes| decode_record(id, &bytes))
            .transpose()
    }

    /// Records a version after checking its identity and causal links.
    pub fn save(&self, record: &R) -> Result<ObjectId> {
        let bytes = encode_record(record)?;
        let id = ObjectId::of(&bytes);
        let history = self.parents_of(record)?;
        self.persist(id, &bytes, record, &history)?;
        Ok(id)
    }

    pub(crate) fn parents_of(&self, record: &R) -> Result<History<R>> {
        let mut history = History::new();
        let links = record.links();
        if links.ancestor.is_some() {
            self.load_with_parents(links.parents.iter().copied(), &mut history)?;
        } else {
            for &parent in links.parents {
                if let Some(record) = self.record(parent)? {
                    history.records.insert(parent, record);
                }
            }
        }
        Ok(history)
    }

    /// Appends an authored version to the local store and its loaded history.
    pub fn author(&self, history: &mut History<R>, record: R) -> Result<ObjectId> {
        let id = self.append(history, record)?;
        self.mark(AUTHORED, id)?;
        Ok(id)
    }

    /// Publishes an authored record after the worktree changes in this transaction.
    pub fn stage_authored(
        &self,
        history: &History<R>,
        record: &R,
        tx: &mut crate::journal::Transaction,
    ) -> Result<ObjectId> {
        if self.is_in_memory() {
            return Err(Error::Invalid(
                "filesystem journal staging is unavailable on a port-backed ledger".into(),
            ));
        }
        self.check_source(history)?;
        let bytes = encode_record(record)?;
        let id = ObjectId::of(&bytes);
        history.validate_edges(id, record)?;
        self.stage_catalog(history, record, id, tx)?;
        tx.stage_final_bytes(&self.receipt(AUTHORED, id), b"")?;
        if self.record(id)?.is_none() {
            tx.stage_final_bytes(&self.record_path(id), &bytes)?;
        }
        Ok(id)
    }

    /// Commits a record and advances the caller's loaded history after success.
    pub fn author_in(
        &self,
        history: &mut History<R>,
        record: R,
        journal: &crate::journal::Journal,
    ) -> Result<ObjectId> {
        let mut tx = journal.begin("record")?;
        let id = self.stage_authored(history, &record, &mut tx)?;
        tx.commit()?;
        history.records.insert(id, record);
        Ok(id)
    }

    /// Receives the verified object closure and immutable record. A partial replica may lack parts.
    ///
    /// Runs full admission validation (`Record::validate`) before persisting so malformed public
    /// records can never poison the ledger.
    pub fn receive(
        &self,
        record: &R,
        get: impl FnMut(crate::Part) -> Result<Option<Vec<u8>>>,
    ) -> Result<(bool, bool)> {
        let bytes = encode_record(record)?;
        let id = ObjectId::of(&bytes);
        let history = self.parents_of(record)?;
        history.validate_edges(id, record)?;
        let complete = self.object_store().copy_from(record.objects(), get)?;
        Ok((self.persist(id, &bytes, record, &history)?, complete))
    }

    /// Commits a pre-validated record and pre-staged object parts under the single repository lock.
    /// Used by network transports so slow socket I/O happens entirely outside the repository lock.
    pub fn commit_received_parts(
        &self,
        record: &R,
        parts: &[(crate::Part, Vec<u8>)],
    ) -> Result<(bool, bool)> {
        let bytes = encode_record(record)?;
        let id = ObjectId::of(&bytes);
        if self.is_in_memory() {
            let history = self.parents_of(record)?;
            history.validate_edges(id, record)?;
            let objects = self.object_store();
            for (part, data) in parts {
                objects.write(*part, data)?;
            }
            let complete = objects.copy_from(record.objects(), |_| Ok(None))?;
            let added = self.facts.write_record(id, &bytes)?;
            return Ok((added, complete));
        }
        let journal = self.coordination_journal();
        let _guard = journal.lock()?;
        journal.recover()?;
        let history = self.parents_of(record)?;
        history.validate_edges(id, record)?;
        let mut tx = journal.begin("receive")?;
        let objects = tx.objects(&self.object_store())?;
        for (part, data) in parts {
            objects.write(*part, data)?;
        }
        let complete = objects.copy_from(record.objects(), |_| Ok(None))?;
        let added = self.facts.read_record(id)?.is_none();
        if added {
            tx.stage_final_bytes(&self.record_path(id), &bytes)?;
        }
        self.stage_catalog(&history, record, id, &mut tx)?;
        tx.commit()?;
        Ok((added, complete))
    }

    /// Records a peer's validated inventory and its source receipts.
    pub fn stage_import(
        &self,
        history: &mut History<R>,
        source: &str,
        mut incoming: History<R>,
        tx: &mut crate::journal::Transaction,
    ) -> Result<usize> {
        if self.is_in_memory() {
            return Err(Error::Invalid(
                "filesystem journal staging is unavailable on a port-backed ledger".into(),
            ));
        }
        if !valid_name(source) {
            return Err(Error::Invalid(format!("invalid peer name {source}")));
        }
        self.check_source(history)?;
        incoming.validate()?;
        let mut count = 0;
        for id in incoming.parent_first() {
            if !history.contains_key(&id)
                && let Some(record) = incoming.records.remove(&id)
            {
                let bytes = encode_record(&record)?;
                if ObjectId::of(&bytes) != id {
                    return Err(Error::Invalid("invalid received record identity".into()));
                }
                history.validate_edges(id, &record)?;
                self.stage_catalog(history, &record, id, tx)?;
                if self.record(id)?.is_none() {
                    tx.stage_final_bytes(&self.record_path(id), &bytes)?;
                    count += 1;
                }
                history.records.insert(id, record);
            }
            let receipt = self.receipt(source, id);
            if read_bounded(&receipt, 0)?.is_none() {
                tx.stage_final_bytes(&receipt, b"")?;
            }
        }
        for manifest in incoming.manifests.into_values() {
            let bytes = manifest.bytes()?;
            self.validate_manifest_present_seeds(history, &manifest)?;
            let id = ObjectId::of(&bytes);
            if !history.manifests.contains_key(&id) {
                tx.stage_final_bytes(&split_path(&self.root.join("branches"), &id), &bytes)?;
            }
            history.remember_branch(manifest)?;
        }
        Ok(count)
    }

    /// Imports a peer's validated inventory directly through the ledger's storage ports
    /// (without requiring a filesystem journal transaction).
    pub fn import_history(
        &self,
        history: &mut History<R>,
        source: &str,
        mut incoming: History<R>,
    ) -> Result<usize> {
        if !valid_name(source) {
            return Err(Error::Invalid(format!("invalid peer name {source}")));
        }
        self.check_source(history)?;
        incoming.validate()?;
        let mut count = 0;
        for id in incoming.parent_first() {
            if !history.contains_key(&id)
                && let Some(record) = incoming.records.remove(&id)
            {
                let bytes = encode_record(&record)?;
                if ObjectId::of(&bytes) != id {
                    return Err(Error::Invalid("invalid received record identity".into()));
                }
                history.validate_edges(id, &record)?;
                if self.persist(id, &bytes, &record, history)? {
                    count += 1;
                }
                history.records.insert(id, record);
            }
            self.mark(source, id)?;
        }
        for manifest in incoming.manifests.into_values() {
            let bytes = manifest.bytes()?;
            self.validate_manifest_present_seeds(history, &manifest)?;
            let id = ObjectId::of(&bytes);
            if !history.manifests.contains_key(&id) {
                self.facts.write_branch(id, &bytes)?;
            }
            history.remember_branch(manifest)?;
        }
        Ok(count)
    }

    /// A detached inventory of records previously accepted from this peer.
    pub fn received(&self, history: &History<R>, source: &str) -> Result<History<R>> {
        self.check_source(history)?;
        Ok(History {
            source: None,
            manifests: history.manifests.clone(),
            records: history
                .iter()
                .filter(|(id, _)| self.has_receipt(source, **id))
                .map(|(&id, r)| (id, r.clone()))
                .collect(),
        })
    }

    pub(crate) fn append(&self, history: &mut History<R>, record: R) -> Result<ObjectId> {
        self.check_source(history)?;
        let bytes = encode_record(&record)?;
        let id = ObjectId::of(&bytes);
        self.persist(id, &bytes, &record, history)?;
        history.records.insert(id, record);
        Ok(id)
    }

    pub(crate) fn check_source(&self, history: &History<R>) -> Result<()> {
        if history.source.as_deref() == Some(&self.root) {
            Ok(())
        } else {
            Err(Error::Invalid(
                "history was not loaded from this ledger".into(),
            ))
        }
    }

    pub(crate) fn persist(
        &self,
        id: ObjectId,
        bytes: &[u8],
        record: &R,
        history: &History<R>,
    ) -> Result<bool> {
        history.validate_edges(id, record)?;
        if self.is_in_memory() {
            return self.facts.write_record(id, bytes);
        }
        let journal = self.coordination_journal();
        let _guard = journal.lock()?;
        journal.recover()?;
        let mut tx = journal.begin("receive")?;
        let added = self.facts.read_record(id)?.is_none();
        if added {
            tx.stage_final_bytes(&self.record_path(id), bytes)?;
        }
        self.stage_catalog(history, record, id, &mut tx)?;
        tx.commit()?;
        Ok(added)
    }

    fn catalog(&self) -> crate::index::Index {
        crate::index::Index::at(self.local_dir().join("catalog.sqlite"))
    }

    /// Number of locally indexed revisions, without opening their payloads.
    ///
    /// Falls back to scanning `FactStorage` whenever the rebuildable `catalog.sqlite` projection
    /// is absent or behind `FactStorage` (e.g., after a fresh Git clone, deletion + write, or
    /// `git pull` adding physical record files).
    pub fn indexed_count(&self) -> Result<i64> {
        if self.is_in_memory() {
            return Ok(i64::try_from(self.facts.list_records()?.len()).unwrap_or(i64::MAX));
        }
        let indexed = self.catalog().count("indexed")?;
        let physical = self.facts.list_records()?.len();
        if usize::try_from(indexed).ok() != Some(physical) {
            return Ok(i64::try_from(physical).unwrap_or(i64::MAX));
        }
        Ok(indexed)
    }

    fn stage_catalog(
        &self,
        history: &History<R>,
        record: &R,
        hash: ObjectId,
        tx: &mut crate::journal::Transaction,
    ) -> Result<()> {
        let index = self.catalog();
        // Re-importing an ancestor must never promote it back to a tip.
        if index.get("indexed", &hash.to_hex())?.is_some() {
            return Ok(());
        }
        let links = record.links();
        let table = format!("tips/{}", links.line);
        let key = |hash: ObjectId| format!("{}\0{hash}", links.id);
        for &parent in links.parents {
            if history
                .get(&parent)
                .is_some_and(|r| r.links().line == links.line)
            {
                tx.stage_index(&index, &table, &key(parent), None)?;
            }
        }
        tx.stage_index(&index, &table, &key(hash), Some(hash.as_bytes()))?;
        tx.stage_index(&index, "indexed", &hash.to_hex(), Some(b""))?;
        Ok(())
    }

    fn physical_roots(&self, line: &str, subject: Option<&str>) -> Result<BTreeSet<ObjectId>> {
        let mut roots = BTreeSet::new();
        if let Some(id) = subject {
            if let Some(hash) = self.accepted_head(line, id)? {
                roots.insert(hash);
            }
        } else {
            roots.extend(self.accepted_heads(line)?.into_values());
        }
        let mut history = self.history()?;
        self.load_with_parents(self.facts.list_records()?, &mut history)?;
        for (stream_id, heads) in history.heads(line, |_| true) {
            if subject.is_none_or(|id| id == stream_id) {
                roots.extend(heads);
            }
        }
        Ok(roots)
    }

    fn inventory_roots(&self, line: &str, subject: Option<&str>) -> Result<BTreeSet<ObjectId>> {
        if self.is_in_memory() {
            return self.physical_roots(line, subject);
        }
        let index = self.catalog();
        let indexed = index.count("indexed")?;
        let physical = self.facts.list_records()?.len();
        if usize::try_from(indexed).ok() != Some(physical) {
            return self.physical_roots(line, subject);
        }
        let mut roots = BTreeSet::new();
        let table = format!("tips/{line}");
        let entries = if let Some(id) = subject {
            if let Some(hash) = self.accepted_head(line, id)? {
                roots.insert(hash);
            }
            index.prefix(&table, &format!("{id}\0"))?
        } else {
            roots.extend(self.accepted_heads(line)?.into_values());
            index.entries(&table)?
        };
        for (key, _) in entries {
            let (_, hash) = key
                .rsplit_once('\0')
                .ok_or_else(|| Error::Invalid("invalid revision index".into()))?;
            roots.insert(
                hash.parse()
                    .map_err(|_| Error::Invalid("invalid indexed revision".into()))?,
            );
        }
        Ok(roots)
    }

    fn history(&self) -> Result<History<R>> {
        Ok(History {
            source: Some(self.root.clone()),
            manifests: self.manifests()?,
            records: BTreeMap::new(),
        })
    }

    /// Loads just the history of one identifier, across its branch lines.
    pub fn records_for(&self, subject: &str) -> Result<History<R>> {
        self.indexed_history(Some(subject))
    }

    /// Loads indexed branch tips and reconciles any immutable facts present in the fact store
    /// (for example after a Git clone or when the local SQLite projection index was deleted).
    pub fn records(&self) -> Result<History<R>> {
        let mut history = self.indexed_history(None)?;
        let physical = self.facts.list_records()?;
        if physical.len() > history.len() || physical.iter().any(|id| !history.contains_key(id)) {
            self.load_with_parents(physical, &mut history)?;
        }
        Ok(history)
    }

    fn lines(&self, history: &History<R>) -> Result<BTreeSet<String>> {
        let mut lines: BTreeSet<_> = history.manifests.keys().map(ToString::to_string).collect();
        if !self.is_in_memory() {
            lines.extend(
                self.catalog()
                    .namespaces()?
                    .into_iter()
                    .filter_map(|s| s.strip_prefix("tips/").map(str::to_owned)),
            );
        }
        lines.insert(crate::MAIN.into());
        Ok(lines)
    }

    /// Identifies the immutable graph reachable from this participant's facts.
    ///
    /// Computed purely from immutable `FactStorage` entries (branch manifests and records)
    /// with explicit domain separation and element-count prefixes, so it is invariant to the
    /// presence or absence of the rebuildable `catalog.sqlite` projection.
    pub fn inventory_id(&self) -> Result<ObjectId> {
        let manifests: BTreeSet<ObjectId> = self.facts.list_branches()?.into_iter().collect();
        let records: BTreeSet<ObjectId> = self.facts.list_records()?.into_iter().collect();
        let mut digest = crate::objects::Hasher::new();
        digest.update(b"EVINV01\0");
        digest.update(b"manifests\0");
        digest.update(&(manifests.len() as u64).to_be_bytes());
        for id in manifests {
            digest.update(id.as_bytes());
        }
        digest.update(b"records\0");
        digest.update(&(records.len() as u64).to_be_bytes());
        for id in records {
            digest.update(id.as_bytes());
        }
        Ok(digest.finish())
    }

    fn indexed_history(&self, subject: Option<&str>) -> Result<History<R>> {
        let mut history = self.history()?;
        if self.is_in_memory() {
            let ids = self.facts.list_records()?;
            self.load_with_parents(ids, &mut history)?;
            if let Some(id) = subject {
                history.records.retain(|_, r| r.links().id == id);
            }
            return Ok(history);
        }
        let lines = self.lines(&history)?;
        for line in lines {
            self.load_with_parents(self.inventory_roots(&line, subject)?, &mut history)?;
        }
        if let Some(id) = subject {
            let index = self.catalog();
            let physical = self.facts.list_records()?;
            let mut missing = Vec::new();
            for hash in physical {
                if !history.contains_key(&hash)
                    && index.get("indexed", &hash.to_hex())?.is_none()
                    && let Some(rec) = self.record(hash)?
                    && rec.links().id == id
                {
                    missing.push(hash);
                }
            }
            if !missing.is_empty() {
                self.load_with_parents(missing, &mut history)?;
            }
        }
        Ok(history)
    }

    /// Opens the active tips. Only diverged subjects need their earlier versions for merging.
    pub fn frontier(&self, line: &str) -> Result<History<R>> {
        self.worktree_frontier(line, [], |_| true)
    }

    /// Includes the worktree's applied versions and walks behind tips hidden by upstream policy.
    pub fn worktree_frontier(
        &self,
        line: &str,
        applied: impl IntoIterator<Item = ObjectId>,
        visible: impl Fn(ObjectId) -> bool,
    ) -> Result<History<R>> {
        let mut history = self.history()?;
        let mut roots = self.inventory_roots(line, None)?;
        roots.extend(applied);
        if let Ok(branch) = line.parse::<ObjectId>()
            && let Some(manifest) = history.manifests.get(&branch)
        {
            for (stream_id, &hash) in &manifest.seed {
                if let Some(rec) = self.record(hash)?
                    && rec.links().id == stream_id
                {
                    roots.insert(hash);
                }
            }
        }
        let mut tips = BTreeMap::<String, Vec<ObjectId>>::new();
        for hash in roots {
            let record = self
                .record(hash)?
                .ok_or_else(|| Error::Invalid(format!("missing indexed record {hash}")))?;
            tips.entry(record.links().id.to_owned())
                .or_default()
                .push(hash);
            history.remember(hash, record);
        }
        let parents: Vec<_> = tips
            .values()
            .filter(|v| v.len() > 1 || history[&v[0]].links().parents.len() > 1 || !visible(v[0]))
            .flatten()
            .flat_map(|hash| history[hash].links().parents.iter().copied())
            .collect();
        self.load_with_parents(parents, &mut history)?;
        Ok(history)
    }

    /// Audits every physical record and branch manifest, including objects outside indexed heads.
    pub fn verify_records(&self) -> Result<History<R>> {
        let mut history = self.history()?;
        self.load_with_parents(self.facts.list_records()?, &mut history)?;
        history.validate_manifests()?;
        Ok(history)
    }

    /// Stages branch creation in the transaction after verifying causal closure of its seed links.
    pub fn stage_manifest(
        &self,
        manifest: &BranchManifest,
        tx: &mut crate::journal::Transaction,
    ) -> Result<()> {
        if self.is_in_memory() {
            return Err(Error::Invalid(
                "filesystem journal staging is unavailable on a port-backed ledger".into(),
            ));
        }
        self.validate_manifest_seed_closed(manifest)?;
        let bytes = manifest.bytes()?;
        tx.stage_final_bytes(
            &split_path(&self.root.join("branches"), &ObjectId::of(&bytes)),
            &bytes,
        )
    }

    /// Persists a branch creation manifest by its canonical address after verifying causal closure
    /// of every seed link (each seeded record must already exist locally and belong to its named
    /// stream, preventing arrival-order seed poisoning).
    pub fn save_manifest(&self, manifest: &BranchManifest) -> Result<()> {
        self.validate_manifest_seed_closed(manifest)?;
        let bytes = manifest.bytes()?;
        self.facts.write_branch(ObjectId::of(&bytes), &bytes)?;
        Ok(())
    }

    fn validate_manifest_present_seeds(
        &self,
        history: &History<R>,
        manifest: &BranchManifest,
    ) -> Result<()> {
        for (stream_id, &hash) in &manifest.seed {
            if !crate::record::valid_record_id(stream_id) {
                return Err(Error::Invalid("invalid branch seed".into()));
            }
            let existing = match history.get(&hash) {
                Some(record) => Some(std::borrow::Cow::Borrowed(record)),
                None => self.record(hash)?.map(std::borrow::Cow::Owned),
            };
            if let Some(record) = existing
                && record.links().id != stream_id
            {
                return Err(Error::Invalid("invalid branch seed".into()));
            }
        }
        Ok(())
    }

    fn validate_manifest_seed_closed(&self, manifest: &BranchManifest) -> Result<()> {
        for (stream_id, &hash) in &manifest.seed {
            if !crate::record::valid_record_id(stream_id) {
                return Err(Error::Invalid("invalid branch seed".into()));
            }
            let Some(record) = self.record(hash)? else {
                return Err(Error::Invalid(format!(
                    "missing branch seed {hash} for `{stream_id}`"
                )));
            };
            if record.links().id != stream_id {
                return Err(Error::Invalid("invalid branch seed".into()));
            }
        }
        Ok(())
    }

    fn manifests(&self) -> Result<BTreeMap<ObjectId, BranchManifest>> {
        let mut result = BTreeMap::new();
        for id in self.facts.list_branches()? {
            let bytes = self
                .facts
                .read_branch(id)?
                .ok_or_else(|| Error::Invalid("missing branch manifest".into()))?;
            let (version, name, nonce, seed): (u8, _, _, _) =
                serde_json::from_slice(&bytes).map_err(crate::record::invalid_json)?;
            let manifest = BranchManifest { name, nonce, seed };
            if version != 1 || manifest.line()? != id || manifest.bytes()? != bytes {
                return Err(Error::Invalid("invalid branch manifest identity".into()));
            }
            result.insert(id, manifest);
        }
        Ok(result)
    }

    /// Inventory may miss a parent created while a scan is in progress. Follow its address.
    pub(crate) fn load_with_parents(
        &self,
        ids: impl IntoIterator<Item = ObjectId>,
        history: &mut History<R>,
    ) -> Result<()> {
        let mut pending: Vec<_> = ids.into_iter().collect();
        let mut scanned = HashSet::new();
        let mut loaded = BTreeMap::new();
        while let Some(id) = pending.pop() {
            if !history.contains_key(&id)
                && scanned.insert(id)
                && let Some(record) = self.record(id)?
            {
                pending.extend(record.links().parents.iter().copied());
                loaded.insert(id, record);
            }
        }
        history.validate_additions(&loaded)?;
        history.records.extend(loaded);
        Ok(())
    }

    fn receipt(&self, name: &str, id: ObjectId) -> PathBuf {
        split_path(&self.local_dir().join("receipts").join(name), &id)
    }

    pub(crate) fn mark(&self, name: &str, id: ObjectId) -> Result<()> {
        if let Some(meta) = &self.memory_meta {
            meta.mark_receipt(name, id);
            return Ok(());
        }
        let path = self.receipt(name, id);
        // An existing receipt is an empty regular file. A repeated fetch can verify it
        // directly. Publication still handles a concurrent writer through write_once.
        if read_bounded(&path, 0)?.is_none() {
            write_once(&path, b"")?;
        }
        Ok(())
    }

    /// Reports whether the record has a receipt for this participant.
    pub fn has_receipt(&self, name: &str, id: ObjectId) -> bool {
        if !valid_name(name) {
            return false;
        }
        if let Some(meta) = &self.memory_meta {
            return meta.has_receipt(name, id);
        }
        self.receipt(name, id).is_file()
    }

    /// Reports whether the record was authored by this participant.
    pub fn authored(&self, id: ObjectId) -> bool {
        if let Some(meta) = &self.memory_meta {
            return meta.has_receipt(AUTHORED, id);
        }
        self.receipt(AUTHORED, id).is_file()
    }

    /// Shared objects available to peers.
    pub fn object_store(&self) -> SharedObjects {
        self.objects.clone().unwrap_or_else(|| {
            SharedObjects::at(self.root.join("objects")).with_reserved_names(R::RESERVED_NAMES)
        })
    }
}

/// A local view of the immutable record graph, ordered by record ID.
#[derive(Debug, Clone, PartialEq)]
pub struct History<R> {
    pub(crate) source: Option<PathBuf>,
    pub(crate) records: BTreeMap<ObjectId, R>,
    pub(crate) manifests: BTreeMap<ObjectId, BranchManifest>,
}

impl<R> Default for History<R> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R> Deref for History<R> {
    type Target = BTreeMap<ObjectId, R>;

    fn deref(&self) -> &Self::Target {
        &self.records
    }
}

impl<R> History<R> {
    /// Adds a revision whose identity and edges have already been checked by the ledger.
    pub fn remember(&mut self, hash: ObjectId, record: R) {
        self.records.insert(hash, record);
    }

    /// Creation manifests available at this participant.
    pub fn branches(&self) -> &BTreeMap<ObjectId, BranchManifest> {
        &self.manifests
    }

    pub(crate) fn remember_branch(&mut self, manifest: BranchManifest) -> Result<()> {
        self.manifests.insert(manifest.line()?, manifest);
        Ok(())
    }
    /// An empty detached inventory.
    pub fn new() -> Self {
        Self {
            source: None,
            manifests: BTreeMap::new(),
            records: BTreeMap::new(),
        }
    }
}

impl<R: Record> History<R> {
    /// Opens local payloads while preserving the addressed wire representation.
    pub fn open_payloads<E: From<Error>>(
        &mut self,
        mut open: impl FnMut(&R) -> std::result::Result<Option<R>, E>,
    ) -> std::result::Result<(), E> {
        for (hash, record) in &mut self.records {
            if let Some(next) = open(record)? {
                if ObjectId::of(&encode_record(&next)?) != *hash {
                    return Err(Error::Invalid(
                        "unlocked record has a different wire identity".into(),
                    )
                    .into());
                }
                *record = next;
            }
        }
        Ok(())
    }

    /// Builds a detached inventory after checking every address and causal edge.
    pub fn inventory(
        records: BTreeMap<ObjectId, R>,
        manifests: Vec<BranchManifest>,
    ) -> Result<Self> {
        let mut history = Self {
            source: None,
            records,
            manifests: BTreeMap::new(),
        };
        for (id, record) in &history.records {
            if ObjectId::of(&crate::transfer_bytes(record)?) != *id {
                return Err(Error::Invalid("inventory address mismatch".into()));
            }
        }
        for manifest in manifests {
            history.remember_branch(manifest)?;
        }
        history.validate()?;
        Ok(history)
    }

    /// Adds records to a read-only preview. A preview cannot be used to authorize a persistent append.
    pub fn preview(&mut self, additional: Self) {
        self.source = None;
        self.records.extend(additional.records);
        self.manifests.extend(additional.manifests);
    }

    pub(crate) fn validate(&self) -> Result<()> {
        for (&id, record) in self.iter() {
            self.validate_edges(id, record)?;
        }
        self.validate_manifests()?;
        Ok(())
    }

    pub(crate) fn validate_manifests(&self) -> Result<()> {
        for manifest in self.manifests.values() {
            let _ = manifest.bytes()?;
        }
        Ok(())
    }

    /// Returns the verified seed bindings of branch `line` that resolve to present records of
    /// the named stream (arrival-order-invariant and safe for partial replicas).
    #[must_use]
    pub fn effective_seed(&self, line: ObjectId) -> BTreeMap<String, ObjectId> {
        let Some(manifest) = self.manifests.get(&line) else {
            return BTreeMap::new();
        };
        manifest
            .seed
            .iter()
            .filter(|&(stream_id, &hash)| {
                self.get(&hash).is_some_and(|r| r.links().id == stream_id)
            })
            .map(|(stream_id, &hash)| (stream_id.clone(), hash))
            .collect()
    }

    fn validate_additions(&self, additions: &BTreeMap<ObjectId, R>) -> Result<()> {
        for (&id, record) in additions {
            validate_edges(id, record, |id| self.get(id).or_else(|| additions.get(id)))?;
        }
        Ok(())
    }

    pub(crate) fn validate_edges(&self, id: ObjectId, record: &R) -> Result<()> {
        validate_edges(id, record, |id| self.get(id))
    }

    /// Returns the supplied versions and all their causal predecessors.
    pub fn ancestors(&self, seeds: impl IntoIterator<Item = ObjectId>) -> BTreeSet<ObjectId> {
        ancestors(seeds, |id| self.get(id))
    }

    /// Returns a maximal common ancestor, breaking ties by record ID.
    pub fn common_ancestor(&self, parents: &[ObjectId]) -> Option<ObjectId> {
        let (&first, rest) = parents.split_first()?;
        let mut shared = self.ancestors([first]);
        for parent in rest {
            let reachable = self.ancestors([*parent]);
            shared.retain(|id| reachable.contains(id));
        }
        let earlier: BTreeSet<_> = shared
            .iter()
            .filter_map(|id| self.get(id))
            .flat_map(|record| record.links().parents.iter().copied())
            .collect();
        shared
            .difference(&earlier)
            .copied()
            .find(|id| self.contains_key(id))
    }

    /// Lists versions in causal order, with parents before children.
    pub fn parent_first(&self) -> Vec<ObjectId> {
        let mut result = Vec::new();
        let mut seen = HashSet::new();
        for hash in self.keys() {
            let mut stack = vec![(*hash, false)];
            while let Some((id, visited)) = stack.pop() {
                if visited {
                    result.push(id);
                } else if seen.insert(id)
                    && let Some(record) = self.get(&id)
                {
                    stack.push((id, true));
                    stack.extend(
                        record
                            .links()
                            .parents
                            .iter()
                            .rev()
                            .map(|parent| (*parent, false)),
                    );
                }
            }
        }
        result
    }

    /// Expands identifiers to include dependencies mentioned in their records.
    pub fn dependencies(&self, mut ids: BTreeSet<String>) -> BTreeSet<String> {
        let mut by_id = BTreeMap::<&str, BTreeSet<&str>>::new();
        for record in self.values() {
            let links = record.links();
            by_id
                .entry(links.id)
                .or_default()
                .extend(links.dependencies.iter().map(String::as_str));
        }
        let mut work: Vec<_> = ids.iter().cloned().collect();
        while let Some(id) = work.pop() {
            if let Some(deps) = by_id.get(id.as_str()) {
                for dep in deps {
                    if ids.insert((*dep).to_owned()) {
                        work.push((*dep).to_owned());
                    }
                }
            }
        }
        ids
    }

    /// Groups visible versions on a branch line that have no visible descendants on that line.
    pub fn heads(
        &self,
        line: &str,
        visible: impl Fn(ObjectId) -> bool,
    ) -> BTreeMap<String, Vec<ObjectId>> {
        let in_line: BTreeSet<_> = self
            .iter()
            .filter(|(id, record)| record.links().line == line && visible(**id))
            .map(|(&id, _)| id)
            .collect();
        let parents = in_line
            .iter()
            .flat_map(|id| self[id].links().parents.iter().copied());
        let earlier = self.ancestors(parents);
        let mut heads = BTreeMap::<String, Vec<ObjectId>>::new();
        for id in in_line.difference(&earlier) {
            heads
                .entry(self[id].links().id.to_owned())
                .or_default()
                .push(*id);
        }
        heads
    }

    /// Selects a branch or a subset by identifier or path, including dependencies and parents.
    #[must_use]
    pub fn selected_ids(
        &self,
        branch: &str,
        targets: Option<&BTreeSet<String>>,
    ) -> BTreeSet<ObjectId> {
        let ids = targets.map(|targets| {
            let mut selected = targets.clone();
            selected.extend(self.values().filter_map(|record| {
                let links = record.links();
                targets
                    .iter()
                    .any(|target| {
                        links.path == target
                            || record.path_alias() == Some(target.as_str())
                            || Path::new(links.path).starts_with(target)
                    })
                    .then(|| links.id.to_owned())
            }));
            self.dependencies(selected)
        });
        let selected = self.iter().filter_map(|(&id, record)| {
            let links = record.links();
            (links.branch == branch && ids.as_ref().is_none_or(|ids| ids.contains(links.id)))
                .then_some(id)
        });
        let seeds = self
            .manifests
            .values()
            .filter(|m| m.name == branch)
            .flat_map(|m| &m.seed)
            .filter_map(|(name, hash)| {
                (ids.as_ref().is_none_or(|ids| ids.contains(name))
                    && self.get(hash).is_some_and(|r| r.links().id == name))
                .then_some(*hash)
            });
        self.ancestors(selected.chain(seeds))
    }

    /// Selects a portable inventory including the selected branch manifests.
    #[must_use]
    pub fn select(&self, branch: &str, targets: Option<&BTreeSet<String>>) -> Self {
        let manifests: BTreeMap<_, _> = self
            .manifests
            .iter()
            .filter(|(_, m)| m.name == branch)
            .map(|(&id, m)| (id, m.clone()))
            .collect();
        let selected = self.selected_ids(branch, targets);
        Self {
            source: None,
            manifests,
            records: selected
                .into_iter()
                .filter_map(|id| self.get(&id).map(|record| (id, record.clone())))
                .collect(),
        }
    }
}

fn validate_edges<'a, R: Record + 'a>(
    id: ObjectId,
    record: &R,
    get: impl Fn(&ObjectId) -> Option<&'a R>,
) -> Result<()> {
    let links = record.links();
    for parent in links.parents {
        if *parent == id || get(parent).is_none_or(|entry| entry.links().id != links.id) {
            return Err(Error::Invalid(format!(
                "invalid or missing parent {parent} for {}",
                links.id
            )));
        }
    }
    if let Some(ancestor) = links.ancestor
        && (ancestor == id
            || links.parents.is_empty()
            || !links
                .parents
                .iter()
                .all(|parent| ancestors([*parent], &get).contains(&ancestor)))
    {
        return Err(Error::Invalid(format!("invalid merge ancestor {ancestor}")));
    }
    Ok(())
}

fn ancestors<'a, R: Record + 'a>(
    seeds: impl IntoIterator<Item = ObjectId>,
    get: impl Fn(&ObjectId) -> Option<&'a R>,
) -> BTreeSet<ObjectId> {
    let mut stack: Vec<_> = seeds.into_iter().collect();
    let mut seen = BTreeSet::new();
    while let Some(id) = stack.pop() {
        if seen.insert(id)
            && let Some(record) = get(&id)
        {
            stack.extend(record.links().parents);
        }
    }
    seen
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::test_record::TestRecord;

    #[test]
    fn frontier_and_subject_queries_read_only_the_required_records() {
        let dir = tempfile::tempdir().unwrap();
        let store = Ledger::at(dir.path());
        let mut notes = TestRecord::new("notes", "notes.md");
        let first = store.save(&notes).unwrap();
        notes.parents = vec![first];
        let head = store.save(&notes).unwrap();
        let other = store.save(&TestRecord::new("other", "other.md")).unwrap();
        assert_eq!(store.frontier(crate::MAIN).unwrap().len(), 2);
        std::fs::write(store.record_path(first), b"damaged historical record").unwrap();
        // A head query needs no earlier payloads. An explicit history audit detects the damage.
        assert!(store.frontier(crate::MAIN).unwrap().contains_key(&head));
        assert!(store.records_for("notes").is_err());
        assert_eq!(
            store
                .records_for("other")
                .unwrap()
                .keys()
                .copied()
                .collect::<Vec<_>>(),
            [other]
        );
        assert!(store.verify_records().is_err());
    }

    #[test]
    fn loads_parents_missed_by_an_inventory_scan() {
        let dir = tempfile::tempdir().unwrap();
        let store = Ledger::at(dir.path());
        let mut version = TestRecord::new("notes", "notes.md");
        let original = store.save(&version).unwrap();
        version.parents = vec![original];
        let parent = store.save(&version).unwrap();
        version.parents = vec![parent];
        let child = store.save(&version).unwrap();

        let mut records = History::new();
        store.load_with_parents([child], &mut records).unwrap();
        assert_eq!(
            records.keys().copied().collect::<BTreeSet<_>>(),
            BTreeSet::from([original, parent, child])
        );

        std::fs::remove_file(store.record_path(original)).unwrap();
        assert!(
            store
                .load_with_parents([child], &mut History::new())
                .is_err()
        );
    }
}
