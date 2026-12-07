#![allow(clippy::unwrap_used)]

use evidence_ledger::confidentiality::{SALT_LEN, seal_dual_wrap};

use super::*;
use crate::format::EVID_SCHEMA_URL;

#[test]
fn recovery_rejects_truncated_and_invalid_authenticated_replay_frames() {
    const METADATA_LIMIT: usize = 4 * 1024 * 1024;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    crate::Project::init(root).unwrap();
    fs::write(
        root.join("input.txt.evid"),
        format!("\"$schema\" = \"{EVID_SCHEMA_URL}\"\nid = 'input'\n"),
    )
    .unwrap();
    let original = b"private archive input\n";
    fs::write(root.join("input.txt"), original).unwrap();
    let layout = Layout::open(root).unwrap();
    let _lock = layout.lock().unwrap();
    let layout = layout.writable().unwrap();
    let ws = Workspace::load(&layout).unwrap();
    let store = layout.shared_objects();
    let inputs = vec!["input".to_owned()];

    let missing = ConfidentialSnapshot {
        object: ObjectId::of(b"absent replay frame"),
        project_key_wrap: None,
        inputs_wrap: Some("00".repeat(SALT_LEN + 16)),
        inputs: inputs.clone(),
    };
    assert_eq!(
        open_snapshot(&layout, &ws, "result", &missing).unwrap(),
        None
    );

    let bad_wrap_len = ConfidentialSnapshot {
        object: store
            .put(Visibility::Confidential, b"short frame".as_slice())
            .unwrap(),
        project_key_wrap: None,
        inputs_wrap: Some("73686f7274".into()),
        inputs: inputs.clone(),
    };
    let error = open_snapshot(&layout, &ws, "result", &bad_wrap_len).unwrap_err();
    assert!(
        matches!(error, Error::Invalid(message) if message == "invalid possession wrap length")
    );

    let encode_metadata = |metadata: &[u8]| {
        let mut files = input_files(&layout, &ws, &inputs).unwrap().unwrap();
        let sealed = seal_dual_wrap(
            &store,
            "result",
            ObjectKind::Blob,
            metadata,
            &b""[..],
            None,
            Some((&inputs, &mut files)),
        )
        .unwrap();
        ConfidentialSnapshot {
            object: sealed.object,
            project_key_wrap: sealed.master_key_wrap,
            inputs_wrap: sealed.possession_wrap,
            inputs: sealed.dependencies,
        }
    };
    let missing_inputs = serde_json::to_vec(&State::default()).unwrap();
    let mut at_limit = missing_inputs.clone();
    at_limit.resize(METADATA_LIMIT, b' ');
    for (metadata, expected) in [
        (at_limit.as_slice(), "invalid restored inputs"),
        (b"{".as_slice(), "invalid restored state"),
        (missing_inputs.as_slice(), "invalid restored inputs"),
    ] {
        let error = open_snapshot(&layout, &ws, "result", &encode_metadata(metadata)).unwrap_err();
        assert!(
            matches!(&error, Error::Invalid(message) if message == expected),
            "{error:?}"
        );
        assert_eq!(fs::read(root.join("input.txt")).unwrap(), original);
        assert!(!root.join("result").exists());
    }
}

#[cfg(unix)]
#[test]
fn authenticated_replay_requires_the_recorded_snapshot_and_input_version() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    crate::Project::init(root).unwrap();
    let input = b"recorded private input\n";
    fs::write(root.join("input.txt"), input).unwrap();
    fs::write(
        root.join("input.txt.evid"),
        format!("\"$schema\" = \"{EVID_SCHEMA_URL}\"\nid = 'input'\n"),
    )
    .unwrap();
    fs::write(
        root.join("result.txt.evid"),
        format!(
            "\"$schema\" = \"{EVID_SCHEMA_URL}\"\n\
             id = 'result'\n\
             [evidence]\n\
             from = ['input']\n\
             by = 'copy'\n\
             [commands.copy]\n\
             run = ['cp', '{{input.input}}', '{{output}}']\n"
        ),
    )
    .unwrap();
    let mut project = crate::Project::open(root).unwrap();
    let updated = project.update(&crate::UpdateOptions::default()).unwrap();
    assert!(!updated.has_failures(), "{updated:?}");
    let state = project.pair("result").unwrap().state();
    let expected = ObjectId::of(input);
    let content = state.content.as_ref().unwrap();
    assert_eq!(content.snapshot, expected);
    assert_eq!(content.storage, SnapshotStorage::Encrypted);

    let layout = Layout::open(root).unwrap();
    let _lock = layout.lock().unwrap();
    let ws = Workspace::load(&layout).unwrap();
    let captures = layout.shared_objects();
    let inputs = vec!["input".to_owned()];
    let encode = |state: &State| {
        let metadata = serde_json::to_vec(state).unwrap();
        let mut files = input_files(&layout, &ws, &inputs).unwrap().unwrap();
        let sealed = seal_dual_wrap(
            &captures,
            "result",
            ObjectKind::Blob,
            &metadata,
            &input[..],
            None,
            Some((&inputs, &mut files)),
        )
        .unwrap();
        ConfidentialSnapshot {
            object: sealed.object,
            project_key_wrap: sealed.master_key_wrap,
            inputs_wrap: sealed.possession_wrap,
            inputs: sealed.dependencies,
        }
    };
    assert_eq!(
        open_snapshot(&layout, &ws, "result", &encode(&state)).unwrap(),
        Some(expected)
    );

    let mut public_baseline = state.clone();
    public_baseline.shared_baseline = Some(expected);
    let mut wrong_subject = state.clone();
    wrong_subject.content.as_mut().unwrap().snapshot = ObjectId::of(b"wrong subject");
    let mut plaintext = state.clone();
    plaintext.content.as_mut().unwrap().storage = SnapshotStorage::Plain;
    let mut wrong_input = state;
    wrong_input
        .runs
        .get_mut("copy")
        .unwrap()
        .inputs
        .get_mut("input")
        .unwrap()
        .snapshot = ObjectId::of(b"wrong input version");
    for (state, expected) in [
        (public_baseline, "invalid restored snapshot"),
        (wrong_subject, "invalid restored snapshot"),
        (plaintext, "invalid restored snapshot"),
        (wrong_input, "invalid restored input version"),
    ] {
        let error = open_snapshot(&layout, &ws, "result", &encode(&state)).unwrap_err();
        assert!(
            matches!(&error, Error::Invalid(message) if message == expected),
            "{error:?}"
        );
        assert_eq!(fs::read(root.join("input.txt")).unwrap(), input);
        assert_eq!(fs::read(root.join("result.txt")).unwrap(), input);
    }
}
