//! Portable encrypted revisions saved by ordinary Evidence updates.
//!
//! Confidential snapshots (unless `visibility = "local"` or managed via `[commands.*.reproduce]`)
//! are encrypted once under a fresh random data encryption key (DEK). The DEK is wrapped for
//! both project-key holders and holders of the exact confidential dependency snapshots.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read, Seek};
use std::path::Path;

use evidence_ledger::Visibility;
use evidence_ledger::confidentiality::{Envelope, SALT_LEN, ScopedKey, dependency_key, fresh_salt};
use evidence_ledger::objects::{EncryptionKey, Hasher, ObjectId, ObjectKind, ObjectRef, Store};

use crate::format::{Command, PendingSnapshot, ReplayState, SnapshotStorage, State};
use crate::layout::Layout;
use crate::snapshot::{Resolver, disk_snapshot};
use crate::workspace::{Pair, Workspace};
use crate::{Error, Result};

const STATE_LIMIT: u64 = 4 * 1024 * 1024;

pub(crate) fn publish(
    layout: &Layout,
    resolver: &Resolver<'_>,
    pair: &Pair,
    state: &State,
    subject: Option<(ObjectRef, Option<SnapshotStorage>)>,
    previous: Option<(&ReplayState, &State)>,
) -> Result<Option<ReplayState>> {
    if !layout.config().config.store.encryption_enabled()
        || pair.outside_project
        || pair.file.is_local_only()
    {
        return Ok(None);
    }
    if pair
        .file
        .subject_producer()
        .and_then(|(_, _, cmd)| cmd)
        .is_some_and(Command::has_reproduce)
    {
        return Ok(None);
    }
    let Some((object, Some(SnapshotStorage::Encrypted))) = subject else {
        return Ok(None);
    };

    let store = resolver.store;
    let encrypted = store.scoped(evidence_ledger::objects::Storage::Encrypted);
    let inputs_plan = plan_input_wrap(resolver, pair, state);
    let input_ids: Vec<String> = inputs_plan
        .as_ref()
        .map_or_else(Vec::new, |(ids, _)| ids.clone());
    let has_project_key = layout.key().is_some();
    if !has_project_key && inputs_plan.is_none() {
        return Ok(None);
    }

    if let Some((replay, old_state)) = previous
        && contains(layout, replay)
        && same_basis(&pair.id, old_state, state)
        && replay.inputs == input_ids
        && replay.project_key_wrap.is_some() == has_project_key
        && replay.inputs_wrap.is_some() == inputs_plan.is_some()
    {
        return Ok(Some(replay.clone()));
    }

    let dek = EncryptionKey::random().map_err(|e| replay_io(&e))?;
    let body_ctx = body_context(&pair.id);
    let Some(replay_object) =
        publish_body(layout, &encrypted, object, state, &dek, &body_ctx)?
    else {
        return Ok(None);
    };

    let project_key_wrap = if let Some(master) = layout.key() {
        let scoped = ScopedKey::grant_body(master)?;
        let ctx = project_wrap_context(&pair.id, replay_object);
        let wrapped = dek
            .wrap(scoped.as_encryption_key(), &ctx)
            .map_err(|e| replay_io(&e))?;
        Some(hex_encode(&wrapped))
    } else {
        None
    };

    let (inputs_wrap, inputs) = if let Some((ids, snapshots)) = inputs_plan {
        let mut files = Vec::new();
        for (source, snapshot, kind) in snapshots {
            let file = snapshot_stream(layout, &source, snapshot, kind)?;
            files.push(Input { file, kind });
        }
        let salt = fresh_salt()?;
        let ctx = inputs_wrap_context(&pair.id, &ids, replay_object)?;
        let digest = prehash_stream(&salt, &ctx, &mut files)?;
        let kek = dependency_key(&salt, &digest)?;
        let wrapped = dek.wrap(&kek, &ctx).map_err(|e| replay_io(&e))?;
        let mut combined = Vec::with_capacity(SALT_LEN + wrapped.len());
        combined.extend_from_slice(&salt);
        combined.extend_from_slice(&wrapped);
        (Some(hex_encode(&combined)), ids)
    } else {
        (None, Vec::new())
    };

    Ok(Some(ReplayState {
        object: replay_object,
        project_key_wrap,
        inputs_wrap,
        inputs,
    }))
}

type SnapshotSource = (Store, ObjectId, ObjectKind);

fn plan_input_wrap(
    resolver: &Resolver<'_>,
    pair: &Pair,
    state: &State,
) -> Option<(Vec<String>, Vec<SnapshotSource>)> {
    if pair
        .file
        .subject_producer()
        .and_then(|(_, _, cmd)| cmd)
        .is_some_and(Command::uses_previous_subject)
    {
        return None;
    }
    let deps = dependencies(&pair.id, state)?;
    if deps.is_empty() || deps.len() > 256 {
        return None;
    }
    if pair
        .file
        .citations()
        .into_iter()
        .flat_map(|entry| entry.from.refs())
        .any(|r| pair.resolve_target(&r.target) == Some(pair.id.as_str()) && r.is_fixed())
    {
        return None;
    }
    let store = resolver.store;
    let plain = store.scoped(evidence_ledger::objects::Storage::Plain);
    if !deps
        .values()
        .any(|(id, class, _)| *class == Some(SnapshotStorage::Encrypted) && !plain.contains(id))
    {
        return None;
    }
    for reference in pair
        .file
        .citations()
        .into_iter()
        .flat_map(|entry| entry.from.refs())
    {
        let resolved_id = pair.resolve_target(&reference.target);
        if resolved_id == Some(pair.id.as_str()) && !reference.is_fixed() {
            continue;
        }
        let target_id = resolved_id?;
        let version = resolver.version_of(pair, reference).ok()?;
        if !deps.get(target_id).is_some_and(|(id, storage, tree)| {
            *id == version.snapshot()
                && *storage == version.storage()
                && *tree == (version.object().kind == ObjectKind::Tree)
        }) {
            return None;
        }
    }
    let mut ids = Vec::with_capacity(deps.len());
    let mut snapshots = Vec::with_capacity(deps.len());
    for (id, (snapshot, class, directory)) in deps {
        let source = class.map_or_else(|| store.clone(), |class| store.scoped(class.into()));
        let kind = if directory {
            ObjectKind::Tree
        } else {
            ObjectKind::Blob
        };
        ids.push(id);
        snapshots.push((source, snapshot, kind));
    }
    Some((ids, snapshots))
}

fn body_context(id: &str) -> Vec<u8> {
    [b"evidence-replay-body/v2\0".as_slice(), id.as_bytes()].concat()
}

fn project_wrap_context(id: &str, object: ObjectId) -> Vec<u8> {
    [
        b"evidence-project-dek/v2\0".as_slice(),
        id.as_bytes(),
        b"\0",
        object.as_bytes(),
    ]
    .concat()
}

fn inputs_wrap_context(id: &str, inputs: &[String], object: ObjectId) -> Result<Vec<u8>> {
    serde_json::to_vec(&("evidence-replay-dek/v2", id, inputs, object.to_hex()))
        .map_err(|e| Error::Invalid(e.to_string()))
}

fn publish_body(
    layout: &Layout,
    encrypted: &Store,
    subject: ObjectRef,
    state: &State,
    dek: &EncryptionKey,
    context: &[u8],
) -> Result<Option<ObjectId>> {
    let mut portable = state.clone();
    portable.failures.clear();
    portable.observation = None;
    for run in portable.runs.values_mut() {
        run.run = None;
        run.locator.clear();
    }
    if let Some(content) = portable.content.as_mut() {
        content.run = None;
    }
    for pin in portable.pins.values_mut() {
        pin.run = None;
        pin.recorded_by = None;
    }
    let metadata = serde_json::to_vec(&portable).map_err(|e| Error::Invalid(e.to_string()))?;
    if metadata.len() as u64 > STATE_LIMIT {
        return Ok(None);
    }
    let body = snapshot_stream(layout, encrypted, subject.digest, subject.kind)?;
    let size = (metadata.len() as u64).to_be_bytes();
    let tag = [u8::from(subject.kind == ObjectKind::Tree)];
    let reader = tag
        .as_slice()
        .chain(size.as_slice())
        .chain(metadata.as_slice())
        .chain(body);
    let object = layout
        .shared_objects()
        .write_stream(Visibility::Confidential, |writer| {
            dek.encrypt_object(reader, writer, context)
                .map_err(|e| replay_io(&e))?;
            Ok::<_, Error>(())
        })?;
    Ok(Some(object))
}

type Dependencies = BTreeMap<String, (ObjectId, Option<SnapshotStorage>, bool)>;

fn same_basis(id: &str, before: &State, after: &State) -> bool {
    before.content.as_ref().is_some_and(|content| {
        after.content.as_ref().is_some_and(|next| {
            next.snapshot == content.snapshot
                && next.storage == content.storage
                && next.command == content.command
        })
    }) && before.pins == after.pins
        && before.runs.len() == after.runs.len()
        && before.runs.iter().all(|(name, run)| {
            after.runs.get(name).is_some_and(|next| {
                run.fingerprint == next.fingerprint && run.inputs == next.inputs
            })
        })
        && dependencies(id, before) == dependencies(id, after)
}

fn dependencies(id: &str, state: &State) -> Option<Dependencies> {
    let mut result = BTreeMap::new();
    let mut add = |name: &str, snapshot| match result.entry(name.to_owned()) {
        std::collections::btree_map::Entry::Vacant(entry) => {
            entry.insert(snapshot);
            true
        }
        std::collections::btree_map::Entry::Occupied(entry) => *entry.get() == snapshot,
    };
    for input in state.runs.values().flat_map(|run| run.inputs.values()) {
        if input.id == id || !add(&input.id, (input.snapshot, input.storage, input.directory)) {
            return None;
        }
    }
    for reference in state.pins.values().flat_map(|pin| &pin.evidence) {
        let name = reference
            .target_id
            .as_deref()
            .or_else(|| reference.key.split([':', '#', '@']).next())?;
        if name != id
            && !add(
                name,
                (reference.snapshot, reference.storage, reference.directory),
            )
        {
            return None;
        }
    }
    Some(result)
}

fn replay_io(error: &io::Error) -> Error {
    Error::Invalid(format!("replay stream: {error}"))
}

fn prehash_stream(salt: &[u8; SALT_LEN], context: &[u8], inputs: &mut [Input]) -> Result<[u8; 32]> {
    let mut hasher = Hasher::new();
    hasher.update(b"evidence-replay-kdf/v2\0");
    hasher.update(salt);
    hasher.update(&(context.len() as u64).to_be_bytes());
    hasher.update(context);
    for input in inputs {
        hasher.update(&[u8::from(input.kind == ObjectKind::Tree)]);
        let input = &mut input.file;
        let len = input.metadata().map_err(|e| replay_io(&e))?.len();
        hasher.update(&len.to_be_bytes());
        if io::copy(input, &mut hasher).map_err(|e| replay_io(&e))? != len {
            return Err(Error::Conflict(
                "input size changed while reading replay data".into(),
            ));
        }
        input.rewind().map_err(|e| replay_io(&e))?;
    }
    Ok(*hasher.finish().as_bytes())
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(crate) enum AcquisitionProof {
    Public { snapshot: ObjectRef },
    Project(Envelope),
}

impl AcquisitionProof {
    pub(crate) fn new(
        layout: &Layout,
        pair: &Pair,
        snapshot: ObjectRef,
        storage: Option<SnapshotStorage>,
    ) -> Result<Self> {
        if storage == Some(SnapshotStorage::Plain) {
            return Ok(Self::Public { snapshot });
        }
        let key = layout
            .key()
            .ok_or_else(|| Error::Invalid("missing key for confidential acquisition".into()))?;
        let envelope = Envelope::seal(key, &("evidence-acquisition/v1", &pair.id), &snapshot)?;
        Ok(Self::Project(envelope))
    }

    pub(crate) fn verifies(&self, layout: &Layout, id: &str, snapshot: ObjectRef) -> Result<bool> {
        match self {
            Self::Public { snapshot: expected } => Ok(*expected == snapshot),
            Self::Project(envelope) => {
                let owner = layout.key().ok_or_else(|| {
                    Error::Invalid("project key required to verify acquisition".into())
                })?;
                let expected: ObjectRef = envelope
                    .open(owner, &("evidence-acquisition/v1", id))?
                    .ok_or_else(|| {
                    Error::Invalid("project key required to verify acquisition".into())
                })?;
                Ok(expected == snapshot)
            }
        }
    }
}

pub(crate) fn contains(layout: &Layout, replay: &ReplayState) -> bool {
    layout
        .shared_objects()
        .contains(Visibility::Confidential, &replay.object)
}

/// Attempts to materialize locked accepted revisions recoverable via project key or exact inputs.
/// Returns their IDs so this update can leave the recovered versions in place.
pub(crate) fn restore_available(
    work: &mut crate::distributed::Worktree<'_>,
    ws: &mut Workspace,
    only: Option<&HashSet<String>>,
    tried: &mut BTreeMap<String, ObjectId>,
) -> Result<HashSet<String>> {
    let layout = work.layout;
    if layout.key().is_none() {
        return Ok(HashSet::new());
    }
    let mut restored = HashSet::new();
    loop {
        let mut round = Vec::new();
        for pair in ws.pairs() {
            if only.is_some_and(|scope| !scope.contains(&pair.id))
                || !safe_subject(layout.root(), &pair.subject_path)
            {
                continue;
            }
            if restored.contains(&pair.id) {
                continue;
            }
            let replacement;
            let pending =
                if let Some(pending) = pair.file.state.as_ref().and_then(|s| s.pending.as_ref()) {
                    pending
                } else if work.replacement(&pair.id).is_some() {
                    let Some(value) = crate::adoption::AdoptedSubjects::for_id(layout, &pair.id)?
                        .pending(&pair.id)?
                    else {
                        continue;
                    };
                    replacement = value;
                    &replacement
                } else {
                    continue;
                };
            let Some(replay) = &pending.replay else {
                continue;
            };
            if !replay.valid() || replay.inputs.iter().any(|id| id == &pair.id) {
                return Err(Error::Invalid(format!(
                    "invalid replay input list for `{}`",
                    pair.id
                )));
            }
            let Some(state) = restore(work, ws, pair, pending, replay, tried)? else {
                continue;
            };
            round.push((pair.id.clone(), state));
        }
        if round.is_empty() {
            break;
        }
        for (id, state) in round {
            if let Some(pair) = ws.get_mut(&id) {
                pair.file.state = Some(state);
            }
            restored.insert(id);
        }
    }
    Ok(restored)
}

pub(crate) fn safe_subject(root: &Path, path: &Path) -> bool {
    let Ok(relative) = path.strip_prefix(root) else {
        return false;
    };
    if relative.as_os_str().is_empty() {
        return false;
    }
    let mut current = root.to_path_buf();
    relative.components().all(|part| {
        let std::path::Component::Normal(name) = part else {
            return false;
        };
        if crate::layout::reserved_path_name(name) {
            return false;
        }
        current.push(name);
        match fs::symlink_metadata(&current) {
            Ok(m) => !m.is_symlink(),
            Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        }
    })
}

#[derive(Debug)]
struct Input {
    file: File,
    kind: ObjectKind,
}

fn snapshot_stream(
    layout: &Layout,
    store: &Store,
    snapshot: ObjectId,
    kind: ObjectKind,
) -> Result<File> {
    if kind == ObjectKind::Blob {
        return Ok(store.open_blob(&snapshot)?);
    }
    let tmp = staging_dir(layout)?;
    let mut archive = tempfile::tempfile_in(tmp.path()).map_err(|e| replay_io(&e))?;
    crate::replay_archive::write(store, snapshot, &mut archive)?;
    archive.rewind().map_err(|e| replay_io(&e))?;
    Ok(archive)
}

fn input_files(layout: &Layout, ws: &Workspace, ids: &[String]) -> Result<Option<Vec<Input>>> {
    let mut files = Vec::new();
    for id in ids {
        let Some(pair) = ws
            .get(id)
            .filter(|p| safe_subject(layout.root(), &p.subject_path))
        else {
            return Ok(None);
        };
        let path = &pair.subject_path;
        let input = match fs::symlink_metadata(path) {
            Ok(meta) if meta.is_file() => Input {
                file: File::open(path).map_err(|e| Error::io(path, e))?,
                kind: ObjectKind::Blob,
            },
            Ok(meta) if meta.is_dir() => {
                let tmp = staging_dir(layout)?;
                let store = Store::at(tmp.path().join("capture"));
                let kind = ObjectKind::Tree;
                let id = store.put_path_filtered(path, &crate::snapshot::snapshot_filter)?;
                Input {
                    file: snapshot_stream(layout, &store, id, kind)?,
                    kind,
                }
            }
            Ok(_) => return Ok(None),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(Error::io(path, e)),
        };
        files.push(input);
    }
    Ok(Some(files))
}

pub(crate) fn staging_dir(layout: &Layout) -> Result<tempfile::TempDir> {
    let dir = layout.tmp_dir();
    fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    tempfile::Builder::new()
        .prefix("restore-")
        .tempdir_in(&dir)
        .map_err(|e| Error::io(dir, e))
}

fn restore(
    work: &mut crate::distributed::Worktree<'_>,
    ws: &Workspace,
    pair: &Pair,
    pending: &PendingSnapshot,
    replay: &ReplayState,
    tried: &mut BTreeMap<String, ObjectId>,
) -> Result<Option<State>> {
    let layout = work.layout;
    let Some((state, actual)) = decode(layout, ws, &pair.id, replay, tried)? else {
        return Ok(None);
    };
    let tmp = staging_dir(layout)?;
    let body = tmp.path().join("subject");
    ws.store()
        .scoped(evidence_ledger::objects::Storage::Encrypted)
        .materialize_ref(actual, &body)?;
    commit_restored(work, pair, pending, actual.digest, &body, &state)?;
    Ok(Some(state))
}

pub(crate) fn open_snapshot(
    layout: &Layout,
    ws: &Workspace,
    id: &str,
    replay: &ReplayState,
) -> Result<Option<ObjectId>> {
    Ok(open_version(layout, ws, id, replay)?.map(|(_, snapshot)| snapshot.digest))
}

/// Decodes a confidential snapshot into an isolated scratch store without touching `.evidence/`.
pub(crate) fn open_snapshot_readonly(
    layout: &Layout,
    ws: &Workspace,
    scratch_store: &Store,
    scratch_dir: &Path,
    id: &str,
    replay: &ReplayState,
) -> Result<Option<ObjectId>> {
    Ok(decode_into(
        layout,
        ws,
        scratch_store,
        scratch_dir,
        id,
        replay,
        &mut BTreeMap::new(),
    )?
    .map(|(_, snapshot)| snapshot.digest))
}

pub(crate) fn open_version(
    layout: &Layout,
    ws: &Workspace,
    id: &str,
    replay: &ReplayState,
) -> Result<Option<(State, ObjectRef)>> {
    if layout.key().is_none() {
        return Ok(None);
    }
    decode(layout, ws, id, replay, &mut BTreeMap::new())
}

fn decode(
    layout: &Layout,
    ws: &Workspace,
    id: &str,
    replay: &ReplayState,
    tried: &mut BTreeMap<String, ObjectId>,
) -> Result<Option<(State, ObjectRef)>> {
    let tmp = staging_dir(layout)?;
    decode_into(layout, ws, ws.store(), tmp.path(), id, replay, tried)
}

fn unwrap_dek(
    layout: &Layout,
    ws: &Workspace,
    id: &str,
    replay: &ReplayState,
    tried: &mut BTreeMap<String, ObjectId>,
    verify_parts: &impl Fn() -> evidence_ledger::Result<bool>,
) -> Result<Option<(EncryptionKey, crate::format::SubjectObservation, Vec<Input>)>> {
    // 1. Try project key wrap first when a project key is available.
    if let Some(hex_wrap) = &replay.project_key_wrap
        && let Some(master) = layout.key()
        && let Some(wrapped) = hex_decode(hex_wrap)
    {
        let scoped = ScopedKey::grant_body(master)?;
        let ctx = project_wrap_context(id, replay.object);
        if let Ok(dek) = EncryptionKey::unwrap(scoped.as_encryption_key(), &ctx, &wrapped) {
            if tried.insert(id.to_owned(), replay.object) == Some(replay.object) {
                return Ok(None);
            }
            return Ok(Some((
                dek,
                crate::format::SubjectObservation::RestoredProjectKey,
                Vec::new(),
            )));
        }
    }

    // 2. Otherwise try dependency-possession wrap using the exact confidential inputs.
    if let Some(hex_wrap) = &replay.inputs_wrap {
        let Some(bytes) = hex_decode(hex_wrap) else {
            return Err(Error::Invalid("invalid replay inputs wrap encoding".into()));
        };
        if bytes.len() <= SALT_LEN {
            return Err(Error::Invalid("invalid replay inputs wrap length".into()));
        }
        let salt: [u8; SALT_LEN] = bytes[..SALT_LEN]
            .try_into()
            .map_err(|_| Error::Invalid("invalid replay salt".into()))?;
        let wrapped = &bytes[SALT_LEN..];
        let Some(mut inputs) = input_files(layout, ws, &replay.inputs)? else {
            verify_parts()?;
            return Ok(None);
        };
        let ctx = inputs_wrap_context(id, &replay.inputs, replay.object)?;
        let digest = prehash_stream(&salt, &ctx, &mut inputs)?;
        let marker = ObjectId::of(&digest);
        if tried.insert(id.to_owned(), marker) == Some(marker) {
            return Ok(None);
        }
        let kek = dependency_key(&salt, &digest)?;
        if let Ok(dek) = EncryptionKey::unwrap(&kek, &ctx, wrapped) {
            return Ok(Some((
                dek,
                crate::format::SubjectObservation::RestoredFromInputs,
                inputs,
            )));
        }
        verify_parts()?;
        return Ok(None);
    }

    Ok(None)
}

fn decode_into(
    layout: &Layout,
    ws: &Workspace,
    target_store: &Store,
    scratch_dir: &Path,
    id: &str,
    replay: &ReplayState,
    tried: &mut BTreeMap<String, ObjectId>,
) -> Result<Option<(State, ObjectRef)>> {
    let objects = layout.shared_objects();
    if !objects.contains(Visibility::Confidential, &replay.object) {
        return Ok(None);
    }
    let verify_parts = || {
        objects.copy_from(
            [evidence_ledger::ObjectRoot::confidential(replay.object)],
            |_| Ok(None),
        )
    };
    let Some((dek, observation, inputs)) =
        unwrap_dek(layout, ws, id, replay, tried, &verify_parts)?
    else {
        return Ok(None);
    };
    let stream = objects.open(Visibility::Confidential, &replay.object)?;
    let mut decoded = tempfile::tempfile_in(scratch_dir).map_err(|e| replay_io(&e))?;
    match dek.decrypt_object(stream, &mut decoded, &body_context(id)) {
        Ok(_) => {}
        Err(e)
            if e.get_ref()
                .and_then(|error| error.downcast_ref::<evidence_ledger::objects::Error>())
                .is_some_and(|error| {
                    matches!(error, evidence_ledger::objects::Error::NotFound(_))
                }) =>
        {
            return Ok(None);
        }
        Err(e) if e.kind() == io::ErrorKind::InvalidData => {
            verify_parts()?;
            return Ok(None);
        }
        Err(e) => return Err(replay_io(&e)),
    }
    decoded.rewind().map_err(|e| replay_io(&e))?;
    let mut kind = [0];
    decoded.read_exact(&mut kind).map_err(|e| replay_io(&e))?;
    let directory = match kind[0] {
        0 => false,
        1 => true,
        _ => return Err(Error::Invalid("invalid replay snapshot type".into())),
    };
    let mut size = [0; 8];
    decoded.read_exact(&mut size).map_err(|e| replay_io(&e))?;
    let len = u64::from_be_bytes(size);
    if len > STATE_LIMIT {
        return Err(Error::Invalid("invalid replay metadata length".into()));
    }
    let mut metadata = vec![0; usize::try_from(len).map_err(|e| Error::Invalid(e.to_string()))?];
    decoded
        .read_exact(&mut metadata)
        .map_err(|e| replay_io(&e))?;
    let mut state: State = serde_json::from_slice(&metadata)
        .map_err(|_| Error::Invalid("invalid restored state".into()))?;
    let deps = if observation == crate::format::SubjectObservation::RestoredFromInputs {
        dependencies(id, &state)
            .filter(|deps| deps.keys().eq(replay.inputs.iter()))
            .ok_or_else(|| Error::Invalid("invalid restored inputs".into()))?
    } else {
        BTreeMap::new()
    };
    let store = target_store;
    let encrypted = if target_store.root() == ws.store().root() {
        store.scoped(evidence_ledger::objects::Storage::Encrypted)
    } else {
        store.scoped(evidence_ledger::objects::Storage::Plain)
    };
    let actual = if directory {
        crate::replay_archive::read(&encrypted, &mut decoded)?
    } else {
        encrypted.put_reader(decoded)?
    };
    if state.shared_baseline.is_some()
        || state.content.as_ref().is_some_and(|s| {
            s.snapshot != actual || s.directory != directory || s.storage == SnapshotStorage::Plain
        })
    {
        return Err(Error::Invalid("invalid restored snapshot".into()));
    }
    for ((expected, class, directory), mut input) in deps.values().zip(inputs) {
        if *directory != (input.kind == ObjectKind::Tree) {
            return Err(Error::Invalid("invalid restored input kind".into()));
        }
        let store = if target_store.root() == ws.store().root() {
            store.scoped(class.unwrap_or(SnapshotStorage::Encrypted).into())
        } else {
            store.scoped(evidence_ledger::objects::Storage::Plain)
        };
        if input.kind == ObjectKind::Tree {
            if crate::replay_archive::read(&store, &mut input.file)? != *expected {
                return Err(Error::Invalid("invalid restored directory input".into()));
            }
            continue;
        }
        let mut hash = Hasher::new();
        io::copy(&mut input.file, &mut hash).map_err(|e| replay_io(&e))?;
        if hash.finish() != *expected {
            return Err(Error::Invalid("invalid restored input version".into()));
        }
        if !store.contains_ref(ObjectRef {
            digest: *expected,
            kind: ObjectKind::Blob,
        }) {
            input.file.rewind().map_err(|e| replay_io(&e))?;
            if store.put_reader(input.file)? != *expected {
                return Err(Error::Conflict("input changed during recovery".into()));
            }
        }
    }
    state.observation = Some(observation);
    Ok(Some((
        state,
        ObjectRef {
            digest: actual,
            kind: if directory {
                ObjectKind::Tree
            } else {
                ObjectKind::Blob
            },
        },
    )))
}

fn hex_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(TABLE[(b >> 4) as usize] as char);
        out.push(TABLE[(b & 0x0f) as usize] as char);
    }
    out
}

fn hex_decode(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    let nibble = |b: u8| match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    };
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        out.push((nibble(pair[0])? << 4) | nibble(pair[1])?);
    }
    Some(out)
}

fn replaceable(path: &Path) -> Result<bool> {
    let metadata = fs::symlink_metadata(path).map_err(|e| Error::io(path, e))?;
    if !metadata.is_dir() {
        return Ok(metadata.is_file());
    }
    for entry in fs::read_dir(path).map_err(|e| Error::io(path, e))? {
        let entry = entry.map_err(|e| Error::io(path, e))?;
        if !crate::snapshot::snapshot_filter(Path::new(&entry.file_name()))
            || !replaceable(&entry.path())?
        {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(crate) fn commit_restored(
    work: &mut crate::distributed::Worktree<'_>,
    pair: &Pair,
    pending: &PendingSnapshot,
    snapshot: ObjectId,
    staged: &Path,
    state: &State,
) -> Result<()> {
    let layout = work.layout;
    let disk = disk_snapshot(&pair.subject_path);
    let replace = disk.is_some()
        && disk != Some(snapshot)
        && work.replacement(&pair.id) == disk
        && replaceable(&pair.subject_path)?;
    if fs::symlink_metadata(&pair.subject_path).is_ok_and(|m| m.is_symlink())
        || pair.subject_path.exists() && disk != Some(snapshot) && !replace
    {
        return Err(Error::Conflict(format!(
            "{} has local content; refusing to replace it with a recovered version",
            pair.subject_rel
        )));
    }
    let lock = crate::adoption::AdoptedSubjects::for_id(layout, &pair.id)?;
    if lock.pending(&pair.id)?.as_ref() != Some(pending) {
        return Err(Error::Conflict(format!(
            "{} changed while recovering its accepted version",
            pair.evid_rel
        )));
    }
    let mut transaction = layout.journal().begin("replay")?;
    let result = (|| {
        if !pair.subject_path.exists() || replace {
            transaction.stage_path(&pair.subject_path, staged)?;
        }
        work.stage_materialized(&pair.id, snapshot, &mut transaction)?;
        lock.stage_restored_state(layout, &mut transaction, &pair.id, state)
    })();
    if let Err(error) = result {
        transaction.abort();
        return Err(error);
    }
    Ok(transaction.commit()?)
}

#[cfg(test)]
#[path = "tests/replay_integrity.rs"]
mod integrity_tests;
