#![allow(clippy::unwrap_used)]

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

    let missing = ReplayState {
        object: ObjectId::of(b"absent replay frame"),
        project_key_wrap: None,
        inputs_wrap: Some(hex_encode(&[0u8; SALT_LEN + 16])),
        inputs: inputs.clone(),
    };
    assert_eq!(
        open_snapshot(&layout, &ws, "result", &missing).unwrap(),
        None
    );

    let bad_wrap_len = ReplayState {
        object: store
            .put(Visibility::Confidential, b"short frame".as_slice())
            .unwrap(),
        project_key_wrap: None,
        inputs_wrap: Some(hex_encode(b"short")),
        inputs: inputs.clone(),
    };
    let error = open_snapshot(&layout, &ws, "result", &bad_wrap_len).unwrap_err();
    assert!(
        matches!(error, Error::Invalid(message) if message == "invalid replay inputs wrap length")
    );

    let salt = [7; SALT_LEN];
    let dek = EncryptionKey::random().unwrap();
    let encode = |frame: &[u8]| {
        let object = store
            .write_stream(Visibility::Confidential, |writer| {
                dek.encrypt_object(frame, writer, &body_context("result"))
                    .unwrap();
                Ok::<_, Error>(())
            })
            .unwrap();
        let ctx = inputs_wrap_context("result", &inputs, object).unwrap();
        let mut files = input_files(&layout, &ws, &inputs).unwrap().unwrap();
        let digest = prehash_stream(&salt, &ctx, &mut files).unwrap();
        let kek = dependency_key(&salt, &digest).unwrap();
        let wrapped = dek.wrap(&kek, &ctx).unwrap();
        let mut combined = Vec::with_capacity(SALT_LEN + wrapped.len());
        combined.extend_from_slice(&salt);
        combined.extend_from_slice(&wrapped);
        ReplayState {
            object,
            project_key_wrap: None,
            inputs_wrap: Some(hex_encode(&combined)),
            inputs: inputs.clone(),
        }
    };
    let header = |metadata: &[u8]| {
        let mut frame = vec![0];
        frame.extend_from_slice(&(metadata.len() as u64).to_be_bytes());
        frame.extend_from_slice(metadata);
        frame
    };
    let mut oversized = vec![0];
    oversized.extend_from_slice(&(METADATA_LIMIT as u64 + 1).to_be_bytes());
    let missing_inputs = serde_json::to_vec(&State::default()).unwrap();
    let mut at_limit = missing_inputs.clone();
    at_limit.resize(METADATA_LIMIT, b' ');
    for (frame, expected) in [
        (vec![2], "invalid replay snapshot type"),
        (oversized, "invalid replay metadata length"),
        (header(&at_limit), "invalid restored inputs"),
        (header(b"{"), "invalid restored state"),
        (header(&missing_inputs), "invalid restored inputs"),
    ] {
        let error = open_snapshot(&layout, &ws, "result", &encode(&frame)).unwrap_err();
        assert!(
            matches!(&error, Error::Invalid(message) if message == expected),
            "{error:?}"
        );
        assert_eq!(fs::read(root.join("input.txt")).unwrap(), original);
        assert!(!root.join("result").exists());
    }
}

#[test]
fn replay_directory_validates_the_tree_size_before_reading_its_bytes() {
    const TREE_LIMIT: u64 = 64 * 1024 * 1024;
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("cas"));
    let path = dir.path().join("subject");
    fs::create_dir(&path).unwrap();
    fs::write(path.join("notes.txt"), "archived notes\n").unwrap();
    let original = store.put_path(&path).unwrap();
    let mut frame = Vec::new();
    crate::replay_archive::write(&store, original, &mut frame).unwrap();
    let destination = Store::at(dir.path().join("restored"));
    assert_eq!(
        crate::replay_archive::read(&destination, &mut frame.as_slice()).unwrap(),
        original
    );

    let permitted = TREE_LIMIT.to_be_bytes();
    let truncated =
        crate::replay_archive::read(&destination, &mut permitted.as_slice()).unwrap_err();
    assert!(matches!(truncated, Error::Io { path, source }
        if path == Path::new("replay directory") && source.kind() == io::ErrorKind::UnexpectedEof));

    for size in [TREE_LIMIT + 1, u64::MAX] {
        let oversized = size.to_be_bytes();
        let error =
            crate::replay_archive::read(&destination, &mut oversized.as_slice()).unwrap_err();
        assert!(matches!(error, Error::Invalid(message) if message == "invalid replay directory"));
    }
    let restored = dir.path().join("materialized");
    destination.materialize(&original, &restored).unwrap();
    assert_eq!(
        fs::read(restored.join("notes.txt")).unwrap(),
        b"archived notes\n"
    );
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
    let state = project.pair("result").unwrap().file.state();
    let expected = ObjectId::of(input);
    let content = state.content.as_ref().unwrap();
    assert_eq!(content.snapshot, expected);
    assert_eq!(content.storage, SnapshotStorage::Encrypted);

    let layout = Layout::open(root).unwrap();
    let _lock = layout.lock().unwrap();
    let ws = Workspace::load(&layout).unwrap();
    let captures = layout.shared_objects();
    let inputs = vec!["input".to_owned()];
    let salt = [11; SALT_LEN];
    let dek = EncryptionKey::random().unwrap();
    let encode = |state: &State| {
        let metadata = serde_json::to_vec(state).unwrap();
        let mut frame = vec![0];
        frame.extend_from_slice(&(metadata.len() as u64).to_be_bytes());
        frame.extend_from_slice(&metadata);
        frame.extend_from_slice(input);
        let object = captures
            .write_stream(Visibility::Confidential, |writer| {
                dek.encrypt_object(&frame[..], writer, &body_context("result"))
                    .unwrap();
                Ok::<_, Error>(())
            })
            .unwrap();
        let ctx = inputs_wrap_context("result", &inputs, object).unwrap();
        let mut files = input_files(&layout, &ws, &inputs).unwrap().unwrap();
        let digest = prehash_stream(&salt, &ctx, &mut files).unwrap();
        let kek = dependency_key(&salt, &digest).unwrap();
        let wrapped = dek.wrap(&kek, &ctx).unwrap();
        let mut combined = Vec::with_capacity(SALT_LEN + wrapped.len());
        combined.extend_from_slice(&salt);
        combined.extend_from_slice(&wrapped);
        ReplayState {
            object,
            project_key_wrap: None,
            inputs_wrap: Some(hex_encode(&combined)),
            inputs: inputs.clone(),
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
