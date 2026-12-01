//! Git-shared pins and snapshot references, with worktree-private execution state.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read as _;
use std::path::{Path, PathBuf};

use evidence_ledger::Domain;
use evidence_ledger::objects::ObjectId;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::format::{
    self, PendingSnapshot, PinRecord, PlainSnapshot, ReplayState, SnapshotStorage, State, document,
};
use crate::layout::Layout;
use crate::protection::{self, SharedSnapshots};
use crate::{Error, Result};
use evidence_ledger::journal::Transaction;

const PIN_CONTEXT: &[u8] = b"evidence-pin-lock/v1\0";

#[derive(Default, Debug)]
pub(crate) struct AdoptedSubjects {
    entries: BTreeMap<String, AcceptedSubject>,
    aliases: BTreeMap<String, String>,
    pub(crate) staged_public: BTreeMap<String, ObjectId>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AcceptedSubject {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) plain: Option<PlainSnapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) public_run: Option<format::RunRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) replay: Option<ReplayState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) pins: Option<Pins>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) acquisition: Option<crate::distributed::Acquisition>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "storage", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Pins {
    Plain { claims: BTreeMap<String, PinRecord> },
    Encrypted { key: ObjectId, object: ObjectId },
}

impl AcceptedSubject {
    pub(crate) fn objects(&self) -> Vec<evidence_ledger::ObjectRoot> {
        use evidence_ledger::ObjectRoot;

        let mut objects = Vec::new();
        if let Some(plain) = self.plain {
            objects.push(ObjectRoot::plain(
                plain.object,
                crate::plain::snapshot_kind(plain),
            ));
        }
        if let Some(replay) = &self.replay {
            objects.push(ObjectRoot::replay(replay.object));
        }
        if let Some(Pins::Encrypted { object, .. }) = self.pins {
            objects.push(ObjectRoot::pins(object));
        }
        objects
    }
}

impl AdoptedSubjects {
    pub(crate) fn entry(&self, id: &str) -> AcceptedSubject {
        self.entries
            .get(self.aliases.get(id).map_or(id, String::as_str))
            .cloned()
            .unwrap_or_default()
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
                .accepted_heads(&crate::distributed::current_line(layout)?)?,
        )
    }

    pub(crate) fn for_id(layout: &Layout, id: &str) -> Result<Self> {
        let ledger = layout.ledger();
        let head = ledger.accepted_head(&crate::distributed::current_line(layout)?, id)?;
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
            if !record.deleted {
                let record = record.opened(layout)?.unwrap_or(record);
                if record.adoption != AcceptedSubject::default() {
                    let key = if record.definition.contains("member_of") {
                        identity(&record.definition)?
                    } else {
                        id.clone()
                    };
                    if key != id {
                        subjects.aliases.insert(id, key.clone());
                    }
                    subjects.entries.insert(key, record.adoption);
                }
            }
        }
        Ok(subjects)
    }

    pub(crate) fn state(&self, layout: &Layout, text: &str) -> Result<State, String> {
        let id = identity(text).map_err(|e| e.to_string())?;
        let entry = self.entries.get(&id);
        let auth = context(&id, entry).map_err(|e| e.to_string())?;
        if let Some(mut state) = read_local(layout, &id, &auth)? {
            // The lock is authoritative even if a worktree has a cached baseline.
            if let Some(Pins::Plain { claims }) = entry.and_then(|e| e.pins.as_ref()) {
                for (id, pin) in claims {
                    state.pins.entry(id.clone()).or_insert_with(|| pin.clone());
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
                if let Some(owner) = layout.key().filter(|owner| owner.id() == *key) {
                    let mut bytes = Vec::new();
                    layout
                        .shared_objects()
                        .open(Domain::Pins, object)
                        .and_then(|mut reader| {
                            reader.read_to_end(&mut bytes).map_err(|e| {
                                evidence_ledger::objects::Error::Io {
                                    path: path(layout),
                                    source: e,
                                }
                            })
                        })
                        .map_err(|e| e.to_string())?;
                    let clear = owner
                        .open(&pin_context(&id), &bytes)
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

    pub(crate) fn pending(&self, text: &str) -> Result<Option<PendingSnapshot>> {
        let id = identity(text)?;
        let Some(entry) = self.entries.get(&id) else {
            return Ok(None);
        };
        Ok(entry.pending(&context(&id, Some(entry))?))
    }

    pub(crate) fn shared(&self, text: &str) -> Result<SharedSnapshots> {
        Ok(self
            .entries
            .get(&identity(text)?)
            .map_or_else(SharedSnapshots::default, |entry| SharedSnapshots {
                plain: entry.plain,
                replay: entry.replay.clone(),
                acquisition: entry.acquisition.clone(),
            }))
    }

    /// Stages the private state and updates the in-memory lock in a single transaction.
    pub(crate) fn stage_state(
        &mut self,
        layout: &Layout,
        tx: &mut Transaction,
        text: &str,
        state: &State,
        shared: SharedSnapshots,
    ) -> Result<()> {
        let id = identity(text)?;
        let prior = self.state(layout, text).map_err(Error::Invalid)?;
        let previous = self.entries.get(&id);
        let pins = if let Some(previous) = previous
            && (state.pins_locked
                || prior.pins == state.pins
                    && (previous.plain == shared.plain
                        || !matches!(previous.pins, Some(Pins::Plain { .. }))))
        {
            previous.pins.clone()
        } else {
            let mut checked = BTreeMap::new();
            publish_pins(layout, &id, text, &state.pins, |name, snapshot| {
                if self.staged_public.get(name) == Some(&snapshot) {
                    return true;
                }
                let digest = checked.entry(name.to_owned()).or_insert_with(|| {
                    let plain = if name == id {
                        shared.plain
                    } else {
                        self.entries
                            .get(name)
                            .and_then(|entry| entry.plain)
                            .or_else(|| Self::for_id(layout, name).ok()?.entry(name).plain)
                    }?;
                    crate::plain::snapshot_id(layout, plain).ok()
                });
                *digest == Some(snapshot)
            })?
        };
        let public_run = shared.plain.and_then(|_| {
            let file = format::parse(text, Path::new("definition.evid")).file?;
            let writer = file.subject_writer()?;
            let mut run = state.runs.get(&writer.name)?.clone();
            if state.content.as_ref()?.snapshot != run.subject?
                || run.subject_storage != Some(SnapshotStorage::Plain)
                || run
                    .inputs
                    .values()
                    .any(|input| input.storage != Some(SnapshotStorage::Plain))
                || writer.is_acquisition()
            {
                return None;
            }
            run.run = None;
            run.locator.clear();
            run.claims = None;
            Some(run)
        });
        let mut entry = AcceptedSubject {
            plain: shared.plain,
            public_run,
            replay: shared.replay,
            pins,
            acquisition: shared.acquisition,
        };
        if entry.acquisition.is_some()
            || format::document::definition_in(text)
                .and_then(|doc| doc.get("productions")?.as_array().cloned())
                .is_some_and(|productions| {
                    productions
                        .iter()
                        .any(|p| p.get("acquisition").and_then(toml::Value::as_bool) == Some(true))
                })
        {
            entry.plain = None;
            entry.public_run = None;
            entry.replay = None;
            if matches!(entry.pins, Some(Pins::Plain { .. })) {
                entry.pins = None;
            }
        }
        let next = (entry != AcceptedSubject::default()).then_some(entry);
        if previous != next.as_ref() {
            if let Some(entry) = next {
                self.entries.insert(id.clone(), entry);
            } else {
                self.entries.remove(&id);
            }
        }
        stage_private_state(
            layout,
            tx,
            &id,
            &context(&id, self.entries.get(&id))?,
            state,
        )
    }

    /// Stages restored state against the current lock entry without changing the lock.
    pub(crate) fn stage_restored_state(
        &self,
        layout: &Layout,
        tx: &mut Transaction,
        text: &str,
        state: &State,
    ) -> Result<()> {
        let id = identity(text)?;
        stage_private_state(
            layout,
            tx,
            &id,
            &context(&id, self.entries.get(&id))?,
            state,
        )
    }

    pub(crate) fn stage_remove(
        &mut self,
        layout: &Layout,
        tx: &mut Transaction,
        text: &str,
    ) -> Result<()> {
        let id = identity(text)?;
        tx.stage_index(&layout.index(), "state", &id, None)?;
        self.entries.remove(&id);
        Ok(())
    }
}

impl AcceptedSubject {
    fn pending(&self, auth: &[u8]) -> Option<PendingSnapshot> {
        (self.plain.is_some() || self.replay.is_some()).then(|| PendingSnapshot {
            lock_revision: ObjectId::of(auth),
            plain: self.plain,
            replay: self.replay.clone(),
            public_run: self.public_run.clone(),
        })
    }

    fn mark_locked(&self, layout: &Layout, state: &mut State) {
        if state.pins.is_empty()
            && let Some(Pins::Encrypted { key, .. }) = self.pins
        {
            state.pins_locked = layout.key().is_none_or(|owner| owner.id() != key);
        }
    }
}

fn path(layout: &Layout) -> PathBuf {
    layout.ledger().root().join("heads")
}

pub(crate) fn identity(text: &str) -> Result<String> {
    let definition = document::definition_in(text)
        .ok_or_else(|| Error::Invalid("invalid evidence identity".into()))?;
    let get = |key: &str| definition.get(key).and_then(toml::Value::as_str);
    if let Some(id) = get("id") {
        return Ok(id.to_owned());
    }
    if let (Some(parent), Some(member)) = (get("member_of"), get("member")) {
        return Ok(format!("{parent}#{member}"));
    }
    Err(Error::Invalid("missing evidence identity".into()))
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
    let path = layout.index().path().to_owned();
    let payload = Zeroizing::new(serde_json::to_vec(state).map_err(json_error)?);
    let mut value = Zeroizing::new(ObjectId::of(auth).as_bytes().to_vec());
    if layout.config().config.store.encryption_enabled() {
        let key = layout
            .key()
            .ok_or_else(|| Error::Invalid("project key unavailable".into()))?;
        let cipher = key.seal(auth, &payload).map_err(|e| Error::io(&path, e))?;
        value.extend(hex::encode(cipher).bytes());
    } else {
        value.extend_from_slice(&payload);
    }
    tx.stage_index(&layout.index(), "state", id, Some(&value))?;
    Ok(())
}

fn read_local(layout: &Layout, id: &str, auth: &[u8]) -> Result<Option<State>, String> {
    let cached = layout.index().get("state", id).map_err(|e| e.to_string())?;
    let bytes = match cached
        .as_deref()
        .and_then(|v| v.strip_prefix(&ObjectId::of(auth).as_bytes()[..]))
    {
        Some(payload) => Zeroizing::new(payload.to_vec()),
        None => return Ok(None),
    };
    if bytes.starts_with(b"{") {
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| e.to_string())
    } else {
        let cipher = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
        layout
            .key()
            .map(|key| protection::open_state(key, auth, cipher))
            .transpose()
    }
}

fn pin_context(id: &str) -> Vec<u8> {
    let mut auth = PIN_CONTEXT.to_vec();
    auth.extend(id.as_bytes());
    auth
}

fn publish_pins(
    layout: &Layout,
    subject: &str,
    text: &str,
    pins: &BTreeMap<String, PinRecord>,
    mut published: impl FnMut(&str, ObjectId) -> bool,
) -> Result<Option<Pins>> {
    if pins.is_empty() {
        return Ok(None);
    }
    let file = format::parse(text, Path::new("definition.evid")).file;
    let written: BTreeSet<_> = file
        .iter()
        .flat_map(|f| f.claims.iter().map(|c| c.id.as_str()))
        .collect();
    let public = pins.iter().all(|(id, pin)| {
        written.contains(id.as_str())
            && pin.content.storage == Some(SnapshotStorage::Plain)
            && pin
                .content
                .snapshot
                .is_some_and(|snapshot| published(subject, snapshot))
            && pin.evidence.iter().all(|reference| {
                reference.storage == Some(SnapshotStorage::Plain)
                    && reference
                        .key
                        .split([':', '#', '@'])
                        .next()
                        .is_some_and(|id| published(id, reference.snapshot))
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
    let payload = Zeroizing::new(serde_json::to_vec(&pins).map_err(json_error)?);
    let encrypted = key
        .seal(&pin_context(subject), &payload)
        .map_err(|e| Error::io(path(layout), e))?;
    let object = layout
        .shared_objects()
        .put(Domain::Pins, encrypted.as_slice())?;
    Ok(Some(Pins::Encrypted {
        key: key.id(),
        object,
    }))
}

fn json_error(error: serde_json::Error) -> Error {
    Error::Io {
        path: PathBuf::from("adopted subject"),
        source: error.into(),
    }
}
