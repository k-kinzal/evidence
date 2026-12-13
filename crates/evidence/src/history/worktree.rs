use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use evidence_ledger::objects::{ObjectId, ObjectKind, ObjectRef};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::merge;
use super::record::{self, MAIN, Record, RecordKind};
use evidence_ledger::transport::Peer;
use evidence_ledger::{History, Ledger};

type Records = History<Record>;
type Store = Ledger<Record>;
use crate::adoption::{AcceptedSubject, AdoptedSubjects, Pins, SharedContent};
use crate::format::{self, KnowledgeOrigin, document};
use crate::layout::{DIR, Layout};
use crate::snapshot::disk_object;
use crate::state;
use crate::workspace::{Knowledge, Workspace};
use crate::{Error, Result};
use evidence_ledger::journal::Transaction;

/// New records and warnings from a synchronization.
#[derive(Debug, Clone, Default, Serialize)]
pub struct SyncReport {
    /// Records transferred for the first time.
    pub records: usize,
    /// Object parts transferred for the first time.
    pub objects: usize,
    /// Evidence whose subject is local to its author or whose objects are unavailable.
    pub unshared: Vec<String>,
}

/// An item that needs attention in the distributed worktree.
#[derive(Debug, Clone, Serialize)]
pub struct SyncIssue {
    /// Evidence ID.
    pub id: String,
    /// Stable diagnostic code.
    pub code: &'static str,
    /// Human-readable detail.
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Branch {
    name: String,
    line: String,
    #[serde(default)]
    seed: BTreeMap<String, ObjectId>,
}

impl Default for Branch {
    fn default() -> Self {
        Self {
            name: MAIN.into(),
            line: MAIN.into(),
            seed: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Applied {
    record: ObjectId,
    disk: Option<ObjectId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    disk_kind: Option<ObjectKind>,
    #[serde(default)]
    replacing: bool,
}

impl Applied {
    fn new(record: ObjectId, object: Option<ObjectRef>, replacing: bool) -> Self {
        Self {
            record,
            disk: object.map(|o| o.digest),
            disk_kind: object.map(|o| o.kind),
            replacing,
        }
    }

    fn object(&self) -> Option<ObjectRef> {
        Some(ObjectRef {
            digest: self.disk?,
            kind: self.disk_kind?,
        })
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct View {
    current: Branch,
    branches: BTreeMap<String, Branch>,
    applied: BTreeMap<String, Applied>,
    #[serde(default)]
    hidden_branches: BTreeSet<String>,
    #[serde(default)]
    local_snapshots: BTreeMap<ObjectId, LocalSnapshot>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(transparent)]
struct LocalSnapshot(ObjectRef);

impl LocalSnapshot {
    fn resolve(
        self,
        layout: &Layout,
        recorded: Option<state::SnapshotStorage>,
    ) -> Result<Option<(ObjectRef, state::SnapshotStorage)>> {
        let local = layout.store()?;
        for class in [
            state::SnapshotStorage::Encrypted,
            state::SnapshotStorage::Plain,
        ] {
            let store = local.scoped(class.into());
            let object = self.0;
            if recorded.is_none_or(|r| r == class) && store.contains_ref(object) {
                return Ok(Some((object, class)));
            }
        }
        Ok(None)
    }
}

/// The local object and the shareable facts adopted with it.
pub(crate) struct SubjectRevision<'a> {
    pub(crate) content: ObjectRef,
    pub(crate) adoption: AcceptedSubject,
    pub(crate) state: &'a state::State,
}

pub(crate) struct DefinitionRevision<'a> {
    pub(crate) id: &'a str,
    pub(crate) path: &'a Path,
    pub(crate) text: &'a str,
    pub(crate) dependencies: BTreeSet<String>,
}

#[derive(Clone, Copy)]
enum EntrySource {
    Existing(ObjectId),
    Authored { explicit: bool },
}

pub(crate) struct Transition {
    record: Record,
    applied: Applied,
    local: Option<LocalSnapshot>,
}

struct Restoration {
    snapshot: ObjectRef,
    storage: state::SnapshotStorage,
    state: Option<state::State>,
}

enum DerivedComparison {
    NotApplicable,
    Unreadable,
    Preferred(ObjectId),
}

impl DerivedComparison {
    fn preferred(&self) -> Option<ObjectId> {
        match self {
            Self::Preferred(id) => Some(*id),
            Self::NotApplicable | Self::Unreadable => None,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Worktree<'a> {
    pub(crate) layout: &'a Layout,
    pub(super) store: Store,
    pub(super) records: Records,
    view: View,
    conflicts: BTreeMap<String, ObjectId>,
    peers: Vec<(String, Peer<Record>)>,
    preview_receipts: BTreeMap<String, BTreeSet<ObjectId>>,
    pub(super) try_object_peers: bool,
}

impl<'a> Worktree<'a> {
    pub(crate) fn open(layout: &'a Layout) -> Result<Self> {
        let store = layout.ledger();
        let view = load_view(layout)?;
        let upstream = layout
            .config()
            .config
            .branch
            .get(&view.current.name)
            .and_then(|branch| branch.remote.as_ref());
        let records = store.worktree_frontier(
            &view.current.line,
            view.applied
                .values()
                .map(|a| a.record)
                .chain(view.current.seed.values().copied()),
            |hash| {
                upstream
                    .is_none_or(|remote| store.authored(hash) || store.has_receipt(remote, hash))
            },
        )?;
        Self::from_history(layout, store, view, records)
    }

    pub(crate) fn open_history(layout: &'a Layout, id: Option<&str>) -> Result<Self> {
        let store = layout.ledger();
        let records = match id {
            Some(id) => store.records_for(id)?,
            None => store.records()?,
        };
        Self::from_history(layout, store, load_view(layout)?, records)
    }

    fn from_history(
        layout: &'a Layout,
        store: Store,
        mut view: View,
        mut records: Records,
    ) -> Result<Self> {
        records.open_payloads(|r| r.opened(layout))?;
        // Old indexes have only a digest. Recover the kind from the same
        // adoption or an unambiguous stored version, never the edited path.
        for row in view.applied.values_mut() {
            if let Some(digest) = row.disk
                && row.disk_kind.is_none()
            {
                if !row.replacing {
                    row.disk_kind = view
                        .local_snapshots
                        .get(&row.record)
                        .filter(|local| local.0.digest == digest)
                        .map(|local| local.0.kind)
                        .or_else(|| {
                            records
                                .get(&row.record)?
                                .adoption
                                .public_snapshot()
                                .map(|plain| state::snapshot_ref(digest, plain.directory).kind)
                        });
                }
                if row.disk_kind.is_none() {
                    row.disk_kind = layout.store()?.reference(digest).ok().map(|o| o.kind);
                }
            }
        }
        Ok(Self {
            layout,
            store,
            records,
            view,
            peers: Vec::new(),
            conflicts: BTreeMap::new(),
            preview_receipts: BTreeMap::new(),
            try_object_peers: false,
        })
    }

    /// Stages the new revision and exactly one accepted head alongside the caller's output.
    pub(crate) fn stage_subject(
        &self,
        knowledge: &Knowledge,
        text: &str,
        revision: SubjectRevision<'_>,
        kind: RecordKind,
        now: Timestamp,
        tx: &mut Transaction,
    ) -> Result<Transition> {
        let SubjectRevision {
            content,
            adoption,
            state,
        } = revision;
        let mut record = Record::new(
            knowledge.id.clone(),
            knowledge.evid_rel.clone(),
            text.to_owned(),
        );
        let parent = self
            .conflicts
            .get(&knowledge.id)
            .copied()
            .or_else(|| self.applied(&knowledge.id));
        record.parents.extend(parent);
        record.branch.clone_from(&self.view.current.name);
        record.line.clone_from(&self.view.current.line);
        record.at = Some(now);
        record
            .author
            .clone_from(&self.layout.config().config.user.name);
        record.derivation = knowledge.derivation().cloned();
        record.kind = if parent
            .and_then(|h| self.records.get(&h))
            .is_some_and(|r| r.kind == RecordKind::Conflict)
        {
            RecordKind::Resolve
        } else {
            kind
        };
        record.dependencies = knowledge.dependencies().into_iter().collect();
        adoption.include_inputs(&knowledge.id, &mut record.dependencies);
        record.local_only = Self::local_only(
            knowledge,
            &adoption,
            true,
            self.layout.config().config.store.encryption_enabled(),
        )
        .or_else(|| {
            adoption
                .confidential()?
                .inputs
                .iter()
                .find(|id| {
                    self.applied(id)
                        .and_then(|hash| self.records.get(&hash))
                        .is_some_and(|record| record.local_only.is_some())
                })
                .map(|input| format!("replay needs the exact locally available bytes of {input}"))
        });
        record.adoption = adoption;
        self.stage_transition(record, Some(content), Some((content, state)), tx)
    }

    fn stage_applied(&self, id: &str, applied: &Applied, tx: &mut Transaction) -> Result<()> {
        tx.stage_index(
            &self.layout.index(),
            "applied",
            id,
            Some(&serde_json::to_vec(applied).map_err(record::invalid_json)?),
        )?;
        self.store
            .stage_head(&self.view.current.line, id, applied.record, tx)?;
        Ok(())
    }

    fn stage_transition(
        &self,
        record: Record,
        disk: Option<ObjectRef>,
        local: Option<(ObjectRef, &state::State)>,
        tx: &mut Transaction,
    ) -> Result<Transition> {
        let record = record.for_publication(self.layout)?;
        let keep_local = !record.adoption.has_snapshot()
            || record
                .adoption
                .confidential()
                .is_some_and(|r| r.project_key_wrap.is_some());
        let hash = self.store.stage_authored(&self.records, &record, tx)?;
        let applied = Applied::new(hash, disk, false);
        self.stage_applied(&record.id, &applied, tx)?;
        let index = self.layout.index();
        let local = local.filter(|_| keep_local);
        if let Some((object, state)) = local {
            tx.stage_index(
                &index,
                "local_snapshot",
                &hash.to_string(),
                Some(&serde_json::to_vec(&object).map_err(record::invalid_json)?),
            )?;
            if !record.adoption.has_snapshot() {
                crate::adoption::stage_execution(self.layout, tx, hash, object, state)?;
            }
        }
        Ok(Transition {
            record,
            applied,
            local: local.map(|(o, _)| LocalSnapshot(o)),
        })
    }

    pub(crate) fn accept(&mut self, transition: Transition) {
        self.conflicts.remove(&transition.record.id);
        let hash = transition.applied.record;
        self.view
            .applied
            .insert(transition.record.id.clone(), transition.applied);
        if let Some(local) = transition.local {
            self.view.local_snapshots.insert(hash, local);
        }
        self.records.remember(hash, transition.record);
    }

    pub(super) fn branch(&self) -> &str {
        &self.view.current.name
    }

    pub(super) fn applied(&self, id: &str) -> Option<ObjectId> {
        self.view.applied.get(id).map(|applied| applied.record)
    }

    pub(crate) fn replacement(&self, id: &str) -> Option<ObjectRef> {
        self.view
            .applied
            .get(id)
            .filter(|row| row.replacing)
            .and_then(Applied::object)
    }

    pub(crate) fn stage_materialized(
        &mut self,
        id: &str,
        object: ObjectRef,
        tx: &mut Transaction,
    ) -> Result<()> {
        let record = if let Some(record) = self.applied(id) {
            record
        } else if let Some(record) = self.store.accepted_head(&self.view.current.line, id)? {
            record
        } else {
            return Ok(());
        };
        if self
            .view
            .applied
            .get(id)
            .is_some_and(|row| !row.replacing && row.object() == Some(object))
        {
            return Ok(());
        }
        let row = Applied::new(record, Some(object), false);
        tx.stage_index(
            &self.layout.index(),
            "applied",
            id,
            Some(&serde_json::to_vec(&row).map_err(record::invalid_json)?),
        )?;
        self.view.applied.insert(id.to_owned(), row);
        Ok(())
    }

    pub(crate) fn stage_view(&self, tx: &mut Transaction) -> Result<()> {
        let index = self.layout.index();
        let branch = serde_json::to_vec(&(
            &self.view.current,
            &self.view.branches,
            &self.view.hidden_branches,
        ))
        .map_err(record::invalid_json)?;
        if index.get("worktree", "branch")?.as_ref() != Some(&branch) {
            tx.stage_index(&index, "worktree", "branch", Some(&branch))?;
        }
        stage_rows(
            &index,
            tx,
            "applied",
            self.view
                .applied
                .iter()
                .map(|(id, value)| (id.clone(), value)),
        )?;
        stage_rows(
            &index,
            tx,
            "local_snapshot",
            self.view
                .local_snapshots
                .iter()
                .map(|(hash, value)| (hash.to_string(), value)),
        )?;
        Ok(())
    }

    /// Adopts a new or deleted definition without a second discovery pass.
    pub(crate) fn stage_definition(
        &mut self,
        revision: DefinitionRevision<'_>,
        deleted: bool,
        now: Timestamp,
        tx: &mut Transaction,
    ) -> Result<()> {
        let DefinitionRevision {
            id,
            path,
            text,
            dependencies,
        } = revision;
        let mut record = Record::new(id.to_owned(), self.layout.relative(path), text.to_owned());
        if !record::portable_path(&record.path)
            || !crate::replay::safe_subject(self.layout.root(), path)
        {
            return Err(Error::Invalid(format!(
                "unsafe definition path {}",
                path.display()
            )));
        }
        record.dependencies = dependencies;
        record.dependencies.remove(id);
        record.parents = self.applied(id).into_iter().collect();
        let heads = self.current_heads();
        if heads
            .get(id)
            .is_some_and(|heads| heads.as_slice() != record.parents)
        {
            return Err(Error::Conflict(format!(
                "integrate pending versions of {id} before changing its definition"
            )));
        }
        record.branch.clone_from(&self.view.current.name);
        record.line.clone_from(&self.view.current.line);
        record
            .author
            .clone_from(&self.layout.config().config.user.name);
        record.at = Some(now);
        record.deleted = deleted;
        if deleted {
            record.derivation = self
                .applied(id)
                .and_then(|h| self.records.get(&h))
                .and_then(|r| r.derivation.clone());
        }
        let disk = if deleted {
            None
        } else {
            self.view.applied.get(id).and_then(Applied::object)
        };
        if !deleted && let Some(previous) = self.applied(id).and_then(|h| self.records.get(&h)) {
            record.adoption.clone_from(&previous.adoption);
            record.adoption.include_inputs(id, &mut record.dependencies);
            record.local_only.clone_from(&previous.local_only);
        }
        if let Some(subject) = document::definition_in(text)
            .and_then(|doc| doc.get("subject")?.as_str().map(PathBuf::from))
        {
            let subject = crate::workspace::normalize(
                &path.parent().unwrap_or(self.layout.root()).join(subject),
            );
            if !crate::workspace::inside(self.layout.root(), &subject) {
                record.local_only = Some(record::EXTERNAL_SUBJECT.into());
            }
        }
        if deleted {
            tx.stage_index(&self.layout.index(), "state", id, None)?;
        }
        let state = if deleted {
            None
        } else {
            Some(crate::protection::state_in(self.layout, id).map_err(Error::Invalid)?)
        };
        let observation = state
            .as_ref()
            .and_then(|s| Some((s.content.as_ref()?.object(), s)));
        let transition = self.stage_transition(record, disk, observation, tx)?;
        self.accept(transition);
        Ok(())
    }

    fn save_view(&self) -> Result<()> {
        let mut tx = self.layout.journal().begin("branch")?;
        self.stage_view(&mut tx)?;
        Ok(tx.commit()?)
    }

    pub(super) fn author(&mut self, entry: Record) -> Result<ObjectId> {
        Ok(self.store.author_in(
            &mut self.records,
            entry.for_publication(self.layout)?,
            &self.layout.journal(),
        )?)
    }

    fn visible(&self, hash: ObjectId, branch: &str) -> bool {
        self.layout
            .config()
            .config
            .branch
            .get(branch)
            .and_then(|c| c.remote.as_deref())
            .is_none_or(|remote| {
                self.store.authored(hash)
                    || self.store.has_receipt(remote, hash)
                    || self
                        .preview_receipts
                        .get(remote)
                        .is_some_and(|r| r.contains(&hash))
            })
    }

    pub(super) fn heads(&self, branch: &str, line: &str) -> BTreeMap<String, Vec<ObjectId>> {
        let mut heads = self.records.heads(line, |hash| self.visible(hash, branch));
        for candidates in heads.values_mut() {
            if candidates.len() < 2 {
                continue;
            }
            let covered: BTreeMap<_, _> = candidates
                .iter()
                .map(|id| (*id, self.records.ancestors([*id])))
                .collect();
            candidates.retain(|id| {
                let record = &self.records[id];
                record.kind != RecordKind::Conflict
                    || !covered.iter().any(|(other, ancestors)| {
                        other != id
                            && record.parents.iter().all(|p| ancestors.contains(p))
                            && (self.records[other].kind != RecordKind::Conflict
                                || !self.records[other]
                                    .parents
                                    .iter()
                                    .all(|p| covered[id].contains(p))
                                || other < id)
                    })
            });
        }
        heads
    }

    fn branch_heads(&self, branch: &Branch) -> BTreeMap<String, Vec<ObjectId>> {
        let mut heads = self.heads(&branch.name, &branch.line);
        for (id, hash) in &branch.seed {
            heads.entry(id.clone()).or_insert_with(|| vec![*hash]);
        }
        heads
    }

    pub(crate) fn current_heads(&self) -> BTreeMap<String, Vec<ObjectId>> {
        self.branch_heads(&self.view.current)
    }

    pub(super) fn connect(&mut self, selected: Option<&str>) -> Result<()> {
        for (name, conf) in &self.layout.config().config.remote {
            if !record::valid_name(name) {
                return Err(Error::Config(format!("invalid remote name `{name}`")));
            }
            if selected.is_none_or(|selected| selected == name) {
                self.peers
                    .push((name.clone(), open_peer(self.layout.root(), &conf.url)?));
            }
        }
        Ok(())
    }

    pub(super) fn fetch(
        &mut self,
        branch: &str,
        scope: Option<&BTreeSet<String>>,
        dry_run: bool,
    ) -> Result<usize> {
        let mut added = 0;
        for (name, peer) in &mut self.peers {
            if peer.local_root().is_some_and(|path| {
                fs::canonicalize(path)
                    .ok()
                    .zip(fs::canonicalize(self.store.root()).ok())
                    .is_some_and(|(a, b)| a == b)
            }) {
                continue;
            }

            if dry_run {
                let before = self.records.len();
                let receipt = peer.preview(&mut self.records, branch, scope)?;
                self.preview_receipts.insert(name.clone(), receipt);
                added += self.records.len() - before;
                continue;
            }
            added += peer.fetch_into(
                &self.store,
                &self.layout.journal(),
                &mut self.records,
                name,
                branch,
                scope,
            )?;
        }
        self.records.open_payloads(|r| r.opened(self.layout))?;
        if !dry_run {
            let selected = self.records.select(branch, scope);
            self.fetch_roots(selected.values().flat_map(Record::derived_objects))?;
        }
        Ok(added)
    }

    pub(super) fn linked_objects(
        &self,
        id: &str,
        namespace: Option<&str>,
    ) -> crate::derived::ObjectLinks {
        self.records
            .ancestors(self.applied(id))
            .iter()
            .filter_map(|hash| self.records[hash].linked_objects(namespace))
            .flatten()
            .map(|(&id, &manifest)| (id, manifest))
            .collect()
    }

    pub(super) fn prepared(
        &mut self,
        targets: Option<&BTreeSet<String>>,
        dry_run: bool,
    ) -> Result<(Vec<SyncIssue>, BTreeSet<String>)> {
        let heads = self.current_heads();
        let scope = targets.map(|ids| self.records.dependencies(ids.clone()));
        let applying = !dry_run
            && heads.iter().any(|(id, candidates)| {
                scope.as_ref().is_none_or(|ids| ids.contains(id))
                    && candidates.as_slice() != self.applied(id).as_slice()
            });
        let local = applying.then(|| Workspace::load(self.layout)).transpose()?;
        let mut issues = Vec::new();
        let mut blocked = BTreeSet::new();
        let mut waiting = BTreeSet::new();
        for (id, heads) in heads {
            if scope.as_ref().is_some_and(|ids| !ids.contains(&id)) {
                continue;
            }
            if heads.iter().any(|hash| {
                let r = &self.records[hash];
                r.locked()
                    && !(r.deleted
                        && (self.applied(&id).is_none() || self.applied(&id) == Some(*hash)))
            }) {
                issue(
                    &mut issues,
                    &id,
                    "locked-definition",
                    "the project key is required to adopt this definition",
                );
                waiting.insert(id.clone());
                blocked.insert(id);
                continue;
            }
            if dry_run {
                if heads.len() > 1 {
                    issue(
                        &mut issues,
                        &id,
                        "diverged",
                        "would integrate concurrent versions",
                    );
                } else if self.applied(&id) != heads.first().copied() {
                    let record = &self.records[&heads[0]];
                    let parsed = format::parse(&record.definition, Path::new(&record.path));
                    let names = parsed
                        .file
                        .as_ref()
                        .and_then(format::EvidenceFile::subject_producer)
                        .map_or("", |(_, name, _)| name);
                    let message = if record.deleted {
                        "would remove definition".to_owned()
                    } else if names.is_empty() {
                        "would adopt definition".to_owned()
                    } else {
                        format!("would adopt definition with command {names}")
                    };
                    issue(&mut issues, &id, "incoming", &message);
                }
                continue;
            }
            let head = if let [head] = heads.as_slice() {
                *head
            } else {
                let parents = self.conflict_parents(&heads);
                let mut ready = true;
                for hash in parents
                    .iter()
                    .copied()
                    .chain(self.records.common_ancestor(&parents))
                {
                    let lock = self.records[&hash].adoption.clone();
                    if lock.public_snapshot().is_some() && !self.fetch_objects(&lock)? {
                        ready = false;
                    }
                }
                if !ready {
                    issue(
                        &mut issues,
                        &id,
                        "missing-object",
                        "waiting for a version required for merging",
                    );
                    waiting.insert(id.clone());
                    blocked.insert(id);
                    continue;
                }
                let comparison = self.compare_derived(&parents)?;
                if matches!(comparison, DerivedComparison::Unreadable) {
                    issue(
                        &mut issues,
                        &id,
                        "missing-object",
                        "waiting for the inputs needed to compare concurrent replay results",
                    );
                    waiting.insert(id.clone());
                    blocked.insert(id);
                    continue;
                }
                let integrated = merge::combine(
                    &self.records,
                    parents,
                    &self.view.current.line,
                    self.branch(),
                    &self.store.object_store(),
                    comparison.preferred(),
                )?;
                self.author(integrated)?
            };
            let next = self.records[&head].clone();
            if next.kind == RecordKind::Conflict {
                self.conflicts.insert(id.clone(), head);
                blocked.insert(id.clone());
                waiting.insert(id.clone());
                issue(
                    &mut issues,
                    &id,
                    "conflict",
                    &format!("unresolved {}", next.conflicts.join(", ")),
                );
                continue;
            }
            let already_present = self.applied(&id) == Some(head)
                && !worktree_missing(self.layout.root(), &next)
                && self
                    .view
                    .applied
                    .get(&id)
                    .is_some_and(|a| !a.replacing && a.object().is_some());
            let available = already_present || self.install_objects(&next)?;
            if !available && self.applied(&id).is_some() {
                issue(
                    &mut issues,
                    &id,
                    "missing-object",
                    "waiting for the accepted version",
                );
                waiting.insert(id.clone());
                blocked.insert(id);
                continue;
            }
            if self.applied(&id) != Some(head)
                && let Some(local) = &local
                && let Err(error) =
                    self.apply_entry(EntrySource::Existing(head), &next, None, local)
            {
                if let Error::Conflict(message) = error {
                    issue(&mut issues, &id, "local-edit", &message);
                    waiting.insert(id.clone());
                    blocked.insert(id);
                    continue;
                }
                return Err(error);
            }
            if !available {
                issue(
                    &mut issues,
                    &id,
                    "missing-object",
                    "the accepted version is unavailable from the configured peers",
                );
                waiting.insert(id.clone());
                blocked.insert(id);
            }
        }
        // Keep unresolved inputs from flowing into downstream productions. The existing
        // workspace resolver continues to expose whichever version this worktree can read.
        let mut more = true;
        while more {
            more = false;
            for record in self
                .current_heads()
                .values()
                .flatten()
                .map(|hash| &self.records[hash])
            {
                if record.dependencies.iter().any(|dep| waiting.contains(dep))
                    && waiting.insert(record.id.clone())
                {
                    more = true;
                    blocked.insert(record.id.clone());
                    issue(
                        &mut issues,
                        &record.id,
                        "waiting",
                        "waiting for an input to become available",
                    );
                }
            }
        }
        Ok((issues, blocked))
    }

    pub(super) fn conflict_parents(&self, heads: &[ObjectId]) -> Vec<ObjectId> {
        let mut parents = BTreeSet::new();
        for head in heads {
            if self.records[head].kind == RecordKind::Conflict {
                parents.extend(self.records[head].parents.iter().copied());
            } else {
                parents.insert(*head);
            }
        }
        let earlier = self.records.ancestors(
            parents
                .iter()
                .flat_map(|hash| self.records[hash].parents.iter().copied()),
        );
        let maximal: Vec<_> = parents.difference(&earlier).copied().collect();
        if maximal.len() < 2 {
            heads.to_vec()
        } else {
            maximal
        }
    }

    fn compare_derived(&mut self, parents: &[ObjectId]) -> Result<DerivedComparison> {
        let Some(first) = parents.first().map(|id| &self.records[id]) else {
            return Ok(DerivedComparison::NotApplicable);
        };
        let Some(basis) = first.adoption.confidential() else {
            return Ok(DerivedComparison::NotApplicable);
        };
        let parsed = format::parse(&first.definition, Path::new(&first.path));
        if parsed
            .file
            .as_ref()
            .and_then(format::EvidenceFile::subject_producer)
            .and_then(|(_, _, cmd)| cmd)
            .is_none_or(format::Command::has_reproduce)
            || parents.iter().any(|id| {
                let candidate = &self.records[id];
                candidate.deleted
                    || candidate.definition != first.definition
                    || candidate
                        .adoption
                        .confidential()
                        .is_none_or(|replay| replay.inputs != basis.inputs)
            })
        {
            return Ok(DerivedComparison::NotApplicable);
        }
        let candidates = parents
            .iter()
            .map(|id| (*id, self.records[id].clone()))
            .collect::<Vec<_>>();
        if candidates.iter().all(|(_, candidate)| {
            candidate.adoption.confidential() == first.adoption.confidential()
        }) {
            return Ok(DerivedComparison::NotApplicable);
        }
        let ws = Workspace::load(self.layout)?;
        let mut readable = Vec::new();
        for (hash, candidate) in candidates {
            if !self.install_objects(&candidate)? {
                return Ok(DerivedComparison::Unreadable);
            }
            if let Some(replay) = candidate.adoption.confidential()
                && let Some(snapshot) =
                    crate::replay::open_snapshot(self.layout, &ws, &candidate.id, replay)?
            {
                readable.push((hash, snapshot));
            }
        }
        if readable.len() == parents.len() {
            return Ok(
                if readable
                    .iter()
                    .all(|(_, snapshot)| *snapshot == readable[0].1)
                {
                    DerivedComparison::Preferred(readable[0].0)
                } else {
                    DerivedComparison::NotApplicable
                },
            );
        }
        if readable.is_empty() {
            return Ok(DerivedComparison::Unreadable);
        }
        let heads = self.current_heads();
        let inputs_are_current = parents
            .first()
            .and_then(|id| self.records[id].adoption.confidential())
            .is_some_and(|replay| {
                replay.inputs.iter().all(|id| {
                    let current = heads.get(id).and_then(|heads| match heads.as_slice() {
                        [head] => Some(*head),
                        _ => None,
                    });
                    current.is_some()
                        && self.applied(id) == current
                        && ws.get(id).is_some_and(|knowledge| {
                            let state = knowledge.state();
                            state.pending.is_none()
                                && self.view.applied.get(id).is_some_and(|a| {
                                    !a.replacing
                                        && a.object().is_some()
                                        && a.object() == disk_object(&knowledge.subject_path)
                                })
                        })
                })
            });
        if inputs_are_current {
            Ok(readable
                .into_iter()
                .map(|(hash, _)| hash)
                .min()
                .map_or(DerivedComparison::Unreadable, DerivedComparison::Preferred))
        } else {
            Ok(DerivedComparison::Unreadable)
        }
    }

    fn read_version(&mut self, hash: ObjectId) -> Result<Option<Restoration>> {
        let ancestor = self.records[&hash].clone();
        self.restore_record(hash, &ancestor)
    }

    fn restore_record(&mut self, hash: ObjectId, ancestor: &Record) -> Result<Option<Restoration>> {
        if let Some(plain) = ancestor.adoption.public_snapshot()
            && self.install_objects(ancestor)?
        {
            let snapshot = self.store.object_store().restore_snapshot(
                &self
                    .layout
                    .store()?
                    .scoped(evidence_ledger::objects::Storage::Plain),
                plain.object,
                crate::plain::snapshot_kind(plain),
            )?;
            return Ok(Some(Restoration {
                snapshot: ObjectRef {
                    digest: snapshot,
                    kind: crate::plain::snapshot_kind(plain),
                },
                storage: state::SnapshotStorage::Plain,
                state: None,
            }));
        }
        if let Some(replay) = ancestor.adoption.confidential()
            && self.install_objects(ancestor)?
        {
            let workspace = Workspace::load(self.layout)?;
            if let Some((state, snapshot)) =
                crate::replay::open_version(self.layout, &workspace, &ancestor.id, replay)?
            {
                return Ok(Some(Restoration {
                    snapshot,
                    storage: state::SnapshotStorage::Encrypted,
                    state: Some(state),
                }));
            }
        }
        let local = self.view.local_snapshots.get(&hash).copied();
        if let Some(local) = local {
            let state = crate::adoption::local_execution(self.layout, hash)?;
            let content = state.as_ref().and_then(|s| s.content.as_ref());
            if content.is_some_and(|c| c.object() != local.0) {
                return Err(Error::Invalid(
                    "execution and stored subject disagree".into(),
                ));
            }
            if let Some((snapshot, storage)) =
                local.resolve(self.layout, content.map(|c| c.storage))?
            {
                return Ok(Some(Restoration {
                    snapshot,
                    storage,
                    state,
                }));
            }
        }
        Ok(None)
    }

    pub(super) fn fetch_objects(&mut self, lock: &AcceptedSubject) -> Result<bool> {
        self.fetch_roots(lock.objects())
    }

    fn fetch_roots(
        &mut self,
        roots: impl IntoIterator<Item = evidence_ledger::ObjectRoot>,
    ) -> Result<bool> {
        let relay = self.store.object_store();
        let mut tx: Option<Transaction> = if self.layout.journal().stages_objects(&relay) {
            None
        } else {
            Some(self.layout.journal().begin("fetch-objects")?)
        };
        let relay = match tx.as_mut() {
            Some(tx) => tx.objects(&relay)?,
            None => relay,
        };
        let complete = relay.copy_from(roots, |key| {
            if self.try_object_peers {
                self.try_object_peers = false;
                for (name, config) in &self.layout.config().config.remote {
                    match open_peer(self.layout.root(), &config.url) {
                        Ok(peer) => self.peers.push((name.clone(), peer)),
                        Err(error) => tracing::debug!(remote = name, %error, "peer is unavailable"),
                    }
                }
            }
            for (_, peer) in &mut self.peers {
                if let Some(bytes) = peer.get(key)? {
                    return Ok(Some(bytes));
                }
            }
            Ok(None)
        })?;
        if let Some(tx) = tx
            && !tx.is_empty()
        {
            tx.commit()?;
        }
        Ok(complete)
    }

    pub(super) fn install_objects(&mut self, record: &Record) -> Result<bool> {
        // A worktree-sealed pin from another peer cannot be used here. Replay contains
        // the pins available to this worktree once it has the prerequisite bytes.
        let mut usable = record.adoption.clone();
        if matches!(usable.pins, Some(Pins::Encrypted { key, .. }) if self.layout.key().and_then(|k| evidence_ledger::confidentiality::ScopedKey::record_field(k, "pins").ok()).is_none_or(|s| s.id() != key))
        {
            usable.pins = None;
        }
        let mut roots = usable.objects();
        roots.extend(record.derived_objects());
        self.fetch_roots(roots)
    }

    fn apply_entry(
        &mut self,
        source: EntrySource,
        entry: &Record,
        restoration: Option<Restoration>,
        local: &Workspace,
    ) -> Result<ObjectId> {
        let mut locks = AdoptedSubjects::for_id(self.layout, &entry.id)?;
        let mut tx = self.layout.journal().begin("sync")?;
        let hash = self.stage_entry(source, entry, restoration, local, &mut locks, &mut tx)?;

        tx.commit()?;
        Ok(hash)
    }

    fn stage_entry(
        &mut self,
        source: EntrySource,
        entry: &Record,
        restoration: Option<Restoration>,
        local: &Workspace,
        locks: &mut AdoptedSubjects,
        tx: &mut Transaction,
    ) -> Result<ObjectId> {
        let (existing_hash, explicit) = match source {
            EntrySource::Existing(hash) => (Some(hash), false),
            EntrySource::Authored { explicit } => (None, explicit),
        };
        let applied = self.view.applied.get(&entry.id);
        if let Some(hash) = existing_hash
            && applied.is_some_and(|old| old.record == hash)
        {
            return Ok(hash);
        }
        if entry.deleted
            && applied.is_none()
            && let Some(hash) = existing_hash
        {
            let tombstone = Applied::new(hash, None, false);
            self.stage_applied(&entry.id, &tombstone, tx)?;
            self.view.applied.insert(entry.id.clone(), tombstone);
            return Ok(hash);
        }
        if entry.locked() {
            return Err(Error::Conflict(format!(
                "{} requires its project key",
                entry.id
            )));
        }
        evidence_ledger::Record::validate(entry)?;
        if entry.local_only.as_deref() == Some(record::EXTERNAL_SUBJECT) {
            return Err(Error::Conflict(format!(
                "{} uses a subject path local to its author",
                entry.id
            )));
        }
        let old = applied.and_then(|prev| self.records.get(&prev.record));
        let next_path = self.layout.root().join(&entry.path);
        let old_path = old.map(|old| self.layout.root().join(&old.path));
        let existing = local.get(&entry.id);
        let dirty = || {
            Error::Conflict(format!(
                "record or preserve local edits before replacing {}",
                entry.path
            ))
        };

        if !crate::replay::safe_subject(self.layout.root(), &next_path)
            || old_path
                .as_ref()
                .is_some_and(|p| !crate::replay::safe_subject(self.layout.root(), p))
        {
            return Err(dirty());
        }
        let generated_markers = explicit
            && existing.is_some_and(|knowledge| knowledge.evid_path == next_path)
            && fs::read_to_string(&next_path)
                .is_ok_and(|s| self.has_conflict_markers(&entry.id, &s));
        let matches_checkout = old.is_none()
            && existing.is_some_and(|p| {
                p.evid_path == next_path
                    && p.definition_text()
                        .is_ok_and(|text| text == entry.definition)
            });
        // A rendered definition is never written: its path names the template that rendered it.
        let written = entry.derivation.is_none();
        if written
            && fs::symlink_metadata(&next_path).is_ok_and(|meta| {
                !meta.is_file()
                    || old_path.as_ref() != Some(&next_path)
                        && !generated_markers
                        && !matches_checkout
            })
        {
            return Err(dirty());
        }
        if let Some(old) = old.filter(|old| !old.deleted)
            && !explicit
        {
            if old.derivation.is_some() {
                if existing.is_some_and(|member| {
                    member
                        .definition_text()
                        .is_ok_and(|text| text != old.definition && text != entry.definition)
                }) {
                    return Err(dirty());
                }
            } else {
                let path = self.layout.root().join(&old.path);
                let text = record::read(&path, record::MAX_RECORD)?;
                if text.as_deref() != Some(old.definition.as_bytes()) {
                    return Err(dirty());
                }
            }
        }
        if written
            && existing.is_some_and(|p| old_path.as_ref() != Some(&p.evid_path))
            && !generated_markers
            && !matches_checkout
        {
            return Err(dirty());
        }
        let next_subject = subject_path(self.layout.root(), entry)?;
        if !crate::replay::safe_subject(self.layout.root(), &next_subject)
            || next_subject == next_path
            || document::subject_path(&next_subject).is_some()
            || local.knowledge().iter().any(|p| {
                p.id != entry.id
                    && (p.subject_path == next_subject
                        || p.subject_path == next_path
                        || p.evid_path.starts_with(&next_subject)
                        || entry.derivation.is_none()
                            && p.derivation().is_none()
                            && p.evid_path == next_path
                        || next_subject.starts_with(&p.evid_path))
            })
        {
            return Err(dirty());
        }

        let lock_id = entry.id.clone();
        let prev = locks.entry(&lock_id);
        let subject_changed = old.is_none_or(|old| {
            old.adoption.content != entry.adoption.content
                || old.adoption.executable != entry.adoption.executable
        }) || existing.is_some_and(|p| p.subject_path != next_subject);
        let has_subject = entry.adoption.has_snapshot();
        let disk = crate::snapshot::observed_disk(self.layout, &next_subject, None)?;
        let checkout_snapshot = if matches_checkout {
            entry
                .adoption
                .public_snapshot()
                .map(|plain| crate::plain::snapshot_object(self.layout, plain))
                .transpose()?
        } else {
            None
        };
        let accepted = applied
            .and_then(Applied::object)
            .or(checkout_snapshot)
            .or_else(|| {
                existing.and_then(|p| {
                    p.state
                        .as_ref()?
                        .content
                        .as_ref()
                        .map(state::ContentRecord::object)
                })
            });
        let local_snapshot = if let Some(version) = &restoration {
            Some((version.snapshot, version.storage))
        } else if let Some(id) = existing_hash
            .and_then(|hash| self.view.local_snapshots.get(&hash))
            .copied()
        {
            id.resolve(self.layout, None)?
        } else {
            None
        };
        let withdraw_public_subject = !entry.deleted
            && entry.local_only.is_some()
            && entry.adoption.located().is_none()
            && !has_subject
            && local_snapshot.is_none()
            && old.is_some_and(|old| old.adoption.public_snapshot().is_some())
            && disk.is_some();
        if withdraw_public_subject && disk != accepted {
            return Err(dirty());
        }
        let replace_subject = (subject_changed || explicit || local_snapshot.is_some())
            && (has_subject || local_snapshot.is_some())
            && disk.is_some()
            && !entry.deleted;
        if replace_subject
            && (disk != accepted && disk != local_snapshot.map(|(object, _)| object)
                || existing.is_some_and(|p| p.subject_path != next_subject))
            && !explicit
        {
            return Err(Error::Conflict(format!(
                "record or preserve local edits before replacing {}",
                self.layout.relative(&next_subject)
            )));
        }
        let output = if let Some((snapshot, class)) = local_snapshot
            && !entry.deleted
            && (disk != Some(snapshot)
                || entry
                    .adoption
                    .executable
                    .zip(crate::snapshot::executable(&next_subject))
                    .is_some_and(|(wanted, disk)| wanted != disk))
        {
            let tmp = crate::replay::staging_dir(self.layout)?;
            let store = self.layout.store()?.scoped(class.into());
            store.materialize_ref(snapshot, &tmp.path().join("subject"))?;
            crate::snapshot::restore_executable(
                &tmp.path().join("subject"),
                entry.adoption.executable,
            )?;
            Some(tmp)
        } else {
            None
        };
        if output.is_some() || withdraw_public_subject {
            crate::snapshot::check_replaceable(&next_subject)?;
        }
        if let Some(tmp) = output {
            tx.stage_path(&next_subject, &tmp.path().join("subject"))?;
        }
        if withdraw_public_subject {
            tx.stage_delete(&next_subject);
        }
        let hash = match existing_hash {
            Some(hash) => hash,
            None => self.store.stage_authored(
                &self.records,
                &entry.clone().for_publication(self.layout)?,
                tx,
            )?,
        };
        if !has_subject && let Some((snapshot, _)) = local_snapshot {
            tx.stage_index(
                &self.layout.index(),
                "local_snapshot",
                &hash.to_string(),
                Some(&serde_json::to_vec(&LocalSnapshot(snapshot)).map_err(record::invalid_json)?),
            )?;
            self.view
                .local_snapshots
                .insert(hash, LocalSnapshot(snapshot));
        }
        if entry.deleted {
            if old
                .as_ref()
                .is_some_and(|old| !old.deleted && old.derivation.is_none())
                && let Some(path) = &old_path
            {
                tx.stage_delete(path);
            }
        } else {
            if entry.derivation.is_none() {
                tx.stage_bytes(&next_path, entry.definition.as_bytes())?;
            }
            if let Some(old_path) = old_path
                .filter(|path| path != &next_path && old.is_some_and(|r| r.derivation.is_none()))
            {
                tx.stage_delete(&old_path);
            }
        }
        let new_lock = if entry.deleted {
            AcceptedSubject::default()
        } else if !subject_changed && !explicit && old.is_some() {
            AcceptedSubject {
                pins: entry.adoption.pins.clone(),
                ..prev
            }
        } else {
            entry.adoption.clone()
        };
        locks.replace(&lock_id, new_lock);
        if let Some(version) = restoration {
            let has_observation = version.state.is_some();
            let mut state = if let Some(state) = version.state {
                state
            } else {
                locks
                    .state(self.layout, &entry.id)
                    .map_err(Error::Invalid)?
            };
            if !has_observation && entry.adoption.confidential().is_none() {
                let file = format::parse(&entry.definition, &next_path).file;
                if let Some((_, cmd_name, _)) = file
                    .as_ref()
                    .and_then(format::EvidenceFile::subject_producer)
                {
                    state.restore_producer(
                        state::ContentRecord {
                            directory: version.snapshot.kind == ObjectKind::Tree,
                            snapshot: version.snapshot.digest,
                            storage: version.storage,
                            updated_at: entry
                                .adoption
                                .public_run()
                                .map_or(jiff::Timestamp::UNIX_EPOCH, |run| run.at),
                            command: Some(cmd_name.to_owned()),
                            run: None,
                        },
                        entry.adoption.public_run(),
                    );
                }
                if entry.adoption.public_snapshot().is_some() {
                    state.observation = Some(state::SubjectObservation::RestoredPlain);
                } else {
                    state.observation = None;
                }
                state.shared_baseline = entry
                    .adoption
                    .public_snapshot()
                    .map(|plain| plain.definition);
            }
            state.pending = None;
            if !has_subject && existing_hash.is_none() && has_observation {
                crate::adoption::stage_execution(self.layout, tx, hash, version.snapshot, &state)?;
            }
            locks.stage_restored_state(self.layout, tx, &entry.id, &state)?;
        }
        let applied = Applied::new(
            hash,
            if withdraw_public_subject {
                None
            } else {
                local_snapshot
                    .map(|(snapshot, _)| snapshot)
                    .or(if replace_subject { disk } else { accepted })
            },
            replace_subject && local_snapshot.is_none(),
        );
        self.stage_applied(&entry.id, &applied, tx)?;
        self.view.applied.insert(entry.id.clone(), applied);
        Ok(hash)
    }

    /// Incorporate definitions edited with an ordinary text editor before integration.
    pub(crate) fn discover_edits(&mut self, now: Timestamp, skip: &BTreeSet<String>) -> Result<()> {
        let ws = Workspace::discover(self.layout, true)?;
        let mut subjects = AdoptedSubjects::load(self.layout)?;
        let mut tx = self.layout.journal().begin("definition-edits")?;
        if self.stage_edits(
            &ws,
            now,
            skip,
            &crate::derived::load(self.layout)?,
            &mut subjects,
            &mut tx,
        )? {
            tx.commit()?;
        } else {
            tx.abort();
        }
        Ok(())
    }

    pub(crate) fn stage_edits(
        &mut self,
        ws: &Workspace,
        now: Timestamp,
        skip: &BTreeSet<String>,
        derived: &[crate::derived::DerivedEntry],
        subjects: &mut AdoptedSubjects,
        tx: &mut Transaction,
    ) -> Result<bool> {
        let objects = tx.objects(&self.store.object_store())?;
        let heads = self.current_heads();
        let resolver = crate::snapshot::Resolver::new(ws);
        let mut entries = BTreeMap::new();
        let mut candidates = Vec::new();
        for (input, expected) in ws.evaluated.values() {
            let owner = ws
                .get(input)
                .ok_or_else(|| Error::NotFound(input.clone()))?;
            let current = resolver
                .current(owner)
                .map_err(|error| Error::Invalid(error.to_string()))?;
            if current.snapshot() != *expected {
                return Err(Error::Conflict(format!(
                    "{} changed since discovery",
                    owner.subject_rel
                )));
            }
            resolver.keep(&current)?;
        }
        let mut dirty = self.stage_templates(ws, now, skip, tx)?;
        for knowledge in ws.knowledge() {
            entries.insert(knowledge.id.as_str(), subjects.entry(&knowledge.id));
            if skip.contains(&knowledge.id)
                || !record::portable_path(&knowledge.evid_rel)
                || !knowledge.outside_project
                    && knowledge.definition.subject.as_ref().is_some_and(|p| {
                        record::subject_relative(Path::new(&knowledge.evid_rel), p).is_none()
                    })
                || !crate::replay::safe_subject(self.layout.root(), &knowledge.evid_path)
            {
                continue;
            }
            let text = knowledge.definition_text()?;
            if knowledge.derivation().is_none()
                && ws
                    .definition_revisions(knowledge)
                    .any(|(_, hash)| *hash != ObjectId::of(text.as_bytes()))
            {
                return Err(Error::Conflict(format!(
                    "{} changed since discovery",
                    knowledge.evid_rel
                )));
            }
            let head = heads
                .get(&knowledge.id)
                .and_then(|versions| match versions.as_slice() {
                    [h] => Some(*h),
                    _ => None,
                });
            let old = self
                .applied(&knowledge.id)
                .and_then(|h| self.records.get(&h));
            if let Some(record) = head.and_then(|h| self.records.get(&h)) {
                if old.is_none()
                    && !record.deleted
                    && record.definition == text
                    && record.path == knowledge.evid_rel
                {
                    continue;
                }
                if record.kind == RecordKind::Conflict
                    && (conflict_markers(&text, record)
                        || old.is_some_and(|r| r.definition == text)
                        || old.is_none()
                            && record
                                .parents
                                .iter()
                                .any(|p| self.records[p].definition == text))
                {
                    continue;
                }
            }
            let key = knowledge.id.clone();
            let mut adoption = subjects.entry(&key);
            let producer = knowledge.definition.subject_producer();
            let has_reproduce = producer
                .and_then(|(_, _, cmd)| cmd)
                .is_some_and(format::Command::has_reproduce);
            if adoption.located().is_some_and(|a| !a.matches(producer))
                || has_reproduce && adoption.has_snapshot()
            {
                subjects.stage_state(self.layout, tx, knowledge, &knowledge.state(), None, None)?;
                adoption = subjects.entry(&key);
            }
            if adoption.public_snapshot().is_some()
                && knowledge.subject_path.exists()
                && knowledge.state().pending.is_none()
            {
                let allowed = if let Some((entry, cmd_name, Some(cmd))) = producer {
                    crate::status::command_reasons(ws, knowledge, entry, cmd_name, cmd, now)
                        .iter()
                        .all(|r| !r.storage_changed())
                        && !matches!(
                            knowledge.definition.visibility,
                            Some(
                                format::VisibilityPolicy::Confidential
                                    | format::VisibilityPolicy::Local
                            )
                        )
                } else {
                    crate::storage_policy::editable(&resolver, knowledge)
                        == Ok(state::SnapshotStorage::Plain)
                };
                if !allowed {
                    subjects.stage_state(
                        self.layout,
                        tx,
                        knowledge,
                        &knowledge.state(),
                        None,
                        None,
                    )?;
                    adoption = subjects.entry(&key);
                }
            }
            entries.insert(&knowledge.id, adoption);
            candidates.push((knowledge, text, head));
        }
        let availability = self.replay_availability(ws, &entries, &heads);
        for (knowledge, text, head) in candidates {
            let previous = self.view.applied.get(&knowledge.id);
            let old = previous.and_then(|a| self.records.get(&a.record));
            let adoption = entries.remove(knowledge.id.as_str()).unwrap_or_default();
            let local_only = availability.get(knowledge.id.as_str()).cloned();
            let mut inherited: Option<crate::derived::NamespacedLinks> = None;
            let links = crate::derived::publish(
                self.layout,
                derived,
                knowledge,
                |namespace, id| {
                    if let Some(head) = old
                        && head
                            .linked_objects(Some(namespace))
                            .is_some_and(|links| links.contains_key(&id))
                    {
                        return Ok(true);
                    }
                    if inherited.is_none() {
                        let history = self.store.records_for(&knowledge.id)?;
                        let mut all = crate::derived::NamespacedLinks::new();
                        for hash in history.ancestors(self.applied(&knowledge.id)) {
                            if let Some(record) = history.get(&hash) {
                                for (namespace, links) in &record.derived {
                                    all.entry(namespace.clone()).or_default().extend(links);
                                }
                            }
                        }
                        inherited = Some(all);
                    }
                    Ok(inherited
                        .as_ref()
                        .and_then(|links| links.get(namespace))
                        .is_some_and(|links| links.contains_key(&id)))
                },
                &objects,
            )?;
            if old.is_some_and(|r| {
                r.definition == text
                    && r.derivation.as_ref().map(crate::Derivation::identity)
                        == knowledge.derivation().map(crate::Derivation::identity)
                    && r.path == knowledge.evid_rel
                    && r.adoption == adoption
                    && r.local_only == local_only
            }) && links.is_empty()
            {
                continue;
            }
            let mut record = Record::new(knowledge.id.clone(), knowledge.evid_rel.clone(), text);
            record.derivation = knowledge.derivation().cloned();
            let conflict = head.filter(|h| self.records[h].kind == RecordKind::Conflict);
            record.kind = if conflict.is_some() {
                RecordKind::Resolve
            } else {
                RecordKind::Define
            };
            record
                .parents
                .extend(conflict.or_else(|| self.applied(&knowledge.id)).or(head));
            record.branch.clone_from(&self.view.current.name);
            record.line.clone_from(&self.view.current.line);
            record.at = Some(now);
            record
                .author
                .clone_from(&self.layout.config().config.user.name);
            record.dependencies = knowledge.dependencies().into_iter().collect();
            adoption.include_inputs(&knowledge.id, &mut record.dependencies);
            record.adoption = adoption;
            record.derived = links;
            record.local_only = local_only;
            let disk = if previous.is_none()
                && (record.adoption.has_snapshot()
                    || knowledge.definition.origin() == KnowledgeOrigin::Generated
                        && knowledge
                            .state
                            .as_ref()
                            .is_some_and(|s| s.pending.is_none()))
            {
                crate::snapshot::observed_disk(self.layout, &knowledge.subject_path, Some(tx))?
            } else {
                previous.and_then(Applied::object)
            };
            let observation = knowledge
                .state
                .as_ref()
                .and_then(|s| Some((s.content.as_ref()?.object(), s)));
            let transition = self.stage_transition(record, disk, observation, tx)?;
            // Sealing an edited definition can withdraw the public snapshot and
            // pins. Bind the local observation to the actual published entry so
            // a subsequent pin or failed attempt still sees the adopted result.
            if transition.record.adoption != subjects.entry(&knowledge.id) {
                subjects.replace(&knowledge.id, transition.record.adoption.clone());
                if let Some(state) = &knowledge.state
                    && state.pending.is_none()
                {
                    subjects.stage_restored_state(self.layout, tx, &knowledge.id, state)?;
                }
            }
            self.accept(transition);
            dirty = true;
        }
        let owners: BTreeMap<_, _> = ws
            .knowledge()
            .iter()
            .filter(|knowledge| knowledge.derivation().is_none())
            .map(|knowledge| (knowledge.evid_rel.as_str(), knowledge.id.as_str()))
            .chain(
                ws.templates()
                    .iter()
                    .map(|t| (t.rel.as_str(), t.id.as_str())),
            )
            .collect();
        let deleted: Vec<_> = self
            .view
            .applied
            .iter()
            .filter_map(|(id, a)| {
                let record = self.records.get(&a.record)?;
                (!record.deleted
                    && !skip.contains(id)
                    && if record.derivation.is_some() {
                        self.member_retired(ws, record)
                    } else {
                        !record.locked()
                            && (!self.layout.root().join(&record.path).exists()
                                || owners
                                    .get(record.path.as_str())
                                    .is_some_and(|owner| *owner != id))
                    })
                .then(|| record.clone())
            })
            .collect();
        for previous in deleted {
            self.stage_definition(
                DefinitionRevision {
                    id: &previous.id,
                    path: &self.layout.root().join(previous.path),
                    text: &previous.definition,
                    dependencies: previous.dependencies,
                },
                true,
                now,
                tx,
            )?;
            dirty = true;
        }
        Ok(dirty)
    }

    /// Records changed template documents. A template has a history of its definitions but
    /// no subject, so its records carry no adoption.
    fn stage_templates(
        &mut self,
        ws: &Workspace,
        now: Timestamp,
        skip: &BTreeSet<String>,
        tx: &mut Transaction,
    ) -> Result<bool> {
        let heads = self.current_heads();
        let mut dirty = false;
        for template in ws.templates() {
            if skip.contains(&template.id)
                || !record::portable_path(&template.rel)
                || !crate::replay::safe_subject(self.layout.root(), &template.path)
            {
                continue;
            }
            let text =
                fs::read_to_string(&template.path).map_err(|e| Error::io(&template.path, e))?;
            if ObjectId::of(text.as_bytes()) != template.revision {
                return Err(Error::Conflict(format!(
                    "{} changed since discovery",
                    template.rel
                )));
            }
            let head = heads
                .get(&template.id)
                .and_then(|versions| match versions.as_slice() {
                    [h] => Some(*h),
                    _ => None,
                });
            let old = self
                .applied(&template.id)
                .and_then(|h| self.records.get(&h));
            let dependencies: BTreeSet<String> = template.input.iter().cloned().collect();
            if old.is_some_and(|r| {
                !r.deleted
                    && r.definition == text
                    && r.path == template.rel
                    && r.dependencies == dependencies
            }) {
                continue;
            }
            if let Some(record) = head.and_then(|h| self.records.get(&h)) {
                if old.is_none()
                    && !record.deleted
                    && record.definition == text
                    && record.path == template.rel
                {
                    continue;
                }
                if record.kind == RecordKind::Conflict && conflict_markers(&text, record) {
                    continue;
                }
            }
            let mut record = Record::new(template.id.clone(), template.rel.clone(), text);
            let conflict = head.filter(|h| self.records[h].kind == RecordKind::Conflict);
            record.kind = if conflict.is_some() {
                RecordKind::Resolve
            } else {
                RecordKind::Define
            };
            record
                .parents
                .extend(conflict.or_else(|| self.applied(&template.id)).or(head));
            record.branch.clone_from(&self.view.current.name);
            record.line.clone_from(&self.view.current.line);
            record.at = Some(now);
            record
                .author
                .clone_from(&self.layout.config().config.user.name);
            record.dependencies = dependencies;
            let transition = self.stage_transition(record, None, None, tx)?;
            self.accept(transition);
            dirty = true;
        }
        Ok(dirty)
    }

    /// A derived definition that is no longer rendered is withdrawn only when its template
    /// was evaluated without it, or when the template itself was removed.
    fn member_retired(&self, ws: &Workspace, member: &Record) -> bool {
        let Some(origin) = &member.derivation else {
            return false;
        };
        if ws.get(&member.id).is_some() {
            return false;
        }
        if ws.template(&origin.template).is_some() {
            return ws.evaluated.contains_key(&origin.template);
        }
        self.applied(&origin.template)
            .and_then(|h| self.records.get(&h))
            .is_none_or(|template| {
                template.deleted
                    || !template.locked() && !self.layout.root().join(&template.path).exists()
            })
    }

    fn local_only(
        knowledge: &Knowledge,
        lock: &AcceptedSubject,
        has_local_snapshot: bool,
        encryption: bool,
    ) -> Option<String> {
        if knowledge.outside_project {
            return Some(record::EXTERNAL_SUBJECT.into());
        }
        if let Some((_, _, Some(cmd))) = knowledge.definition.subject_producer()
            && cmd.has_reproduce()
        {
            return (!cmd.can_reacquire())
                .then(|| "the command has no `reproduce.run` command".into());
        }
        if lock.has_snapshot() {
            return None;
        }
        if knowledge.definition.is_local_only() {
            return Some("`visibility = \"local\"` keeps this subject on its worktree".into());
        }
        if encryption
            && knowledge.definition.origin() == KnowledgeOrigin::Written
            && knowledge.dependencies().is_empty()
            && knowledge.definition.visibility != Some(format::VisibilityPolicy::Public)
            && knowledge
                .state
                .as_ref()
                .is_none_or(|state| state.content.is_none())
        {
            return Some("the private editable subject has no replay inputs".into());
        }
        (has_local_snapshot
            || (knowledge.subject_path.exists()
                && (lock.pins.is_some()
                    || knowledge
                        .state
                        .as_ref()
                        .is_some_and(|s| s.content.is_some()))))
        .then(|| "the accepted subject has no portable snapshot".into())
    }

    fn replay_availability<'w>(
        &self,
        ws: &'w Workspace,
        entries: &BTreeMap<&'w str, AcceptedSubject>,
        heads: &BTreeMap<String, Vec<ObjectId>>,
    ) -> BTreeMap<&'w str, String> {
        let mut unavailable = BTreeMap::new();
        let mut dependents = BTreeMap::<&str, Vec<&str>>::new();
        let mut frontier = BTreeSet::new();
        for knowledge in ws.knowledge() {
            let id = knowledge.id.as_str();
            let entry = &entries[id];
            if let Some(reason) = Self::local_only(knowledge, entry, false, ws.encryption_enabled())
            {
                unavailable.insert(id, reason);
                frontier.insert(id);
                continue;
            }
            if let Some(replay) = entry.confidential() {
                for input in &replay.inputs {
                    let input = input.as_str();
                    dependents.entry(input).or_default().push(id);
                    if !entries.contains_key(input)
                        || heads.get(input).into_iter().flatten().any(|hash| {
                            self.applied(input) != Some(*hash)
                                && self.records[hash].local_only.is_some()
                        })
                    {
                        frontier.insert(input);
                    }
                }
            }
        }
        // Breadth first so every recorded reason points toward an unavailable
        // prerequisite even when the replay inputs form a cycle.
        while !frontier.is_empty() {
            let mut next = BTreeSet::new();
            for input in frontier {
                for &id in dependents.get(input).into_iter().flatten() {
                    if let std::collections::btree_map::Entry::Vacant(reason) =
                        unavailable.entry(id)
                    {
                        reason.insert(format!(
                            "replay needs the exact locally available bytes of {input}"
                        ));
                        next.insert(id);
                    }
                }
            }
            frontier = next;
        }
        unavailable
    }

    pub(super) fn issues(&self, ws: &Workspace) -> Vec<SyncIssue> {
        let mut issues = Vec::new();
        let heads = self.current_heads();
        let entries = ws
            .knowledge()
            .iter()
            .map(|knowledge| {
                let lock = self
                    .applied(&knowledge.id)
                    .and_then(|id| self.records.get(&id))
                    .map_or_else(AcceptedSubject::default, |record| record.adoption.clone());
                (knowledge.id.as_str(), lock)
            })
            .collect();
        for (id, reason) in self.replay_availability(ws, &entries, &heads) {
            issue(&mut issues, id, "local-only", &reason);
        }
        for (id, heads) in heads {
            if heads.len() > 1
                || heads
                    .iter()
                    .any(|hash| self.records[hash].kind == RecordKind::Conflict)
            {
                issue(
                    &mut issues,
                    &id,
                    "conflict",
                    "unresolved concurrent versions",
                );
            }
        }
        if let Ok(Some(bytes)) = record::read(&self.layout.gc_report_path(), record::MAX_RECORD)
            && let Ok(corrupt) = serde_json::from_slice::<Vec<String>>(&bytes)
        {
            for digest in corrupt {
                issue(
                    &mut issues,
                    &digest,
                    "corrupt-object",
                    "object verification failed",
                );
            }
        }
        issues
    }
}

fn worktree_missing(root: &Path, record: &Record) -> bool {
    subject_path(root, record).map_or(true, |path| !path.exists())
}

fn stage_rows<'a, T: Serialize + 'a>(
    index: &evidence_ledger::index::Index,
    tx: &mut Transaction,
    namespace: &str,
    rows: impl IntoIterator<Item = (String, &'a T)>,
) -> Result<()> {
    let mut previous: BTreeMap<_, _> = index.entries(namespace)?.into_iter().collect();
    for (key, value) in rows {
        let bytes = serde_json::to_vec(value).map_err(record::invalid_json)?;
        if previous.remove(&key).as_ref() != Some(&bytes) {
            tx.stage_index(index, namespace, &key, Some(&bytes))?;
        }
    }
    for key in previous.into_keys() {
        tx.stage_index(index, namespace, &key, None)?;
    }
    Ok(())
}

pub(crate) fn current_line(layout: &Layout) -> Result<String> {
    let Some(bytes) = layout.index().get("worktree", "branch")? else {
        return Ok(MAIN.into());
    };
    let (branch, _, _): (Branch, serde::de::IgnoredAny, serde::de::IgnoredAny) =
        serde_json::from_slice(&bytes).map_err(record::invalid_json)?;
    Ok(branch.line)
}

fn load_view(layout: &Layout) -> Result<View> {
    let index = layout.index();
    let mut view = View::default();
    if let Some(bytes) = index.get("worktree", "branch")? {
        (view.current, view.branches, view.hidden_branches) =
            serde_json::from_slice(&bytes).map_err(record::invalid_json)?;
    }
    for (id, bytes) in index.entries("applied")? {
        view.applied.insert(
            id,
            serde_json::from_slice(&bytes).map_err(record::invalid_json)?,
        );
    }
    for (id, bytes) in index.entries("local_snapshot")? {
        let id = id
            .parse::<ObjectId>()
            .map_err(|_| Error::Invalid("invalid local snapshot record ID".into()))?;
        view.local_snapshots.insert(
            id,
            serde_json::from_slice(&bytes).map_err(record::invalid_json)?,
        );
    }
    Ok(view)
}

pub(super) fn issue(issues: &mut Vec<SyncIssue>, id: &str, code: &'static str, message: &str) {
    issues.push(SyncIssue {
        id: id.to_owned(),
        code,
        message: message.to_owned(),
    });
}

pub(super) fn subject_path(root: &Path, entry: &Record) -> Result<PathBuf> {
    let path = root.join(&entry.path);
    let parsed = format::parse(&entry.definition, &path);
    let result = if let Some(subject) = parsed.file.and_then(|f| f.subject) {
        root.join(
            record::subject_relative(Path::new(&entry.path), &subject)
                .ok_or_else(|| Error::Invalid("subject path escapes project".into()))?,
        )
    } else {
        document::subject_path(&path)
            .ok_or_else(|| Error::Invalid("missing subject path".into()))?
    };
    Ok(result)
}

fn conflict_markers(text: &str, record: &Record) -> bool {
    record.parents.iter().any(|id| {
        let marker = format!("<<<<<<< evidence {}", id.short());
        text.lines()
            .any(|line| line == marker || line.strip_prefix("# ") == Some(&marker))
    })
}

pub(crate) fn bare(root: &Path) -> bool {
    root.join(DIR).join("bare").is_file()
}

pub(super) fn initialize_bare(root: &Path) -> Result<()> {
    let dir = root.join(DIR);
    Layout::ledger_at(root).initialize()?;
    record::put(&dir.join("bare"), b"")?;
    Ok(())
}

pub(super) fn targets(
    layout: &Layout,
    cwd: &Path,
    targets: &[String],
    pin: bool,
) -> Result<Option<BTreeSet<String>>> {
    if targets.is_empty() {
        return Ok(None);
    }
    let ws = Workspace::load(layout)?;
    let mut ids = BTreeSet::new();
    for target in targets {
        let selected = if pin {
            crate::pin::select(&ws, layout, cwd, target).map(|(subjects, _)| subjects)
        } else {
            ws.select(layout, cwd, std::slice::from_ref(target))
        };
        match selected {
            Ok(knowledge) => {
                ids.extend(knowledge.iter().map(|p| p.id.clone()));
                ids.extend(knowledge.iter().flat_map(|p| p.dependencies()));
            }
            Err(Error::NotFound(_)) => {
                ids.insert(target.clone());
                // A peer may know an ID we have yet to discover. IDs cannot contain `#`.
                if pin && let Some((id, _)) = target.split_once('#') {
                    ids.insert(id.to_owned());
                }
            }
            Err(other) => return Err(other),
        }
    }
    Ok(Some(ids))
}

fn open_peer(root: &Path, url: &str) -> Result<Peer<Record>> {
    if let Some(address) = url.strip_prefix("tls://") {
        let identity = super::tls_identity_from_env()?
            .ok_or_else(|| Error::Config("peer TLS: missing participant identity".into()))?;
        return Ok(Peer::tls(address, identity)?);
    }
    if let Some(address) = url.strip_prefix("tcp://") {
        return Ok(Peer::tcp(address)?);
    }
    if url.contains("://") {
        return Err(Error::Usage(format!("unsupported peer URL `{url}`")));
    }
    let dir = root.join(url);
    if !dir.join(DIR).is_dir() {
        return Err(Error::NoProject(dir));
    }
    Ok(Peer::local(Layout::ledger_at(&dir)))
}

pub(super) fn push(layout: &Layout, remote: Option<&str>) -> Result<SyncReport> {
    let mut wt = Worktree::open_history(layout, None)?;
    let config = &layout.config().config.remote;
    let remote = match remote {
        Some(remote) => config
            .get(remote)
            .ok_or_else(|| Error::NotFound(remote.into()))?,
        None if config.len() == 1 => config
            .values()
            .next()
            .ok_or_else(|| Error::Usage("no remote configured".into()))?,
        None => {
            return Err(Error::Usage(
                "choose a remote configured as remote.NAME.url".into(),
            ));
        }
    };
    let mut peer = open_peer(layout.root(), &remote.url)?;
    if peer
        .local_root()
        .and_then(|root| fs::canonicalize(root).ok())
        .is_some_and(|path| path == wt.store.root())
    {
        return Ok(SyncReport::default());
    }
    let selected = if bare(layout.root()) {
        wt.records.clone()
    } else {
        wt.records.select(wt.branch(), None)
    };
    let mut report = SyncReport::default();
    let mut missing = BTreeSet::new();
    for id in selected.parent_first() {
        let record = &selected[&id];
        if !record.adoption.objects().is_empty() {
            wt.fetch_objects(&record.adoption)?;
        }
        let result = peer.offer(id, &wt.store)?;
        report.records += usize::from(result.added);
        report.objects += result.objects;
        if !result.complete {
            missing.insert(format!("{} (objects unavailable)", record.id));
        }
    }
    for manifest in selected.branches().values() {
        peer.offer_branch(manifest)?;
    }
    for issue in wt.issues(&Workspace::load(layout)?) {
        if issue.code == "local-only" {
            missing.insert(format!("{} ({})", issue.id, issue.message));
        }
    }
    for hash in wt.current_heads().values().flatten() {
        let record = &wt.records[hash];
        if let Some(why) = &record.local_only {
            missing.insert(format!("{} ({why})", record.id));
        }
    }
    report.unshared = missing.into_iter().collect();
    Ok(report)
}

impl Worktree<'_> {
    pub(super) fn local_snapshots(
        &self,
        drop_history: bool,
    ) -> Result<Vec<(ObjectId, Option<ObjectKind>)>> {
        fn pinned_objects(
            pin: &state::PinRecord,
        ) -> impl Iterator<Item = (ObjectId, Option<ObjectKind>)> + '_ {
            let content = &pin.content;
            std::iter::once(state::snapshot_ref(content.snapshot, content.directory))
                .chain(
                    pin.evidence
                        .iter()
                        .map(|r| state::snapshot_ref(r.snapshot, r.directory)),
                )
                .map(|r| (r.digest, Some(r.kind)))
        }

        let mut retained = BTreeSet::new();
        if drop_history {
            // The current applied state already supplies storage-qualified roots.
            // Keep bases and unapplied branch tips that would otherwise be lost.
            let applied: BTreeSet<_> = self.view.applied.values().map(|a| a.record).collect();
            for name in self.branches() {
                let branch = self.branch_spec(&name)?;
                retained.extend(branch.seed.values().copied());
                retained.extend(
                    self.heads(&name, &branch.line)
                        .into_values()
                        .flatten()
                        .filter(|hash| !applied.contains(hash)),
                );
            }
        }
        let mut snapshots = Vec::new();
        for (&hash, snapshot) in &self.view.local_snapshots {
            if drop_history && !retained.contains(&hash) {
                continue;
            }
            snapshots.push((snapshot.0.digest, Some(snapshot.0.kind)));
            if let Some(state) = crate::adoption::local_execution(self.layout, hash)? {
                snapshots.extend(state.pins.values().flat_map(pinned_objects));
                for run in state.runs.values() {
                    snapshots.extend(run.grounds().map(|r| (r.digest, Some(r.kind))));
                }
            }
        }
        for (hash, record) in self.records.iter() {
            if drop_history && !retained.contains(hash) {
                continue;
            }
            if let Some(origin) = &record.derivation {
                snapshots.push((origin.snapshot, Some(ObjectKind::Blob)));
            }
            if let Some(Pins::Plain { claims }) = &record.adoption.pins {
                snapshots.extend(claims.values().flat_map(pinned_objects));
            }
            if let Some(SharedContent::Public {
                snapshot: plain,
                run,
            }) = &record.adoption.content
            {
                let kind = if plain.directory {
                    ObjectKind::Tree
                } else {
                    ObjectKind::Blob
                };
                snapshots.push((plain.object, Some(kind)));
                if let Some(run) = run {
                    if let Some(subject) = run.subject {
                        snapshots.push((subject, Some(kind)));
                    }
                    snapshots.extend(run.grounds().map(|r| (r.digest, Some(r.kind))));
                }
            }
        }
        Ok(snapshots)
    }

    pub(super) fn branches(&self) -> BTreeSet<String> {
        self.view
            .branches
            .keys()
            .cloned()
            .chain(self.records.values().map(|r| r.branch.clone()))
            .chain(self.records.branches().values().map(|m| m.name.clone()))
            .chain([MAIN.to_owned()])
            .filter(|name| !self.view.hidden_branches.contains(name))
            .collect()
    }

    fn branch_spec(&self, name: &str) -> Result<Branch> {
        self.branch_for_history(name, None)
    }

    fn branch_for_history(&self, name: &str, only: Option<&str>) -> Result<Branch> {
        if self.view.hidden_branches.contains(name) {
            return Err(Error::NotFound(name.into()));
        }
        if name == MAIN {
            return Ok(Branch::default());
        }
        let mut manifests = self.records.branches().iter().filter(|(line, m)| {
            m.name == name
                && self
                    .view
                    .branches
                    .get(name)
                    .is_none_or(|local| local.line == line.to_string())
        });
        if let Some((line, manifest)) = manifests.next() {
            if manifests.next().is_some() {
                return Err(Error::Conflict(format!(
                    "multiple branches are named `{name}`"
                )));
            }
            for (id, hash) in &manifest.seed {
                if only.is_some_and(|selected| selected != id) {
                    continue;
                }
                if self.records.get(hash).is_none_or(|r| &r.id != id) {
                    return Err(Error::Invalid(format!(
                        "missing branch seed for `{id}`; fetch branch `{name}`"
                    )));
                }
            }
            return Ok(Branch {
                name: name.to_owned(),
                line: line.to_string(),
                seed: manifest.seed.clone(),
            });
        }
        // A pre-manifest branch can only be switched to with its original local seed.
        let lines: BTreeSet<_> = self
            .records
            .values()
            .filter(|r| r.branch == name)
            .map(|r| &r.line)
            .collect();
        if lines.len() > 1 {
            return Err(Error::Conflict(format!(
                "multiple branches are named `{name}`"
            )));
        }
        if let Some(line) = lines.first()
            && self.heads(name, line).values().any(|heads| heads.len() > 1)
        {
            return Err(Error::Conflict(format!(
                "branch `{name}` has unresolved concurrent versions"
            )));
        }
        self.view
            .branches
            .get(name)
            .cloned()
            .ok_or_else(|| Error::NotFound(name.into()))
    }

    pub(super) fn create_branch(&mut self, name: &str) -> Result<()> {
        if !record::valid_name(name) || self.branches().contains(name) {
            return Err(Error::Usage(format!("invalid or existing branch `{name}`")));
        }
        let heads = self.current_heads();
        if heads
            .values()
            .any(|h| h.len() != 1 || self.records[&h[0]].kind == RecordKind::Conflict)
        {
            return Err(Error::Conflict(
                "resolve the current branch before creating a branch".into(),
            ));
        }
        let seed: BTreeMap<_, _> = heads
            .into_iter()
            .map(|(id, heads)| (id, heads[0]))
            .collect();
        let manifest = evidence_ledger::BranchManifest::new(name, seed.clone())?;
        let line = manifest.line()?.to_string();
        let saved_view = self.view.clone();
        self.view.hidden_branches.remove(name);
        self.view.branches.insert(
            name.to_owned(),
            Branch {
                name: name.to_owned(),
                line,
                seed,
            },
        );
        let mut tx = self.layout.journal().begin("branch")?;
        let result = (|| {
            self.stage_view(&mut tx)?;
            self.store.stage_manifest(&manifest, &mut tx)?;
            Ok(tx.commit()?)
        })();
        if result.is_err() {
            self.view = saved_view;
        }
        result
    }

    pub(super) fn delete_branch(&mut self, name: &str) -> Result<()> {
        if name == MAIN || name == self.branch() || !self.branches().contains(name) {
            return Err(Error::Usage(format!("cannot delete local branch `{name}`")));
        }
        self.view.branches.remove(name);
        self.view.hidden_branches.insert(name.to_owned());
        self.save_view()
    }

    pub(super) fn record_unresolved(&mut self, id: &str) -> Result<()> {
        let heads = self.current_heads();
        let Some(heads) = heads.get(id).filter(|heads| heads.len() > 1) else {
            return Ok(());
        };
        let parents = self.conflict_parents(heads);
        for parent in parents
            .iter()
            .copied()
            .chain(self.records.common_ancestor(&parents))
        {
            self.fetch_objects(&self.records[&parent].adoption.clone())?;
        }
        let record = merge::combine(
            &self.records,
            parents,
            &self.view.current.line,
            self.branch(),
            &self.store.object_store(),
            None,
        )?;
        self.author(record)?;
        Ok(())
    }

    pub(super) fn unresolved_markers(&self, knowledge: &Knowledge) -> bool {
        self.conflicts.get(&knowledge.id).is_some_and(|head| {
            [&knowledge.evid_path, &knowledge.subject_path]
                .iter()
                .any(|path| {
                    path.is_file()
                        && fs::read_to_string(path)
                            .is_ok_and(|s| conflict_markers(&s, &self.records[head]))
                })
        })
    }

    pub(super) fn has_conflict_markers(&self, id: &str, text: &str) -> bool {
        self.conflict(id)
            .is_ok_and(|(_, record)| conflict_markers(text, record))
    }

    pub(super) fn conflict(&self, id: &str) -> Result<(ObjectId, &Record)> {
        let heads = self.current_heads();
        if let Some([hash]) = heads.get(id).map(Vec::as_slice)
            && let Some(record) = self.records.get(hash)
            && record.kind == RecordKind::Conflict
        {
            return Ok((*hash, record));
        }
        Err(Error::Usage(format!(
            "no recorded conflict for `{id}`; run update first"
        )))
    }

    fn check_clean(&self, ws: &Workspace, id: &str) -> Result<()> {
        let Some(knowledge) = ws.get(id) else {
            if let Some(applied) = self.view.applied.get(id) {
                let record = &self.records[&applied.record];
                if !record.deleted {
                    return Err(Error::Conflict(format!(
                        "record or preserve local edits in {}",
                        record.path
                    )));
                }
            }
            return Ok(());
        };
        let previous = self.view.applied.get(id);
        let definition = knowledge.definition_text()?;
        if let Some(previous) = previous
            && self.records[&previous.record].definition == definition
            && self.records[&previous.record]
                .adoption
                .executable
                .zip(crate::snapshot::executable(&knowledge.subject_path))
                .is_none_or(|(recorded, disk)| recorded == disk)
            && (knowledge.definition.origin() != KnowledgeOrigin::Written
                || previous.disk.is_none()
                    && self.records[&previous.record].adoption == AcceptedSubject::default()
                || previous.object().is_some()
                    && previous.object()
                        == crate::snapshot::observed_disk(
                            self.layout,
                            &knowledge.subject_path,
                            None,
                        )?)
        {
            return Ok(());
        }
        Err(Error::Conflict(format!(
            "record or preserve local edits in {}",
            knowledge.evid_rel
        )))
    }

    pub(super) fn switch(&mut self, name: &str) -> Result<()> {
        if name == self.branch() {
            return Ok(());
        }
        let branch = self.branch_spec(name)?;
        let workspace = Workspace::load(self.layout)?;
        for id in self.view.applied.keys() {
            self.check_clean(&workspace, id)?;
        }
        let next = self.branch_heads(&branch);
        let old_only: Vec<_> = self
            .view
            .applied
            .keys()
            .filter(|id| !next.contains_key(*id))
            .cloned()
            .collect();
        if next
            .values()
            .any(|h| h.len() != 1 || self.records[&h[0]].kind == RecordKind::Conflict)
        {
            return Err(Error::Conflict(format!(
                "branch `{name}` has unresolved concurrent versions"
            )));
        }
        let saved_view = self.view.clone();
        let saved_store = self.store.clone();
        let result = (|| {
            let mut tx = self.layout.journal().begin("switch")?;
            self.store = self
                .store
                .clone()
                .with_objects(tx.objects(&self.store.object_store())?);
            for hash in next.values().flatten() {
                if !self.install_objects(&self.records[hash].clone())? {
                    return Err(Error::Invalid(format!(
                        "run update to get objects for {}",
                        self.records[hash].id
                    )));
                }
            }

            let mut locks = AdoptedSubjects::load(self.layout)?;
            self.view.current = branch;
            let mut targets = BTreeSet::new();
            for hash in next.values().flatten() {
                let entry = self.records[hash].clone();
                if !entry.deleted {
                    for path in [
                        self.layout.root().join(&entry.path),
                        subject_path(self.layout.root(), &entry)?,
                    ] {
                        if targets.iter().any(|other: &PathBuf| {
                            path.starts_with(other) || other.starts_with(&path)
                        }) {
                            return Err(Error::Conflict(format!(
                                "overlapping branch paths at {}",
                                path.display()
                            )));
                        }
                        targets.insert(path);
                    }
                }
                if self.applied(&entry.id) == Some(*hash) {
                    self.store
                        .stage_head(&self.view.current.line, &entry.id, *hash, &mut tx)?;
                    continue;
                }
                let restoration = if entry.deleted {
                    None
                } else {
                    self.read_version(*hash)?
                };
                if restoration.is_none() && entry.adoption.has_snapshot() {
                    return Err(Error::Conflict(format!(
                        "cannot restore {} on branch `{name}`",
                        entry.id
                    )));
                }
                self.stage_entry(
                    EntrySource::Existing(*hash),
                    &entry,
                    restoration,
                    &workspace,
                    &mut locks,
                    &mut tx,
                )?;
            }
            for id in old_only {
                let record = &self.records[&self.view.applied[&id].record];
                let path = self.layout.root().join(&record.path);
                if !crate::replay::safe_subject(self.layout.root(), &path)
                    || targets.contains(&path)
                {
                    return Err(Error::Conflict(format!(
                        "unsafe or occupied path {}",
                        path.display()
                    )));
                }
                if record.derivation.is_none() {
                    tx.stage_delete(&path);
                }
                locks.stage_remove(self.layout, &mut tx, &id)?;
                self.view.applied.remove(&id);
            }

            self.stage_view(&mut tx)?;
            Ok(tx.commit()?)
        })();
        if result.is_err() {
            self.view = saved_view;
            self.store = saved_store;
        }
        result
    }

    pub(super) fn merge_branch(&mut self, name: &str) -> Result<Vec<SyncIssue>> {
        if name == self.branch() {
            return Err(Error::Usage("cannot merge the current branch".into()));
        }
        let branch = self.branch_spec(name)?;
        let current = self.current_heads();
        let workspace = Workspace::load(self.layout)?;
        let mut tx = self.layout.journal().begin("merge")?;
        let objects = tx.objects(&self.store.object_store())?;
        self.store = self.store.clone().with_objects(objects);
        let mut lock = AdoptedSubjects::load(self.layout)?;
        let mut issues = Vec::new();
        let mut paths = BTreeSet::new();
        for (id, mut parents) in self.heads(name, &branch.line) {
            self.check_clean(&workspace, &id)?;
            let previous = current.get(&id).cloned().unwrap_or_default();
            if parents.iter().all(|parent| {
                self.records
                    .ancestors(previous.iter().copied())
                    .contains(parent)
            }) {
                continue;
            }
            parents.extend(previous);
            parents.sort_unstable();
            parents.dedup();
            for hash in parents
                .iter()
                .copied()
                .chain(self.records.common_ancestor(&parents))
            {
                self.fetch_objects(&self.records[&hash].adoption.clone())?;
            }
            let comparison = self.compare_derived(&parents)?;
            let entry = merge::combine(
                &self.records,
                parents,
                &self.view.current.line,
                self.branch(),
                &self.store.object_store(),
                comparison.preferred(),
            )?;
            let hash = self.store.stage_authored(
                &self.records,
                &entry.clone().for_publication(self.layout)?,
                &mut tx,
            )?;
            if entry.kind == RecordKind::Conflict {
                issue(
                    &mut issues,
                    &id,
                    "conflict",
                    &format!("unresolved {}", entry.conflicts.join(", ")),
                );
                continue;
            }
            for path in [
                self.layout.root().join(&entry.path),
                subject_path(self.layout.root(), &entry)?,
            ] {
                if paths
                    .iter()
                    .any(|other: &PathBuf| other.starts_with(&path) || path.starts_with(other))
                {
                    return Err(Error::Conflict(format!(
                        "overlapping merge paths at {}",
                        path.display()
                    )));
                }
                paths.insert(path);
            }
            if entry.needs_run {
                issue(
                    &mut issues,
                    &id,
                    "needs-run",
                    "the merged production requires a new observation",
                );
            }
            let restoration = self.restore_record(hash, &entry)?;
            if !entry.deleted && restoration.is_none() && entry.adoption.has_snapshot() {
                return Err(Error::Conflict(format!(
                    "cannot restore merged subject for {id}"
                )));
            }
            self.stage_entry(
                EntrySource::Existing(hash),
                &entry,
                restoration,
                &workspace,
                &mut lock,
                &mut tx,
            )?;
        }

        self.stage_view(&mut tx)?;
        tx.commit()?;
        Ok(issues)
    }

    pub(super) fn revert(
        &mut self,
        id: &str,
        version: Option<&str>,
        now: Timestamp,
    ) -> Result<ObjectId> {
        self.check_clean(&Workspace::load(self.layout)?, id)?;
        let current = self.current_heads();
        let latest = current.get(id).ok_or_else(|| Error::NotFound(id.into()))?;
        let [head] = latest.as_slice() else {
            return Err(Error::Conflict(format!("{id} has concurrent versions")));
        };
        let prior = if let Some(version) = version {
            self.version(id, version)?
        } else {
            let entry = &self.records[head];
            entry
                .ancestor
                .or_else(|| entry.parents.first().copied())
                .ok_or_else(|| Error::Usage(format!("{id} has no previous version")))?
        };
        self.adopt_version(prior, *head, RecordKind::Revert, now, false)
    }

    pub(super) fn adopt_version(
        &mut self,
        version: ObjectId,
        parent: ObjectId,
        kind: RecordKind,
        now: Timestamp,
        explicit: bool,
    ) -> Result<ObjectId> {
        let mut entry = self.records[&version].clone();
        if entry.kind == RecordKind::Conflict || !self.install_objects(&entry)? {
            return Err(Error::Invalid(format!(
                "version {} cannot be restored",
                version.short()
            )));
        }
        entry.parents = vec![parent];
        entry.kind = kind;
        entry.clear_derived();
        entry.at = Some(now);
        entry
            .author
            .clone_from(&self.layout.config().config.user.name);
        entry.branch.clone_from(&self.view.current.name);
        entry.line.clone_from(&self.view.current.line);
        entry.conflicts.clear();
        entry.ancestor = None;
        let snapshot = if entry.deleted {
            None
        } else if let Some(snapshot) = self.read_version(version)? {
            if entry
                .adoption
                .public_run()
                .is_some_and(|run| run.subject != Some(snapshot.snapshot.digest))
            {
                return Err(Error::Invalid(
                    "production inputs refer to a different snapshot".into(),
                ));
            }
            Some(snapshot)
        } else if entry.adoption.content.is_some() {
            return Err(Error::Invalid(format!(
                "version {} cannot be restored",
                version.short()
            )));
        } else {
            None
        };
        let hash = self.apply_entry(
            EntrySource::Authored { explicit },
            &entry,
            snapshot,
            &Workspace::load(self.layout)?,
        )?;
        self.records = self.store.records()?;
        self.records.open_payloads(|r| r.opened(self.layout))?;
        Ok(hash)
    }

    pub(super) fn version(&self, id: &str, prefix: &str) -> Result<ObjectId> {
        let prefix = prefix
            .strip_prefix("sha256:")
            .unwrap_or(prefix)
            .to_ascii_lowercase();
        if prefix.is_empty() || !prefix.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::Usage(format!("invalid version `{prefix}`")));
        }
        let matched: Vec<_> = self
            .records
            .iter()
            .filter(|(hash, r)| r.id == id && hash.to_hex().starts_with(&prefix))
            .map(|(hash, _)| *hash)
            .collect();
        match matched.as_slice() {
            [id] => Ok(*id),
            [] => Err(Error::NotFound(format!("{id}@{prefix}"))),
            _ => Err(Error::Usage(format!(
                "ambiguous version `{prefix}` for {id}"
            ))),
        }
    }

    pub(super) fn log(&self, id: &str, branch: Option<&str>, all: bool) -> Result<Vec<ObjectId>> {
        let branch = if let Some(branch) = branch {
            self.branch_for_history(branch, Some(id))?
        } else {
            self.view.current.clone()
        };
        let reachable = if all {
            self.records
                .iter()
                .filter(|(_, r)| r.id == id)
                .map(|(hash, _)| *hash)
                .collect()
        } else {
            let heads = self.heads(&branch.name, &branch.line);
            self.records.ancestors(
                heads
                    .get(id)
                    .into_iter()
                    .flatten()
                    .copied()
                    .chain(branch.seed.get(id).copied()),
            )
        };
        if reachable.is_empty() {
            return Err(Error::NotFound(id.into()));
        }
        let mut order = self.records.parent_first();
        order.retain(|id| reachable.contains(id));
        order.reverse();
        Ok(order)
    }

    pub(super) fn default_version(&self, id: &str) -> Result<ObjectId> {
        match self.current_heads().get(id).map(Vec::as_slice) {
            Some([one]) => Ok(*one),
            Some(_) => Err(Error::Conflict(format!("{id} has concurrent versions"))),
            None => Err(Error::NotFound(id.into())),
        }
    }

    pub(super) fn resolve_markers(&mut self, id: &str) -> Result<()> {
        let (_, conflict) = self.conflict(id)?;
        let conflict = conflict.clone();
        self.check_clean(&Workspace::load(self.layout)?, id)?;
        let on_disk = self
            .applied(id)
            .and_then(|hash| self.records.get(&hash))
            .cloned();
        let path = self
            .layout
            .root()
            .join(on_disk.as_ref().map_or(&conflict.path, |r| &r.path));
        if !crate::replay::safe_subject(self.layout.root(), &path) {
            return Err(Error::Conflict(format!("unsafe path {}", path.display())));
        }
        if on_disk.is_none() && path.exists() {
            return Err(Error::Conflict(format!(
                "{} already exists",
                path.display()
            )));
        }
        let mut tx = self.layout.journal().begin("resolve")?;
        let mut staged = false;
        if conflict.derivation.is_some() && conflict.conflicts.iter().any(|f| f != "subject") {
            return Err(Error::Usage(
                "resolve the definition in its template or use resolve --take".into(),
            ));
        }
        if conflict.conflicts.iter().any(|field| field != "subject") {
            let mut text = String::new();
            for parent in &conflict.parents {
                text.push_str(&format!("# <<<<<<< evidence {}\n", parent.short()));
                for line in self.records[parent].definition.lines() {
                    text.push_str("# ");
                    text.push_str(line);
                    text.push('\n');
                }
                text.push_str("# >>>>>>>\n");
            }
            text.push_str(&conflict.definition);
            tx.stage_bytes(&path, text.as_bytes())?;
            staged = true;
        }
        if conflict.conflicts.iter().any(|field| field == "subject") {
            let mut text = String::new();
            let subject = subject_path(self.layout.root(), on_disk.as_ref().unwrap_or(&conflict))?;
            if !crate::replay::safe_subject(self.layout.root(), &subject) {
                tx.abort();
                return Err(Error::Conflict(format!(
                    "unsafe path {}",
                    subject.display()
                )));
            }
            for parent in &conflict.parents {
                if !self.fetch_objects(&self.records[parent].adoption.clone())?
                    || self.records[parent].adoption.public_snapshot().is_none()
                {
                    tx.abort();
                    return Err(Error::Usage(
                        "use resolve --take for locked, binary, or directory snapshots".into(),
                    ));
                }
                let plain = self.records[parent]
                    .adoption
                    .public_snapshot()
                    .ok_or_else(|| Error::Invalid("missing snapshot".into()))?;
                let body = super::inspect::plain_text(&self.store.object_store(), plain)?
                    .ok_or_else(|| {
                        Error::Usage("use resolve --take for binary or directory snapshots".into())
                    })?;
                text.push_str(&format!(
                    "<<<<<<< evidence {}\n{body}\n>>>>>>>\n",
                    parent.short()
                ));
            }
            if conflict.derivation.is_none() && !path.exists() && !staged {
                tx.stage_bytes(&path, conflict.definition.as_bytes())?;
            }
            tx.stage_bytes(&subject, text.as_bytes())?;
            staged = true;
        }
        if staged {
            Ok(tx.commit()?)
        } else {
            tx.abort();
            Err(Error::Usage("use resolve --take for this conflict".into()))
        }
    }
}

#[cfg(test)]
#[path = "tests/worktree.rs"]
mod tests;
