use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::marker::PhantomData;
use std::ops::Deref;
use std::path::{Path, PathBuf};

use crate::fs::{read_bounded, write_once};
use crate::objects::{list_at, split_path};
use crate::{
    Error, MAX_RECORD, ObjectId, Record, Result, SharedObjects, decode_record, encode_record,
    valid_name,
};

const AUTHORED: &str = "_authored";

/// The filesystem store for immutable records and the objects served by a peer.
#[derive(Debug, Clone)]
pub struct Ledger<R> {
    root: PathBuf,
    record: PhantomData<fn() -> R>,
}

impl<R: Record> Ledger<R> {
    /// Uses a ledger directory directly. Opening the handle performs no I/O.
    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            record: PhantomData,
        }
    }

    /// Prepares the record directory for an empty participant.
    pub fn initialize(&self) -> Result<()> {
        let path = self.root.join("records");
        std::fs::create_dir_all(&path).map_err(|error| Error::io(path, error))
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
        read_bounded(&self.record_path(id), MAX_RECORD)?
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
        self.check_source(history)?;
        let bytes = encode_record(record)?;
        let id = ObjectId::of(&bytes);
        history.validate_edges(id, record)?;
        tx.stage_final_bytes(&self.receipt(AUTHORED, id), b"")?;
        if self.record(id)?.is_none() {
            tx.stage_final_bytes(&self.record_path(id), &bytes)?;
        }
        Ok(id)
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
        write_once(&self.record_path(id), bytes)
    }

    /// Loads and verifies the complete causal history available in the local store.
    pub fn records(&self) -> Result<History<R>> {
        let mut history = History {
            source: Some(self.root.clone()),
            records: BTreeMap::new(),
        };
        let ids = list_at(&self.root.join("records"))?;
        self.load_with_parents(ids, &mut history)?;
        Ok(history)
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
        valid_name(name) && self.receipt(name, id).is_file()
    }

    /// Reports whether the record was authored by this participant.
    pub fn authored(&self, id: ObjectId) -> bool {
        self.receipt(AUTHORED, id).is_file()
    }

    /// Shared objects available to peers.
    pub fn object_store(&self) -> SharedObjects {
        SharedObjects::at(self.root.join("objects")).with_reserved_names(R::RESERVED_NAMES)
    }
}

/// A local view of the immutable record graph, ordered by record ID.
#[derive(Debug, Clone, PartialEq)]
pub struct History<R> {
    pub(crate) source: Option<PathBuf>,
    pub(crate) records: BTreeMap<ObjectId, R>,
}

impl<R> Deref for History<R> {
    type Target = BTreeMap<ObjectId, R>;

    fn deref(&self) -> &Self::Target {
        &self.records
    }
}

impl<R> History<R> {
    pub(crate) fn new() -> Self {
        Self {
            source: None,
            records: BTreeMap::new(),
        }
    }
}

impl<R: Record> History<R> {
    pub(crate) fn validate(&self) -> Result<()> {
        for (&id, record) in self.iter() {
            self.validate_edges(id, record)?;
        }
        Ok(())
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
    pub fn select(&self, branch: &str, targets: Option<&BTreeSet<String>>) -> Self {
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
        Self {
            source: None,
            records: self
                .ancestors(selected)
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
