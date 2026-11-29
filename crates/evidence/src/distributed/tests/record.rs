#![allow(clippy::unwrap_used)]

use super::*;
use crate::format::ReplayState;

fn notes() -> Record {
    Record::new(
        "notes".into(),
        "wiki/notes.md.evid".into(),
        "version = 1\nid = \"notes\"\n".into(),
    )
}

#[test]
fn only_the_canonical_bytes_can_be_read_by_record_hash() {
    let record = notes();
    let bytes = record.encode().unwrap();
    let id = ObjectId::of(&bytes);
    assert_eq!(Record::decode(id, &bytes).unwrap(), record);
    let other = ObjectId::of(b"other object");
    assert!(
        Record::decode(other, &bytes)
            .unwrap_err()
            .to_string()
            .contains("invalid record hash")
    );

    let mut formatted = bytes;
    formatted.extend_from_slice(b"\n");
    let same_record: Record = serde_json::from_slice(&formatted).unwrap();
    assert_eq!(same_record, record);
    let err = Record::decode(ObjectId::of(&formatted), &formatted).unwrap_err();
    assert!(err.to_string().contains("noncanonical record"), "{err}");
    let broken = b"not JSON";
    assert!(matches!(
        Record::decode(ObjectId::of(broken), broken),
        Err(Error::Io { .. })
    ));
}

#[test]
fn record_encoding_and_decoding_accept_the_exact_size_limit() {
    const LIMIT: usize = 4 * 1024 * 1024;
    let mut record = notes();
    record.definition.push('#');
    let prefix_size = serde_json::to_vec(&record).unwrap().len();
    record.definition.push_str(&"x".repeat(LIMIT - prefix_size));

    let accepted = record.encode().unwrap();
    assert_eq!(accepted.len(), LIMIT);
    assert!(matches!(
        Record::decode(ObjectId::of(&accepted), &accepted),
        Ok(decoded) if decoded == record
    ));

    record.definition.push('x');
    assert!(matches!(record.encode(), Err(Error::Invalid(message))
        if message == "evidence record exceeds the size limit"));
    let oversized = serde_json::to_vec(&record).unwrap();
    assert_eq!(oversized.len(), LIMIT + 1);
    let id = ObjectId::of(&oversized);
    assert!(
        matches!(Record::decode(id, &oversized), Err(Error::Invalid(message))
        if message == format!("invalid record hash {id}"))
    );
}

#[test]
fn encodes_only_consistent_record_paths_identities_and_branch_metadata() {
    let candidate = notes();
    for path in [
        "",
        "/notes.md.evid",
        "../notes.md.evid",
        "wiki/./notes.md.evid",
        "wiki//notes.md.evid",
        "C:/notes.md.evid",
        "wiki\\notes.md.evid",
        "wiki/.GiT/notes.md.evid",
        ".Evidence/notes.md.evid",
        "wiki/notes\t.md.evid",
        "wiki/notes.md",
    ] {
        let record = Record {
            path: path.into(),
            ..candidate.clone()
        };
        assert!(matches!(record.encode(), Err(Error::Invalid(_))), "{path}");
    }
    for record in [
        Record {
            version: 2,
            ..candidate.clone()
        },
        Record {
            id: "other".into(),
            ..candidate.clone()
        },
        Record {
            id: "bad id".into(),
            ..candidate.clone()
        },
        Record {
            definition: "version = 1\nid = \"notes\"\nsubject = \"../private.md\"\n".into(),
            ..candidate.clone()
        },
        Record {
            branch: "work".into(),
            ..candidate.clone()
        },
        Record {
            branch: "work".into(),
            line: "invalid".into(),
            ..candidate.clone()
        },
        Record {
            branch: "a".repeat(129),
            line: ObjectId::of(b"line").to_string(),
            ..candidate.clone()
        },
    ] {
        assert!(
            matches!(record.encode(), Err(Error::Invalid(_))),
            "{record:?}"
        );
    }
    let branch = Record {
        branch: "a".repeat(128),
        line: ObjectId::of(b"line").to_string(),
        ..candidate
    };
    let bytes = branch.encode().unwrap();
    assert_eq!(
        Record::decode(ObjectId::of(&bytes), &bytes).unwrap(),
        branch
    );
}

#[test]
fn validates_parent_order_conflict_fields_and_snapshot_dependencies() {
    let candidate = notes();
    let mut parents = vec![ObjectId::of(b"left"), ObjectId::of(b"right")];
    parents.sort_unstable();
    let conflict = Record {
        kind: RecordKind::Conflict,
        parents,
        conflicts: vec!["subject".into()],
        ..candidate.clone()
    };
    let bytes = conflict.encode().unwrap();
    assert_eq!(
        Record::decode(ObjectId::of(&bytes), &bytes).unwrap(),
        conflict
    );
    let duplicate = vec![conflict.parents[0]; 2];
    let reversed: Vec<_> = conflict.parents.iter().rev().copied().collect();
    for record in [
        Record {
            parents: duplicate,
            ..conflict.clone()
        },
        Record {
            parents: reversed,
            ..conflict.clone()
        },
        Record {
            parents: vec![conflict.parents[0]],
            ..conflict.clone()
        },
        Record {
            conflicts: Vec::new(),
            ..conflict.clone()
        },
        Record {
            kind: RecordKind::Define,
            ..conflict
        },
    ] {
        assert!(
            matches!(record.encode(), Err(Error::Invalid(_))),
            "{record:?}"
        );
    }
    let replay = ReplayState {
        version: ReplayState::VERSION,
        object: ObjectId::of(b"replay"),
        inputs: vec!["log".into(), "source#β".into()],
    };
    let mut record = Record {
        dependencies: replay.inputs.iter().cloned().collect(),
        lock: Entry {
            replay: Some(replay.clone()),
            ..Entry::default()
        },
        ..candidate
    };
    let bytes = record.encode().unwrap();
    assert_eq!(
        Record::decode(ObjectId::of(&bytes), &bytes).unwrap(),
        record
    );
    for replay in [
        ReplayState {
            version: 2,
            ..replay.clone()
        },
        ReplayState {
            inputs: Vec::new(),
            ..replay.clone()
        },
        ReplayState {
            inputs: vec!["log".into(), "log".into()],
            ..replay.clone()
        },
        ReplayState {
            inputs: vec!["source#β".into(), "log".into()],
            ..replay.clone()
        },
        ReplayState {
            inputs: vec!["missing".into()],
            ..replay
        },
    ] {
        record.lock.replay = Some(replay);
        assert!(
            matches!(record.encode(), Err(Error::Invalid(_))),
            "{record:?}"
        );
    }
    record.lock.replay = None;
    for dependency in ["notes", "source#", "source#\n", "#member"] {
        record.dependencies = BTreeSet::from([dependency.into()]);
        assert!(
            matches!(record.encode(), Err(Error::Invalid(_))),
            "{record:?}"
        );
    }
}

#[test]
fn addressed_records_are_immutable_and_inventory_skips_foreign_names() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("records");
    assert!(list(&root).unwrap().is_empty());
    let payload = notes().encode().unwrap();
    let id = ObjectId::of(&payload);
    let path = addressed(&root, id);
    assert!(read(&path, payload.len()).unwrap().is_none());
    assert!(put(&path, &payload).unwrap());
    assert!(!put(&path, &payload).unwrap());
    assert_eq!(read(&path, payload.len()).unwrap(), Some(payload.clone()));
    assert!(matches!(
        read(&path, payload.len() - 1),
        Err(Error::Invalid(_))
    ));
    let mut different = payload.clone();
    different[0] ^= 1;
    assert!(
        put(&path, &different)
            .unwrap_err()
            .to_string()
            .contains("immutable file")
    );
    assert_eq!(fs::read(&path).unwrap(), payload);
    assert!(matches!(read(&root, usize::MAX), Err(Error::Invalid(_))));
    fs::write(root.join("foreign"), b"ignore me").unwrap();
    fs::write(root.join("zz"), b"ignore me").unwrap();
    fs::write(path.with_file_name("foreign"), b"ignore me").unwrap();
    assert_eq!(list(&root).unwrap(), vec![id]);
}
