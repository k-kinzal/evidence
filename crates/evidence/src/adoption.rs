//! Git-shared pins and snapshot references, with worktree-private execution state.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::Read as _;
use std::path::{Path, PathBuf};

use evidence_ledger::Visibility;
use evidence_ledger::confidentiality::ScopedKey;
use evidence_ledger::journal::Transaction;
use evidence_ledger::objects::{ObjectId, ObjectRef};
use serde::{Deserialize, Serialize};

use crate::format;
use crate::history::LocatedSource;
use crate::layout::Layout;
use crate::protection;
use crate::state::{
    ConfidentialSnapshot, PendingSnapshot, PendingSource, PinRecord, PublicSnapshot, RunRecord,
    SnapshotStorage, State, snapshot_ref,
};
use crate::{Error, Knowledge, Result};

const STATE_ENC_PREFIX: &[u8] = b"EVENC1";

/// Active head metadata used for Ledger ID resolution and move tracking.
#[derive(Clone, Debug)]
pub(crate) struct HeadMeta {
    pub(crate) id: String,
    pub(crate) path: String,
    pub(crate) definition_hash: Option<ObjectId>,
    pub(crate) explicit_id: Option<String>,
}

#[derive(Default, Debug)]
pub(crate) struct AdoptedSubjects {
    entries: BTreeMap<String, AcceptedSubject>,
    heads: Vec<HeadMeta>,
    /// Last adopted derived definitions grouped by template, available to read-only discovery.
    pub(crate) members: BTreeMap<String, Vec<RecordedMember>>,
    /// Keep checkout contents opaque, including when membership ends and bytes remain on disk.
    pub(crate) member_directories: BTreeSet<std::path::PathBuf>,
    by_path: BTreeMap<String, String>,
    by_explicit: BTreeMap<String, String>,
    /// Ids whose accepted definition is shared unsealed.
    public_definitions: BTreeSet<String>,
    pub(crate) staged_public: BTreeMap<String, ObjectRef>,
}

#[derive(Debug)]
pub(crate) struct RecordedMember {
    pub(crate) path: String,
    pub(crate) definition: String,
    pub(crate) origin: crate::Derivation,
}

/// How an accepted subject's content is shared or restored across participants.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum SharedContent {
    /// Publicly shareable plaintext snapshot, with optional public command inputs.
    Public {
        snapshot: PublicSnapshot,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        run: Option<RunRecord>,
    },
    /// Confidential snapshot encrypted under a DEK dual-wrapped for master key and exact inputs.
    Confidential(ConfidentialSnapshot),
    /// Reacquirable from an external source via a command locator and optional verification proof.
    Located(LocatedSource),
}

impl SharedContent {
    pub(crate) fn public_snapshot(&self) -> Option<PublicSnapshot> {
        match self {
            Self::Public { snapshot, .. } => Some(*snapshot),
            _ => None,
        }
    }

    pub(crate) fn public_run(&self) -> Option<&RunRecord> {
        match self {
            Self::Public { run, .. } => run.as_ref(),
            _ => None,
        }
    }

    pub(crate) fn confidential(&self) -> Option<&ConfidentialSnapshot> {
        match self {
            Self::Confidential(snapshot) => Some(snapshot),
            _ => None,
        }
    }

    pub(crate) fn located(&self) -> Option<&LocatedSource> {
        match self {
            Self::Located(source) => Some(source),
            _ => None,
        }
    }
}

mod wire;

#[derive(Clone, Debug, Default)]
pub(crate) struct AcceptedSubject {
    pub(crate) content: Option<SharedContent>,
    pub(crate) pins: Option<Pins>,
    pub(crate) executable: Option<bool>,
    pub(super) flat_encoding: bool,
}

impl PartialEq for AcceptedSubject {
    fn eq(&self, other: &Self) -> bool {
        self.content == other.content
            && self.pins == other.pins
            && self.executable == other.executable
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "storage", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Pins {
    Plain { claims: BTreeMap<String, PinRecord> },
    Encrypted { key: ObjectId, object: ObjectId },
}

impl AcceptedSubject {
    pub(crate) fn public_snapshot(&self) -> Option<PublicSnapshot> {
        self.content
            .as_ref()
            .and_then(SharedContent::public_snapshot)
    }

    pub(crate) fn public_run(&self) -> Option<&RunRecord> {
        self.content.as_ref().and_then(SharedContent::public_run)
    }

    /// An edit or pin can retain a result whose producing method used other inputs.
    pub(crate) fn include_inputs(&self, owner: &str, ids: &mut BTreeSet<String>) {
        if let Some(replay) = self.confidential() {
            ids.extend(replay.inputs.iter().cloned());
        }
        if let Some(run) = self.public_run() {
            ids.extend(run.inputs.values().map(|input| input.id.clone()));
        }
        ids.remove(owner);
    }

    pub(crate) fn confidential(&self) -> Option<&ConfidentialSnapshot> {
        self.content.as_ref().and_then(SharedContent::confidential)
    }

    pub(crate) fn located(&self) -> Option<&LocatedSource> {
        self.content.as_ref().and_then(SharedContent::located)
    }

    pub(crate) fn has_snapshot(&self) -> bool {
        matches!(
            self.content,
            Some(SharedContent::Public { .. } | SharedContent::Confidential(_))
        )
    }

    pub(crate) fn objects(&self) -> Vec<evidence_ledger::ObjectRoot> {
        use evidence_ledger::ObjectRoot;

        let mut objects = Vec::new();
        match &self.content {
            Some(SharedContent::Public { snapshot, .. }) => {
                objects.push(ObjectRoot::public(
                    snapshot.object,
                    crate::plain::snapshot_kind(*snapshot),
                ));
            }
            Some(SharedContent::Confidential(snapshot)) => {
                objects.push(ObjectRoot::confidential(snapshot.object));
            }
            Some(SharedContent::Located(_)) | None => {}
        }
        if let Some(Pins::Encrypted { object, .. }) = self.pins {
            objects.push(ObjectRoot::confidential(object));
        }
        objects
    }
}

impl AdoptedSubjects {
    pub(crate) fn id_for_path(&self, rel: &str) -> Option<&str> {
        self.by_path.get(rel).map(String::as_str)
    }

    pub(crate) fn id_for_explicit(&self, explicit_id: &str) -> Option<&str> {
        self.by_explicit.get(explicit_id).map(String::as_str)
    }

    /// Finds an active head whose previous `.evid` path disappeared from disk and whose
    /// definition digest (or explicit alias `id`) matches the newly located file.
    pub(crate) fn match_moved(
        &self,
        definition_hash: ObjectId,
        explicit_id: Option<&str>,
        active_paths: &HashSet<String>,
        claimed_ids: &HashSet<String>,
    ) -> Option<String> {
        let mut matches = self.heads.iter().filter(|meta| {
            !active_paths.contains(&meta.path)
                && !claimed_ids.contains(&meta.id)
                && (meta.definition_hash == Some(definition_hash)
                    || explicit_id.is_some() && meta.explicit_id.as_deref() == explicit_id)
        });
        let first = matches.next()?;
        if matches.next().is_some() {
            return None;
        }
        Some(first.id.clone())
    }

    pub(crate) fn entry(&self, id: &str) -> AcceptedSubject {
        self.entries.get(id).cloned().unwrap_or_default()
    }

    pub(crate) fn replace(&mut self, id: &str, entry: AcceptedSubject) {
        if self.entry(id) != entry {
            if entry == AcceptedSubject::default() {
                self.entries.remove(id);
            } else {
                self.entries.insert(id.to_owned(), entry);
            }
        }
    }

    pub(crate) fn load(layout: &Layout) -> Result<Self> {
        Self::from_heads(
            layout,
            layout
                .ledger()
                .accepted_heads(&crate::history::current_line(layout)?)?,
        )
    }

    pub(crate) fn for_id(layout: &Layout, id: &str) -> Result<Self> {
        let ledger = layout.ledger();
        let head = ledger.accepted_head(&crate::history::current_line(layout)?, id)?;
        Self::from_heads(layout, head.map(|hash| (id.to_owned(), hash)))
    }

    fn from_heads(
        layout: &Layout,
        heads: impl IntoIterator<Item = (String, ObjectId)>,
    ) -> Result<Self> {
        let ledger = layout.ledger();
        let mut subjects = Self::default();
        for (id, hash) in heads {
            let record = ledger
                .record(hash)?
                .ok_or_else(|| Error::Invalid(format!("missing adopted record {hash}")))?;
            if record.id != id {
                return Err(Error::Invalid(format!("incorrect head for {id}")));
            }
            if record.deleted && !id.starts_with(crate::derivation::MEMBER_PREFIX) {
                continue;
            }
            let record = record.opened(layout)?.unwrap_or(record);
            if record.derivation.is_some()
                && let Some(path) =
                    format::document::definition_in(&record.definition).and_then(|doc| {
                        crate::history::subject_relative(
                            Path::new(&record.path),
                            doc.get("subject")?.as_str()?,
                        )
                    })
            {
                let dir = layout.root().join(path);
                if dir.is_dir() {
                    subjects.member_directories.insert(dir);
                }
            }
            if !record.deleted {
                if record.envelope.is_none() {
                    subjects.public_definitions.insert(id.clone());
                }
                if record.derivation.is_none() {
                    let definition_hash = record.definition_revision();
                    let explicit_id = if definition_hash.is_some() {
                        format::document::definition_in(&record.definition).and_then(|doc| {
                            let declaring = match doc.get("each") {
                                Some(each) => each.as_table()?,
                                None => &doc,
                            };
                            declaring.get("id")?.as_str().map(str::to_owned)
                        })
                    } else {
                        None
                    };
                    subjects.by_path.insert(record.path.clone(), id.clone());
                    if let Some(alias) = &explicit_id {
                        subjects.by_explicit.insert(alias.clone(), id.clone());
                    }
                    subjects
                        .by_explicit
                        .entry(id.clone())
                        .or_insert_with(|| id.clone());
                    subjects.heads.push(HeadMeta {
                        id: id.clone(),
                        path: record.path.clone(),
                        definition_hash,
                        explicit_id,
                    });
                }
                if let Some(origin) = record.derivation {
                    subjects
                        .members
                        .entry(origin.template.clone())
                        .or_default()
                        .push(RecordedMember {
                            path: record.path,
                            definition: record.definition,
                            origin,
                        });
                }
                if record.adoption != AcceptedSubject::default() {
                    subjects.entries.insert(id, record.adoption);
                }
            }
        }
        Ok(subjects)
    }

    pub(crate) fn state(&self, layout: &Layout, id: &str) -> Result<State, String> {
        let entry = self.entries.get(id);
        let auth = context(id, entry).map_err(|e| e.to_string())?;
        if let Some(mut state) = read_local(layout, id, &auth)? {
            // The lock is authoritative even if a worktree has a cached baseline.
            if let Some(Pins::Plain { claims }) = entry.and_then(|e| e.pins.as_ref()) {
                for (key, pin) in claims {
                    state.pins.entry(key.clone()).or_insert_with(|| pin.clone());
                }
            }
            if let Some(entry) = entry {
                entry.mark_locked(layout, &mut state);
            }
            return Ok(state);
        }
        let Some(entry) = entry else {
            return Ok(State::default());
        };
        let mut state = State {
            pending: entry.pending(&auth),
            ..State::default()
        };
        match &entry.pins {
            Some(Pins::Plain { claims }) => state.pins.clone_from(claims),
            Some(Pins::Encrypted { key, object }) => {
                let scoped = layout
                    .key()
                    .and_then(|master| ScopedKey::record_field(master, "pins").ok())
                    .filter(|scoped| scoped.id() == *key);
                if let Some(scoped) = scoped {
                    let mut bytes = Vec::new();
                    layout
                        .shared_objects()
                        .open(Visibility::Confidential, object)
                        .and_then(|mut reader| {
                            reader.read_to_end(&mut bytes).map_err(|e| {
                                evidence_ledger::objects::Error::Io {
                                    path: path(layout),
                                    source: e,
                                }
                            })
                        })
                        .map_err(|e| e.to_string())?;
                    let clear = scoped
                        .open(id.as_bytes(), &bytes)
                        .map_err(|e| e.to_string())?;
                    state.pins = serde_json::from_slice(&clear).map_err(|e| e.to_string())?;
                } else {
                    state.pins_locked = true;
                }
            }
            None => {}
        }
        Ok(state)
    }

    pub(crate) fn pending(&self, id: &str) -> Result<Option<PendingSnapshot>> {
        let Some(entry) = self.entries.get(id) else {
            return Ok(None);
        };
        Ok(entry.pending(&context(id, Some(entry))?))
    }

    pub(crate) fn shared(&self, id: &str) -> Option<SharedContent> {
        self.entries.get(id).and_then(|entry| entry.content.clone())
    }

    /// Stages the private state and updates the in-memory adoption entry in a single transaction.
    pub(crate) fn stage_state(
        &mut self,
        layout: &Layout,
        tx: &mut Transaction,
        knowledge: &Knowledge,
        state: &State,
        shared: Option<SharedContent>,
        executable: Option<bool>,
    ) -> Result<()> {
        let id = knowledge.id.as_str();
        let prior = self.state(layout, id).map_err(Error::Invalid)?;
        let previous = self.entries.get(id);
        let producer = knowledge.definition.subject_producer();
        let has_reproduce = producer
            .and_then(|(_, _, cmd)| cmd)
            .is_some_and(format::Command::has_reproduce);
        let content = match shared {
            Some(SharedContent::Public { .. } | SharedContent::Confidential(_))
                if has_reproduce =>
            {
                None
            }
            Some(SharedContent::Public { snapshot, .. }) => {
                let run = producer.and_then(|(_, current, cmd)| {
                    cmd?;
                    let cmd_name = state
                        .content
                        .as_ref()?
                        .command
                        .as_deref()
                        .unwrap_or(current);
                    let mut run = state.adopted_run(cmd_name)?.clone();
                    if run.subject.is_none()
                        || run.subject_storage != Some(SnapshotStorage::Plain)
                        || run
                            .inputs
                            .values()
                            .any(|input| input.storage != Some(SnapshotStorage::Plain))
                    {
                        return None;
                    }
                    run.run = None;
                    run.locator.clear();
                    if let Some(execution) = &mut run.execution {
                        execution.previous = execution
                            .previous
                            .take()
                            .filter(|c| c.storage == SnapshotStorage::Plain);
                    }
                    Some(run)
                });
                Some(SharedContent::Public { snapshot, run })
            }
            other => other,
        };
        let next_plain = content.as_ref().and_then(SharedContent::public_snapshot);
        let pins = if let Some(previous) = previous
            && (state.pins_locked
                || prior.pins == state.pins
                    && (previous.public_snapshot() == next_plain
                        || !matches!(previous.pins, Some(Pins::Plain { .. }))))
        {
            previous.pins.clone()
        } else {
            let mut checked = BTreeMap::new();
            publish_pins(
                layout,
                id,
                &knowledge.definition,
                &state.pins,
                &self.public_definitions,
                |target_id, snapshot| {
                    if self.staged_public.get(target_id) == Some(&snapshot) {
                        return true;
                    }
                    let object = checked.entry(target_id.to_owned()).or_insert_with(|| {
                        let plain = if target_id == id {
                            next_plain
                        } else {
                            self.entries
                                .get(target_id)
                                .and_then(AcceptedSubject::public_snapshot)
                                .or_else(|| {
                                    Self::for_id(layout, target_id)
                                        .ok()?
                                        .entry(target_id)
                                        .public_snapshot()
                                })
                        }?;
                        crate::plain::snapshot_object(layout, plain).ok()
                    });
                    *object == Some(snapshot)
                },
            )?
        };
        let pins = if matches!(pins, Some(Pins::Plain { .. }))
            && (next_plain.is_none() || has_reproduce)
        {
            None
        } else {
            pins
        };
        let executable = executable.or_else(|| previous.and_then(|entry| entry.executable));
        let entry = AcceptedSubject {
            content,
            pins,
            executable,
            ..Default::default()
        };
        let next = (entry != AcceptedSubject::default()).then_some(entry);
        if previous != next.as_ref() {
            if let Some(entry) = next {
                self.entries.insert(id.to_owned(), entry);
            } else {
                self.entries.remove(id);
            }
        }
        stage_private_state(layout, tx, id, &context(id, self.entries.get(id))?, state)
    }

    /// Stages restored state against the current lock entry without changing the lock.
    pub(crate) fn stage_restored_state(
        &self,
        layout: &Layout,
        tx: &mut Transaction,
        id: &str,
        state: &State,
    ) -> Result<()> {
        stage_private_state(layout, tx, id, &context(id, self.entries.get(id))?, state)
    }

    pub(crate) fn stage_remove(
        &mut self,
        layout: &Layout,
        tx: &mut Transaction,
        id: &str,
    ) -> Result<()> {
        tx.stage_index(&layout.index(), "state", id, None)?;
        self.entries.remove(id);
        Ok(())
    }
}

impl AcceptedSubject {
    fn pending(&self, auth: &[u8]) -> Option<PendingSnapshot> {
        let source = match &self.content {
            Some(SharedContent::Public { snapshot, run }) => PendingSource::Public {
                snapshot: *snapshot,
                run: run.clone(),
            },
            Some(SharedContent::Confidential(snapshot)) => {
                PendingSource::Confidential(snapshot.clone())
            }
            Some(SharedContent::Located(_)) | None => return None,
        };
        Some(PendingSnapshot {
            lock_revision: ObjectId::of(auth),
            source,
        })
    }

    fn mark_locked(&self, layout: &Layout, state: &mut State) {
        if state.pins.is_empty()
            && let Some(Pins::Encrypted { key, .. }) = self.pins
        {
            let matches_key = layout
                .key()
                .and_then(|master| ScopedKey::record_field(master, "pins").ok())
                .is_some_and(|scoped| scoped.id() == key);
            state.pins_locked = !matches_key;
        }
    }
}

fn path(layout: &Layout) -> PathBuf {
    layout.ledger().root().join("heads")
}

fn context(id: &str, entry: Option<&AcceptedSubject>) -> Result<Vec<u8>> {
    let mut auth = b"evidence-worktree-state/v1\0".to_vec();
    auth.extend(ObjectId::of(id.as_bytes()).as_bytes());
    auth.extend(ObjectId::of(&serde_json::to_vec(&entry).map_err(json_error)?).as_bytes());
    Ok(auth)
}

fn stage_private_state(
    layout: &Layout,
    tx: &mut Transaction,
    id: &str,
    auth: &[u8],
    state: &State,
) -> Result<()> {
    let value = encode_state(layout, auth, state)?;
    tx.stage_index(&layout.index(), "state", id, Some(&value))?;
    Ok(())
}

fn encode_state(layout: &Layout, auth: &[u8], state: &State) -> Result<Vec<u8>> {
    let payload = serde_json::to_vec(state).map_err(json_error)?;
    let mut value = ObjectId::of(auth).as_bytes().to_vec();
    if layout.config().config.store.encryption_enabled() {
        let key = layout
            .key()
            .ok_or_else(|| Error::Invalid("project key unavailable".into()))?;
        let scoped = ScopedKey::local_state(key)?;
        let cipher = scoped.seal(auth, &payload)?;
        value.extend_from_slice(STATE_ENC_PREFIX);
        value.extend_from_slice(&cipher);
    } else {
        value.extend_from_slice(&payload);
    }
    Ok(value)
}

fn read_local(layout: &Layout, id: &str, auth: &[u8]) -> Result<Option<State>, String> {
    let cached = layout.index().get("state", id).map_err(|e| e.to_string())?;
    decode_state(layout, cached.as_deref(), auth)
}

fn decode_state(
    layout: &Layout,
    cached: Option<&[u8]>,
    auth: &[u8],
) -> Result<Option<State>, String> {
    let Some(payload) = cached.and_then(|v| v.strip_prefix(&ObjectId::of(auth).as_bytes()[..]))
    else {
        return Ok(None);
    };
    if let Some(cipher) = payload.strip_prefix(STATE_ENC_PREFIX) {
        layout
            .key()
            .map(|key| protection::open_state(key, auth, cipher))
            .transpose()
    } else if payload.starts_with(b"{") {
        serde_json::from_slice(payload)
            .map(Some)
            .map_err(|e| e.to_string())
    } else {
        Err("invalid local worktree state encoding".into())
    }
}

fn execution_context(hash: ObjectId) -> Vec<u8> {
    [b"evidence-local-execution/v1\0".as_slice(), hash.as_bytes()].concat()
}

/// A local snapshot or a locator cannot transport the observation. Keep the
/// selected run and its manual judgments under this immutable ID, with worktree protection.
/// Never copy failed attempts, unrelated commands or a local comparison verdict.
pub(crate) fn stage_execution(
    layout: &Layout,
    tx: &mut Transaction,
    hash: ObjectId,
    object: ObjectRef,
    state: &State,
) -> Result<()> {
    let Some(content) = state.content.as_ref().filter(|c| c.object() == object) else {
        return Ok(());
    };
    let Some(name) = content.command.as_ref() else {
        return Ok(());
    };
    let Some(run) = state.adopted_run(name) else {
        return Ok(());
    };
    let selected = State {
        definition_source: state.definition_source.clone(),
        content: Some(content.clone()),
        previous_subject: state.previous_subject.clone(),
        previous_locator: state.previous_locator.clone(),
        pins: state.pins.clone(),
        runs: BTreeMap::from([(name.clone(), run.clone())]),
        ..State::default()
    };
    let value = encode_state(layout, &execution_context(hash), &selected)?;
    tx.stage_index(
        &layout.index(),
        "execution",
        &hash.to_string(),
        Some(&value),
    )?;
    Ok(())
}

pub(crate) fn local_execution(layout: &Layout, hash: ObjectId) -> Result<Option<State>> {
    let cached = layout.index().get("execution", &hash.to_string())?;
    decode_state(layout, cached.as_deref(), &execution_context(hash)).map_err(Error::Invalid)
}

fn publish_pins(
    layout: &Layout,
    subject: &str,
    file: &format::Definition,
    pins: &BTreeMap<String, PinRecord>,
    public_definitions: &BTreeSet<String>,
    mut published: impl FnMut(&str, ObjectRef) -> bool,
) -> Result<Option<Pins>> {
    if pins.is_empty() {
        return Ok(None);
    }
    let written: BTreeSet<String> = file
        .claims()
        .into_iter()
        .map(crate::format::EvidenceEntry::key)
        .collect();
    let public = pins.iter().all(|(key, pin)| {
        written.contains(key)
            && pin.content.storage == Some(SnapshotStorage::Plain)
            && published(
                subject,
                snapshot_ref(pin.content.snapshot, pin.content.directory),
            )
            && pin
                .selected
                .iter()
                .all(|t| public_definitions.contains(&t.id))
            && pin.evidence.iter().all(|reference| {
                reference.storage == Some(SnapshotStorage::Plain)
                    && reference
                        .target_id
                        .as_deref()
                        .or_else(|| reference.key.split([':', '#', '@']).next())
                        .is_some_and(|id| {
                            published(id, snapshot_ref(reference.snapshot, reference.directory))
                        })
            })
    });
    if public {
        let mut claims = pins.clone();
        for pin in claims.values_mut() {
            pin.anchor = None;
            pin.recorded_by = None;
            pin.run = None;
        }
        return Ok(Some(Pins::Plain { claims }));
    }
    let Some(key) = layout.key() else {
        return Ok(None);
    };
    let scoped = ScopedKey::record_field(key, "pins")?;
    let payload = serde_json::to_vec(&pins).map_err(json_error)?;
    let encrypted = scoped.seal(subject.as_bytes(), &payload)?;
    let object = layout
        .shared_objects()
        .put(Visibility::Confidential, encrypted.as_slice())?;
    Ok(Some(Pins::Encrypted {
        key: scoped.id(),
        object,
    }))
}

fn json_error(error: serde_json::Error) -> Error {
    Error::Io {
        path: PathBuf::from("adopted subject"),
        source: error.into(),
    }
}
