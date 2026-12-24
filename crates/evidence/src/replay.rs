//! Portable encrypted revisions saved by ordinary Evidence updates.
//!
//! Confidential snapshots (unless `visibility = "local"` or managed via `[commands.*.reproduce]`)
//! are encrypted once under a fresh random data encryption key (DEK). The DEK is wrapped for
//! both project-key holders and holders of the exact confidential dependency snapshots.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Seek};
use std::path::Path;

use evidence_ledger::Visibility;
use evidence_ledger::confidentiality::{
    DependencyStream, Envelope, decrypt_dual_wrap_body, seal_dual_wrap, unwrap_dual_wrap_master,
    unwrap_dual_wrap_possession,
};
use evidence_ledger::objects::{
    EncryptionKey, Hasher, ObjectId, ObjectKind, ObjectRef, Store, read_tree_stream,
    write_tree_stream,
};

use crate::format::Command;
use crate::layout::{Layout, RESERVED_PATH_NAMES};
use crate::snapshot::{Resolver, disk_object};
use crate::state::{ConfidentialSnapshot, PendingSnapshot, PendingSource, SnapshotStorage, State};
use crate::workspace::{Knowledge, Workspace};
use crate::{Error, Result};

const STATE_LIMIT: u64 = 4 * 1024 * 1024;

pub(crate) fn publish(
    layout: &Layout,
    resolver: &Resolver<'_>,
    knowledge: &Knowledge,
    state: &State,
    subject: Option<(ObjectRef, Option<SnapshotStorage>)>,
    previous: Option<(&ConfidentialSnapshot, &State)>,
) -> Result<Option<ConfidentialSnapshot>> {
    if !layout.config().config.store.encryption_enabled()
        || knowledge.outside_project
        || knowledge.definition.is_local_only()
    {
        return Ok(None);
    }
    if knowledge
        .definition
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
    let inputs_plan = plan_input_wrap(resolver, knowledge, state);
    let input_ids: Vec<String> = inputs_plan
        .as_ref()
        .map_or_else(Vec::new, |(ids, _)| ids.clone());
    let has_project_key = layout.key().is_some();
    if !has_project_key && inputs_plan.is_none() {
        return Ok(None);
    }

    if let Some((replay, old_state)) = previous
        && contains(layout, replay)
        && same_basis(&knowledge.id, old_state, state)
        && replay.inputs == input_ids
        && replay.project_key_wrap.is_some() == has_project_key
        && replay.inputs_wrap.is_some() == inputs_plan.is_some()
    {
        return Ok(Some(replay.clone()));
    }

    let metadata = portable_state_metadata(state)?;
    let Some(metadata) = metadata else {
        return Ok(None);
    };
    let body = snapshot_stream(layout, &encrypted, object.digest, object.kind)?;
    let mut possession_streams = Vec::new();
    let possession = if let Some((ids, snapshots)) = inputs_plan {
        for (source, snapshot, kind) in snapshots {
            let file = snapshot_stream(layout, &source, snapshot, kind)?;
            possession_streams.push(DependencyStream { kind, file });
        }
        Some(ids)
    } else {
        None
    };
    let sealed = seal_dual_wrap(
        &layout.shared_objects(),
        &knowledge.id,
        object.kind,
        &metadata,
        body,
        layout.key(),
        possession
            .as_deref()
            .map(|ids| (ids, possession_streams.as_mut_slice())),
    )?;

    Ok(Some(ConfidentialSnapshot {
        object: sealed.object,
        project_key_wrap: sealed.master_key_wrap,
        inputs_wrap: sealed.possession_wrap,
        inputs: sealed.dependencies,
    }))
}

type SnapshotSource = (Store, ObjectId, ObjectKind);

fn plan_input_wrap(
    resolver: &Resolver<'_>,
    knowledge: &Knowledge,
    state: &State,
) -> Option<(Vec<String>, Vec<SnapshotSource>)> {
    if knowledge
        .definition
        .subject_producer()
        .and_then(|(_, _, cmd)| cmd)
        .is_some_and(Command::uses_previous_subject)
    {
        return None;
    }
    let deps = dependencies(&knowledge.id, state)?;
    if deps.is_empty() || deps.len() > 256 {
        return None;
    }
    if knowledge
        .definition
        .claims()
        .into_iter()
        .flat_map(|entry| entry.from.refs())
        .any(|r| knowledge.resolve_target(&r.target) == Some(knowledge.id.as_str()) && r.is_fixed())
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
    for reference in knowledge
        .definition
        .claims()
        .into_iter()
        .flat_map(|entry| entry.from.refs())
    {
        let resolved_id = knowledge.resolve_target(&reference.target);
        if resolved_id == Some(knowledge.id.as_str()) && !reference.is_fixed() {
            continue;
        }
        let target_id = resolved_id?;
        let version = resolver.version_of(knowledge, reference).ok()?;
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

fn portable_state_metadata(state: &State) -> Result<Option<Vec<u8>>> {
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
    if let Some(previous) = portable.previous_subject.as_mut() {
        previous.run = None;
    }
    for pin in portable.pins.values_mut() {
        pin.run = None;
        pin.recorded_by = None;
    }
    let metadata = serde_json::to_vec(&portable).map_err(|e| Error::Invalid(e.to_string()))?;
    if metadata.len() as u64 > STATE_LIMIT {
        return Ok(None);
    }
    Ok(Some(metadata))
}

type Dependencies = BTreeMap<String, (ObjectId, Option<SnapshotStorage>, bool)>;

fn same_basis(id: &str, before: &State, after: &State) -> bool {
    before.content.as_ref().is_some_and(|content| {
        after.content.as_ref().is_some_and(|next| {
            next.snapshot == content.snapshot
                && next.directory == content.directory
                && next.storage == content.storage
                && next.command == content.command
        })
    }) && before.pins == after.pins
        && before.runs.len() == after.runs.len()
        && before.runs.iter().all(|(name, run)| {
            after.runs.get(name).is_some_and(|next| {
                run.fingerprint == next.fingerprint
                    && run.inputs == next.inputs
                    && run.execution == next.execution
                    && run.lineage == next.lineage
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
    if let Some(source) = &state.definition_source
        && !add(
            &source.input,
            (source.snapshot, Some(source.storage), false),
        )
    {
        return None;
    }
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

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(crate) enum SnapshotProof {
    Public { snapshot: ObjectRef },
    Project(Envelope),
}

impl SnapshotProof {
    pub(crate) fn new(
        layout: &Layout,
        knowledge: &Knowledge,
        snapshot: ObjectRef,
        storage: Option<SnapshotStorage>,
    ) -> Result<Self> {
        if storage == Some(SnapshotStorage::Plain) {
            return Ok(Self::Public { snapshot });
        }
        let key = layout
            .key()
            .ok_or_else(|| Error::Invalid("missing key for confidential acquisition".into()))?;
        let envelope = Envelope::seal(key, &("evidence-acquisition/v1", &knowledge.id), &snapshot)?;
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

pub(crate) fn contains(layout: &Layout, replay: &ConfidentialSnapshot) -> bool {
    layout
        .shared_objects()
        .contains(Visibility::Confidential, &replay.object)
}

/// Attempts to materialize locked accepted revisions recoverable via project key or exact inputs.
/// Returns their IDs so this update can leave the recovered versions in place.
pub(crate) fn restore_available(
    work: &mut crate::history::Worktree<'_>,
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
        for knowledge in ws.knowledge() {
            if only.is_some_and(|scope| !scope.contains(&knowledge.id))
                || !safe_subject(layout.root(), &knowledge.subject_path)
            {
                continue;
            }
            if restored.contains(&knowledge.id) {
                continue;
            }
            let replacement;
            let pending = if let Some(pending) =
                knowledge.state.as_ref().and_then(|s| s.pending.as_ref())
            {
                pending
            } else if work.replacement(&knowledge.id).is_some() {
                let Some(value) = crate::adoption::AdoptedSubjects::for_id(layout, &knowledge.id)?
                    .pending(&knowledge.id)?
                else {
                    continue;
                };
                replacement = value;
                &replacement
            } else {
                continue;
            };
            let PendingSource::Confidential(replay) = &pending.source else {
                continue;
            };
            if !replay.valid() || replay.inputs.iter().any(|id| id == &knowledge.id) {
                return Err(Error::Invalid(format!(
                    "invalid replay input list for `{}`",
                    knowledge.id
                )));
            }
            let Some(state) = restore(work, ws, knowledge, pending, replay, tried)? else {
                continue;
            };
            round.push((knowledge.id.clone(), state));
        }
        if round.is_empty() {
            break;
        }
        for (id, state) in round {
            if let Some(knowledge) = ws.get_mut(&id) {
                knowledge.state = Some(state);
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
    write_tree_stream(store, snapshot, RESERVED_PATH_NAMES, &mut archive)?;
    archive.rewind().map_err(|e| replay_io(&e))?;
    Ok(archive)
}

fn input_files(
    layout: &Layout,
    ws: &Workspace,
    ids: &[String],
) -> Result<Option<Vec<DependencyStream>>> {
    let mut files = Vec::new();
    for id in ids {
        let Some(knowledge) = ws
            .get(id)
            .filter(|p| safe_subject(layout.root(), &p.subject_path))
        else {
            return Ok(None);
        };
        let path = &knowledge.subject_path;
        let input = match fs::symlink_metadata(path) {
            Ok(meta) if meta.is_file() => DependencyStream {
                file: File::open(path).map_err(|e| Error::io(path, e))?,
                kind: ObjectKind::Blob,
            },
            Ok(meta) if meta.is_dir() => {
                let tmp = staging_dir(layout)?;
                let store = Store::at(tmp.path().join("capture"));
                let kind = ObjectKind::Tree;
                let id = store.put_path_filtered(path, &crate::snapshot::snapshot_filter)?;
                DependencyStream {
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
    work: &mut crate::history::Worktree<'_>,
    ws: &Workspace,
    knowledge: &Knowledge,
    pending: &PendingSnapshot,
    replay: &ConfidentialSnapshot,
    tried: &mut BTreeMap<String, ObjectId>,
) -> Result<Option<State>> {
    let layout = work.layout;
    let Some((state, actual)) = decode(layout, ws, &knowledge.id, replay, tried)? else {
        return Ok(None);
    };
    let tmp = staging_dir(layout)?;
    let body = tmp.path().join("subject");
    ws.store()
        .scoped(evidence_ledger::objects::Storage::Encrypted)
        .materialize_ref(actual, &body)?;
    commit_restored(work, knowledge, pending, actual, &body, &state)?;
    Ok(Some(state))
}

pub(crate) fn open_snapshot(
    layout: &Layout,
    ws: &Workspace,
    id: &str,
    replay: &ConfidentialSnapshot,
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
    replay: &ConfidentialSnapshot,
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
    replay: &ConfidentialSnapshot,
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
    replay: &ConfidentialSnapshot,
    tried: &mut BTreeMap<String, ObjectId>,
) -> Result<Option<(State, ObjectRef)>> {
    let tmp = staging_dir(layout)?;
    decode_into(layout, ws, ws.store(), tmp.path(), id, replay, tried)
}

fn unwrap_dek(
    layout: &Layout,
    ws: &Workspace,
    id: &str,
    replay: &ConfidentialSnapshot,
    tried: &mut BTreeMap<String, ObjectId>,
    verify_parts: &impl Fn() -> evidence_ledger::Result<bool>,
) -> Result<
    Option<(
        EncryptionKey,
        crate::state::SubjectObservation,
        Vec<DependencyStream>,
    )>,
> {
    // 1. Try participant master key wrap first when a key is available.
    if let Some(hex_wrap) = &replay.project_key_wrap
        && let Some(master) = layout.key()
        && let Some(dek) = unwrap_dual_wrap_master(id, replay.object, hex_wrap, master)?
    {
        if tried.insert(id.to_owned(), replay.object) == Some(replay.object) {
            return Ok(None);
        }
        return Ok(Some((
            dek,
            crate::state::SubjectObservation::RestoredProjectKey,
            Vec::new(),
        )));
    }

    // 2. Otherwise try dependency-possession wrap using the exact confidential inputs.
    if let Some(hex_wrap) = &replay.inputs_wrap {
        let Some(mut inputs) = input_files(layout, ws, &replay.inputs)? else {
            verify_parts()?;
            return Ok(None);
        };
        let (marker, dek) =
            unwrap_dual_wrap_possession(id, replay.object, &replay.inputs, hex_wrap, &mut inputs)?;
        if tried.insert(id.to_owned(), marker) == Some(marker) {
            return Ok(None);
        }
        if let Some(dek) = dek {
            return Ok(Some((
                dek,
                crate::state::SubjectObservation::RestoredFromInputs,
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
    replay: &ConfidentialSnapshot,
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
    let mut decoded = tempfile::tempfile_in(scratch_dir).map_err(|e| replay_io(&e))?;
    let Some((kind, metadata)) =
        decrypt_dual_wrap_body(&objects, id, replay.object, &dek, &mut decoded)?
    else {
        verify_parts()?;
        return Ok(None);
    };
    let directory = kind == ObjectKind::Tree;
    let mut state: State = serde_json::from_slice(&metadata)
        .map_err(|_| Error::Invalid("invalid restored state".into()))?;
    let deps = if observation == crate::state::SubjectObservation::RestoredFromInputs {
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
        read_tree_stream(&encrypted, RESERVED_PATH_NAMES, &mut decoded)?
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
            if read_tree_stream(&store, RESERVED_PATH_NAMES, &mut input.file)? != *expected {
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
            kind,
        },
    )))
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
    work: &mut crate::history::Worktree<'_>,
    knowledge: &Knowledge,
    pending: &PendingSnapshot,
    snapshot: ObjectRef,
    staged: &Path,
    state: &State,
) -> Result<()> {
    let layout = work.layout;
    let disk = disk_object(&knowledge.subject_path);
    let replace = disk.is_some()
        && disk != Some(snapshot)
        && work.replacement(&knowledge.id) == disk
        && replaceable(&knowledge.subject_path)?;
    if fs::symlink_metadata(&knowledge.subject_path).is_ok_and(|m| m.is_symlink())
        || knowledge.subject_path.exists() && disk != Some(snapshot) && !replace
    {
        return Err(Error::Conflict(format!(
            "{} has local content; refusing to replace it with a recovered version",
            knowledge.subject_rel
        )));
    }
    let lock = crate::adoption::AdoptedSubjects::for_id(layout, &knowledge.id)?;
    if lock.pending(&knowledge.id)?.as_ref() != Some(pending) {
        return Err(Error::Conflict(format!(
            "{} changed while recovering its accepted version",
            knowledge.evid_rel
        )));
    }
    let mut transaction = layout.journal().begin("replay")?;
    let result = (|| {
        if !knowledge.subject_path.exists() || replace {
            crate::snapshot::check_replaceable(&knowledge.subject_path)?;
            crate::snapshot::restore_executable(staged, lock.entry(&knowledge.id).executable)?;
            transaction.stage_path(&knowledge.subject_path, staged)?;
        }
        work.stage_materialized(&knowledge.id, snapshot, &mut transaction)?;
        lock.stage_restored_state(layout, &mut transaction, &knowledge.id, state)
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
