#![allow(clippy::unwrap_used)]

use super::*;

#[test]
fn protected_state_distinguishes_malformed_ciphertext_from_invalid_plaintext() {
    let dir = tempfile::tempdir().unwrap();
    let key = evidence_ledger::create_key(&dir.path().join("key")).unwrap();
    let context = b"revision-A";
    let state = State::default();
    let bytes = serde_json::to_vec(&state).unwrap();
    let encoded = hex::encode(key.seal(context, &bytes).unwrap());
    assert_eq!(open_state(&key, context, &encoded).unwrap(), state);
    assert_eq!(
        open_state(&key, b"revision-B", &encoded).unwrap_err(),
        "encrypted object authentication failed"
    );
    assert_eq!(
        open_state(&key, context, "not hexadecimal").unwrap_err(),
        "invalid protected evidence ciphertext"
    );
    let wrong_payload = hex::encode(key.seal(context, b"not a state record").unwrap());
    assert_eq!(
        open_state(&key, context, &wrong_payload).unwrap_err(),
        "invalid worktree state"
    );
}

#[test]
fn pending_snapshot_locks_refuse_replacement_until_their_data_is_restored() {
    use evidence_ledger::objects::ObjectId;

    use crate::format::{PlainSnapshot, ReplayState};
    use crate::lockfile::Entry;

    let dir = tempfile::tempdir().unwrap();
    crate::Project::init(dir.path()).unwrap();
    let layout = Layout::open(dir.path()).unwrap();
    let definition = "version = 1\nid = 'snapshot'\n";
    let plain = PlainSnapshot {
        object: ObjectId::of(b"plaintext manifest held by the peer"),
        definition: ObjectId::of(definition.as_bytes()),
        directory: false,
    };
    let replay = ReplayState {
        version: ReplayState::VERSION,
        object: ObjectId::of(b"authenticated replay manifest held by the peer"),
        inputs: vec!["source".into()],
    };
    for (entry, reason) in [
        (
            Entry {
                plain: Some(plain),
                ..Entry::default()
            },
            "the accepted snapshot is locked; restore its plaintext chunks from Git first",
        ),
        (
            Entry {
                replay: Some(replay),
                ..Entry::default()
            },
            "the accepted snapshot is locked; retrieve its exact input versions first",
        ),
    ] {
        let mut lock = LockFile::load(&layout).unwrap();
        lock.replace("snapshot", entry.clone());
        let mut tx = layout.journal().begin("pending-test").unwrap();
        lock.stage(&layout, &mut tx).unwrap();
        tx.commit().unwrap();

        let lock_path = layout.meta_dir().join("evidence.lock");
        let recorded = fs::read(&lock_path).unwrap();
        let lock = LockFile::load(&layout).unwrap();
        let state = lock.state(&layout, definition).unwrap();
        let pending = state.pending.as_ref().unwrap();
        assert_eq!(pending.plain, entry.plain);
        assert_eq!(pending.replay, entry.replay);
        assert_eq!(writable(state).unwrap_err(), reason);
        assert_eq!(fs::read(&lock_path).unwrap(), recorded);
    }
}
