//! Portable encrypted revisions saved by ordinary Evidence updates.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read, Seek};
use std::path::Path;

use argon2::{Algorithm, Argon2, Block, Params, Version};
use evidence_ledger::Domain;
use evidence_ledger::objects::{EncryptionKey, Hasher, ObjectId, ObjectKind, ObjectRef, Store};
use zeroize::Zeroizing;

use crate::format::{PendingSnapshot, Production, ReplayState, SnapshotStorage, State};
use crate::layout::Layout;
use crate::snapshot::{Resolver, disk_snapshot};
use crate::workspace::{Pair, Workspace};
use crate::{Error, Result};

const SALT: usize = 16;
const STATE_LIMIT: u64 = 4 * 1024 * 1024;

pub(crate) fn publish(
    layout: &Layout,
    resolver: &Resolver<'_>,
    pair: &Pair,
    state: &State,
    subject: Option<(ObjectRef, Option<SnapshotStorage>)>,
    previous: Option<(&ReplayState, &State)>,
) -> Result<Option<ReplayState>> {
    let grant = pair.file.grant();
    if !layout.config().config.store.encryption_enabled()
        || pair.outside_project
        || grant == crate::format::Grant::LocalOnly
    {
        return Ok(None);
    }
    let Some((object, Some(SnapshotStorage::Encrypted))) = subject else {
        return Ok(None);
    };
    let store = resolver.store;
    let encrypted = store.scoped(evidence_ledger::objects::Storage::Encrypted);
    if grant == crate::format::Grant::ProjectKey {
        if pair
            .file
            .subject_writer()
            .is_some_and(Production::is_acquisition)
        {
            return Ok(None);
        }
        let key = layout
            .key()
            .ok_or_else(|| Error::Invalid("missing project key".into()))?;
        let context = project_context(&pair.id);
        return publish_body(
            layout,
            &encrypted,
            object,
            state,
            key,
            &context,
            &[],
            Vec::new(),
            ReplayState::PROJECT_KEY,
        );
    }
    if pair.membership.is_some()
        || pair.file.members.is_some()
        || pair
            .file
            .subject_writer()
            .is_some_and(Production::uses_previous_subject)
    {
        return Ok(None);
    }
    let Some(dependencies) = dependencies(&pair.id, state) else {
        return Ok(None);
    };
    if pair
        .file
        .claims
        .iter()
        .chain(state.generated.values().flatten())
        .flat_map(|c| &c.evidence)
        .any(|r| r.id() == pair.id && r.is_fixed())
    {
        return Ok(None);
    }
    let plain = store.scoped(evidence_ledger::objects::Storage::Plain);
    if !dependencies
        .values()
        .any(|(id, class, _)| *class == Some(SnapshotStorage::Encrypted) && !plain.contains(id))
    {
        return Ok(None);
    }
    for reference in pair.file.claims.iter().flat_map(|claim| &claim.evidence) {
        if reference.id() == pair.id && !reference.is_fixed() {
            continue;
        }
        let Some(version) = resolver.version_of(reference).ok() else {
            return Ok(None);
        };
        if !dependencies
            .get(reference.id())
            .is_some_and(|(id, storage, tree)| {
                *id == version.snapshot()
                    && *storage == version.storage()
                    && tree.is_none_or(|tree| tree == (version.object().kind == ObjectKind::Tree))
            })
        {
            return Ok(None);
        }
    }
    if dependencies.len() > 256 {
        return Ok(None);
    }
    let mut inputs = Vec::new();
    let mut snapshots = Vec::new();
    for (id, (snapshot, class, directory)) in dependencies {
        let source = class.map_or_else(|| store.clone(), |class| store.scoped(class.into()));
        let Some(kind) = directory
            .map(|tree| {
                if tree {
                    ObjectKind::Tree
                } else {
                    ObjectKind::Blob
                }
            })
            .or_else(|| source.kind(&snapshot))
        else {
            return Ok(None);
        };
        inputs.push(id);
        snapshots.push((source, snapshot, kind));
    }
    if let Some((replay, old_state)) = previous
        && contains(layout, replay)
        && same_basis(&pair.id, old_state, state)
    {
        return Ok(Some(replay.clone()));
    }
    let mut files = Vec::new();
    for (source, snapshot, kind) in snapshots {
        let file = snapshot_stream(layout, &source, snapshot, kind)?;
        files.push(Input { file, kind });
    }
    let mut salt = [0; SALT];
    getrandom::fill(&mut salt)
        .map_err(|_| Error::Invalid("system randomness unavailable".into()))?;
    let context = context(&pair.id, &inputs)?;
    let digest = prehash_stream(&salt, &context, &mut files)?;
    let key = derive(&salt, &digest)?;
    publish_body(
        layout,
        &encrypted,
        object,
        state,
        &key,
        &context,
        &salt,
        inputs,
        ReplayState::VERSION,
    )
}

fn project_context(id: &str) -> Vec<u8> {
    [b"evidence-project-subject/v1\0".as_slice(), id.as_bytes()].concat()
}

#[allow(clippy::too_many_arguments)]
fn publish_body(
    layout: &Layout,
    encrypted: &Store,
    subject: ObjectRef,
    state: &State,
    key: &EncryptionKey,
    context: &[u8],
    prefix: &[u8],
    inputs: Vec<String>,
    version: u32,
) -> Result<Option<ReplayState>> {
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
    let metadata =
        Zeroizing::new(serde_json::to_vec(&portable).map_err(|e| Error::Invalid(e.to_string()))?);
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
        .write_stream(Domain::Replay, |writer| {
            writer.write_all(prefix).map_err(|e| replay_io(&e))?;
            key.encrypt_object(reader, writer, context)
                .map_err(|e| replay_io(&e))?;
            Ok::<_, Error>(())
        })?;
    Ok(Some(ReplayState {
        version,
        object,
        inputs,
    }))
}

type Dependencies = BTreeMap<String, (ObjectId, Option<SnapshotStorage>, Option<bool>)>;

fn same_basis(id: &str, before: &State, after: &State) -> bool {
    before.content.as_ref().is_some_and(|content| {
        after.content.as_ref().is_some_and(|next| {
            next.snapshot == content.snapshot
                && next.storage == content.storage
                && next.production == content.production
        })
    }) && before.generated == after.generated
        && before.pins == after.pins
        && before.runs.len() == after.runs.len()
        && before.runs.iter().all(|(name, run)| {
            after.runs.get(name).is_some_and(|next| {
                run.fingerprint == next.fingerprint
                    && run.inputs == next.inputs
                    && run.namespace == next.namespace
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
        let name = reference.key.split([':', '#', '@']).next()?;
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

fn context(id: &str, inputs: &[String]) -> Result<Vec<u8>> {
    serde_json::to_vec(&("evidence-replay-v1", id, inputs))
        .map_err(|e| Error::Invalid(e.to_string()))
}

fn replay_io(error: &io::Error) -> Error {
    Error::Invalid(format!("replay stream: {error}"))
}

fn prehash_stream(
    salt: &[u8; SALT],
    context: &[u8],
    inputs: &mut [Input],
) -> Result<Zeroizing<[u8; 32]>> {
    let mut hasher = Hasher::new();
    hasher.update(b"evidence-replay-kdf/v1\0");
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
    Ok(Zeroizing::new(*hasher.finish().as_bytes()))
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(crate) enum AcquisitionProof {
    Public { snapshot: ObjectRef },
    Project { key: ObjectId, sealed: String },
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
        let context = [b"evidence-acquisition/v2\0".as_slice(), pair.id.as_bytes()].concat();
        let bytes = serde_json::to_vec(&snapshot).map_err(|e| Error::Invalid(e.to_string()))?;
        let sealed = key.seal(&context, &bytes).map_err(|e| replay_io(&e))?;
        Ok(Self::Project {
            key: key.id(),
            sealed: hex::encode(sealed),
        })
    }

    pub(crate) fn verifies(&self, layout: &Layout, id: &str, snapshot: ObjectRef) -> Result<bool> {
        match self {
            Self::Public { snapshot: expected } => Ok(*expected == snapshot),
            Self::Project { key, sealed } => {
                let owner = layout
                    .key()
                    .filter(|owner| owner.id() == *key)
                    .ok_or_else(|| {
                        Error::Invalid("project key required to verify acquisition".into())
                    })?;
                let context = [b"evidence-acquisition/v2\0".as_slice(), id.as_bytes()].concat();
                let ciphertext = hex::decode(sealed)
                    .map_err(|_| Error::Invalid("invalid acquisition ciphertext".into()))?;
                let clear = owner
                    .open(&context, &ciphertext)
                    .map_err(|e| replay_io(&e))?;
                let expected: ObjectRef =
                    serde_json::from_slice(&clear).map_err(|e| Error::Invalid(e.to_string()))?;
                Ok(expected == snapshot)
            }
        }
    }
}

fn derive(salt: &[u8; SALT], digest: &[u8; 32]) -> Result<EncryptionKey> {
    let params = Params::new(65_536, 3, 4, Some(32))
        .map_err(|_| Error::Invalid("invalid replay key parameters".into()))?;
    let mut blocks = Zeroizing::new(vec![Block::default(); params.block_count()]);
    let mut key = Zeroizing::new([0; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into_with_memory(digest, salt, key.as_mut(), blocks.as_mut_slice())
        .map_err(|_| Error::Invalid("cannot derive replay key".into()))?;
    Ok(EncryptionKey::new(key))
}

pub(crate) fn contains(layout: &Layout, replay: &ReplayState) -> bool {
    layout
        .shared_objects()
        .contains(Domain::Replay, &replay.object)
}

/// Attempts to materialize locked accepted revisions whose fixed inputs are already present.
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
                    let text = fs::read_to_string(&pair.evid_path)
                        .map_err(|e| Error::io(&pair.evid_path, e))?;
                    let Some(value) = crate::adoption::AdoptedSubjects::for_id(layout, &pair.id)?
                        .pending(&text)?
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
    let objects = layout.shared_objects();
    if !objects.contains(Domain::Replay, &replay.object) {
        return Ok(None);
    }
    let verify_parts = || {
        objects.copy_from([evidence_ledger::ObjectRoot::replay(replay.object)], |_| {
            Ok(None)
        })
    };
    let mut stream = objects.open(Domain::Replay, &replay.object)?;
    let (key, context, inputs, marker) = if replay.version == ReplayState::PROJECT_KEY {
        let Some(key) = layout.key() else {
            return Ok(None);
        };
        (key.clone(), project_context(id), Vec::new(), replay.object)
    } else {
        let Some(mut inputs) = input_files(layout, ws, &replay.inputs)? else {
            verify_parts()?;
            return Ok(None);
        };
        let mut salt = [0; SALT];
        stream.read_exact(&mut salt).map_err(|e| replay_io(&e))?;
        let context = context(id, &replay.inputs)?;
        let digest = prehash_stream(&salt, &context, &mut inputs)?;
        (
            derive(&salt, &digest)?,
            context,
            inputs,
            ObjectId::of(digest.as_slice()),
        )
    };
    if tried.insert(id.to_owned(), marker) == Some(marker) {
        return Ok(None);
    }
    let tmp = staging_dir(layout)?;
    let mut decoded = tempfile::tempfile_in(tmp.path()).map_err(|e| replay_io(&e))?;
    match key.decrypt_object(stream, &mut decoded, &context) {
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
    let mut metadata = Zeroizing::new(vec![
        0;
        usize::try_from(len)
            .map_err(|e| Error::Invalid(e.to_string()))?
    ]);
    decoded
        .read_exact(&mut metadata)
        .map_err(|e| replay_io(&e))?;
    let mut state: State = serde_json::from_slice(&metadata)
        .map_err(|_| Error::Invalid("invalid restored state".into()))?;
    let deps = if replay.version == ReplayState::PROJECT_KEY {
        BTreeMap::new()
    } else {
        dependencies(id, &state)
            .filter(|deps| deps.keys().eq(replay.inputs.iter()))
            .ok_or_else(|| Error::Invalid("invalid restored inputs".into()))?
    };
    let store = ws.store();
    let encrypted = store.scoped(evidence_ledger::objects::Storage::Encrypted);
    let actual = if directory {
        crate::replay_archive::read(&encrypted, &mut decoded)?
    } else {
        encrypted.put_reader(decoded)?
    };
    if state.shared_baseline.is_some()
        || state.content.as_ref().is_some_and(|s| {
            s.snapshot != actual
                || s.directory.is_some_and(|tree| tree != directory)
                || s.storage == Some(SnapshotStorage::Plain)
        })
    {
        return Err(Error::Invalid("invalid restored snapshot".into()));
    }
    for ((expected, class, directory), mut input) in deps.values().zip(inputs) {
        if directory.is_some_and(|tree| tree != (input.kind == ObjectKind::Tree)) {
            return Err(Error::Invalid("invalid restored input kind".into()));
        }
        let store = store.scoped(class.unwrap_or(SnapshotStorage::Encrypted).into());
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
    state.observation = Some(if replay.version == ReplayState::PROJECT_KEY {
        crate::format::SubjectObservation::RestoredProjectKey
    } else {
        crate::format::SubjectObservation::RestoredFromInputs
    });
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
    let text = fs::read_to_string(&pair.evid_path).map_err(|e| Error::io(&pair.evid_path, e))?;
    let lock = crate::adoption::AdoptedSubjects::for_id(layout, &pair.id)?;
    if lock.pending(&text)?.as_ref() != Some(pending) {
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
        lock.stage_restored_state(layout, &mut transaction, &text, state)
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
