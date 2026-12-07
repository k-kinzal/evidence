#![allow(clippy::unwrap_used)]

use super::*;

#[test]
fn protected_state_distinguishes_malformed_ciphertext_from_invalid_plaintext() {
    let dir = tempfile::tempdir().unwrap();
    let key = evidence_ledger::create_key(&dir.path().join("key")).unwrap();
    let scoped = ScopedKey::local_state(&key).unwrap();
    let context = b"revision-A";
    let state = State::default();
    let bytes = serde_json::to_vec(&state).unwrap();
    let sealed = scoped.seal(context, &bytes).unwrap();
    assert_eq!(open_state(&key, context, &sealed).unwrap(), state);
    assert!(open_state(&key, b"revision-B", &sealed).is_err());
    assert!(open_state(&key, context, b"not ciphertext").is_err());
    let wrong_payload = scoped.seal(context, b"not a state record").unwrap();
    assert_eq!(
        open_state(&key, context, &wrong_payload).unwrap_err(),
        "invalid worktree state"
    );
}

#[test]
fn encrypted_state_rows_in_worktree_index_carry_evenc1_header_and_hide_snapshot_hex() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut project = crate::Project::init(root).unwrap();
    let secret = b"Approved private article content.\n";
    std::fs::write(root.join("article.md"), secret).unwrap();
    std::fs::write(
        root.join("article.md.evid"),
        format!(
            "\"$schema\" = \"{}\"\nid = 'article'\n",
            crate::format::EVID_SCHEMA_URL
        ),
    )
    .unwrap();
    project
        .pin(&crate::PinOptions {
            targets: vec!["article".into()],
            ..crate::PinOptions::default()
        })
        .unwrap();
    let snapshot_hex = evidence_ledger::objects::ObjectId::of(secret).to_hex();
    let rows = evidence_ledger::index::Index::at(root.join(".evidence/private/worktree.sqlite"))
        .entries("state")
        .unwrap();
    assert!(!rows.is_empty());
    assert!(rows.iter().all(|(_, bytes)| {
        bytes.len() > 38
            && bytes[32..].starts_with(b"EVENC1")
            && !bytes
                .windows(snapshot_hex.len())
                .any(|w| w == snapshot_hex.as_bytes())
    }));
}

#[test]
fn pending_snapshot_locks_refuse_replacement_until_their_data_is_restored() {
    use evidence_ledger::objects::ObjectId;

    use crate::adoption::{AcceptedSubject, SharedContent};
    use crate::format::EVID_SCHEMA_URL;
    use crate::state::{ConfidentialSnapshot, PendingSource, PublicSnapshot};

    let dir = tempfile::tempdir().unwrap();
    crate::Project::init(dir.path()).unwrap();
    let layout = Layout::open(dir.path()).unwrap();
    let definition = format!("\"$schema\" = \"{EVID_SCHEMA_URL}\"\nid = 'snapshot'\n");
    let plain = PublicSnapshot {
        object: ObjectId::of(b"plaintext manifest held by the peer"),
        definition: ObjectId::of(definition.as_bytes()),
        directory: false,
    };
    let replay = ConfidentialSnapshot {
        object: ObjectId::of(b"authenticated replay manifest held by the peer"),
        project_key_wrap: None,
        inputs_wrap: Some("deadbeef".into()),
        inputs: vec!["source".into()],
    };
    for (entry, reason) in [
        (
            AcceptedSubject {
                content: Some(SharedContent::Public {
                    snapshot: plain,
                    run: None,
                }),
                ..AcceptedSubject::default()
            },
            "the accepted snapshot is locked; restore its plaintext chunks from Git first",
        ),
        (
            AcceptedSubject {
                content: Some(SharedContent::Confidential(replay)),
                ..AcceptedSubject::default()
            },
            "the accepted snapshot is locked; retrieve its exact input versions first",
        ),
    ] {
        let mut lock = AdoptedSubjects::load(&layout).unwrap();
        lock.replace("snapshot", entry.clone());
        let state = lock.state(&layout, "snapshot").unwrap();
        let pending = state.pending.as_ref().unwrap();
        match &pending.source {
            PendingSource::Public { snapshot, .. } => {
                assert_eq!(Some(*snapshot), entry.public_snapshot());
            }
            PendingSource::Confidential(conf) => {
                assert_eq!(Some(conf), entry.confidential());
            }
        }
        assert_eq!(writable(state).unwrap_err(), reason);
        assert_eq!(lock.entry("snapshot"), entry);
    }
}
