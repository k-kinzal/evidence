#![allow(clippy::unwrap_used)]

use super::*;
use crate::format::ReplayState;
use evidence_ledger::{decode_record, encode_record};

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
    let bytes = encode_record(&record).unwrap();
    let id = ObjectId::of(&bytes);
    assert_eq!(decode_record::<Record>(id, &bytes).unwrap(), record);
    let other = ObjectId::of(b"other object");
    assert!(
        decode_record::<Record>(other, &bytes)
            .unwrap_err()
            .to_string()
            .contains("invalid record hash")
    );

    let mut formatted = bytes;
    formatted.extend_from_slice(b"\n");
    let same_record: Record = serde_json::from_slice(&formatted).unwrap();
    assert_eq!(same_record, record);
    let err = decode_record::<Record>(ObjectId::of(&formatted), &formatted).unwrap_err();
    assert!(err.to_string().contains("noncanonical record"), "{err}");
    let broken = b"not JSON";
    assert!(matches!(
        decode_record::<Record>(ObjectId::of(broken), broken),
        Err(evidence_ledger::Error::Io { .. })
    ));
}

#[test]
fn record_encoding_and_decoding_accept_the_exact_size_limit() {
    const LIMIT: usize = 4 * 1024 * 1024;
    let mut record = notes();
    record.definition.push('#');
    let prefix_size = serde_json::to_vec(&record).unwrap().len();
    record.definition.push_str(&"x".repeat(LIMIT - prefix_size));

    let accepted = encode_record(&record).unwrap();
    assert_eq!(accepted.len(), LIMIT);
    assert!(matches!(
        decode_record::<Record>(ObjectId::of(&accepted), &accepted),
        Ok(decoded) if decoded == record
    ));

    record.definition.push('x');
    assert!(
        matches!(encode_record(&record), Err(evidence_ledger::Error::Invalid(message))
        if message == "evidence record exceeds the size limit")
    );
    let oversized = serde_json::to_vec(&record).unwrap();
    assert_eq!(oversized.len(), LIMIT + 1);
    let id = ObjectId::of(&oversized);
    assert!(
        matches!(decode_record::<Record>(id, &oversized), Err(evidence_ledger::Error::Invalid(message))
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
        assert!(
            matches!(
                encode_record(&record),
                Err(evidence_ledger::Error::Invalid(_))
            ),
            "{path}"
        );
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
            matches!(
                encode_record(&record),
                Err(evidence_ledger::Error::Invalid(_))
            ),
            "{record:?}"
        );
    }
    let branch = Record {
        branch: "a".repeat(128),
        line: ObjectId::of(b"line").to_string(),
        ..candidate
    };
    let bytes = encode_record(&branch).unwrap();
    assert_eq!(
        decode_record::<Record>(ObjectId::of(&bytes), &bytes).unwrap(),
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
    let bytes = encode_record(&conflict).unwrap();
    assert_eq!(
        decode_record::<Record>(ObjectId::of(&bytes), &bytes).unwrap(),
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
            matches!(
                encode_record(&record),
                Err(evidence_ledger::Error::Invalid(_))
            ),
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
    let bytes = encode_record(&record).unwrap();
    assert_eq!(
        decode_record::<Record>(ObjectId::of(&bytes), &bytes).unwrap(),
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
            matches!(
                encode_record(&record),
                Err(evidence_ledger::Error::Invalid(_))
            ),
            "{record:?}"
        );
    }
    record.lock.replay = None;
    for dependency in ["notes", "source#", "source#\n", "#member"] {
        record.dependencies = BTreeSet::from([dependency.into()]);
        assert!(
            matches!(
                encode_record(&record),
                Err(evidence_ledger::Error::Invalid(_))
            ),
            "{record:?}"
        );
    }
}

#[test]
fn retains_the_address_and_wire_bytes_of_a_pre_split_record() {
    let bytes = br#"{"version":1,"id":"notes","line":"main","branch":"main","parents":[],"kind":"define","at":"2026-11-29T04:44:09.230221Z","path":"notes.md.evid","definition":"version = 1\nid = \"notes\"\n\n[[primary]]\nselect = { whole = true }\n","dependencies":[],"local_only":"the private editable subject has no replay inputs"}"#;
    let id = "sha256:b190354fd759eba71d3e57766c86e76b4db3c2009dccb3fe867d605a7e364eae"
        .parse()
        .unwrap();
    let record = decode_record::<Record>(id, bytes).unwrap();
    assert_eq!(encode_record(&record).unwrap(), bytes);
    let dir = tempfile::tempdir().unwrap();
    let ledger = evidence_ledger::Ledger::at(dir.path());
    assert_eq!(ledger.save(&record).unwrap(), id);
    assert_eq!(ledger.record(id).unwrap(), Some(record));
}

#[test]
fn legacy_public_links_keep_their_wire_identity() {
    let mut record = notes();
    let object = ObjectId::of(b"object");
    let manifest = ObjectId::of(b"manifest");
    let plain = String::from_utf8(encode_record(&record).unwrap()).unwrap();
    let (prefix, _) = plain.rsplit_once('}').unwrap();
    let old = format!(r#"{prefix},"assessments":{{"{object}":"{manifest}"}}}}"#);
    let id = ObjectId::of(old.as_bytes());
    let decoded = decode_record::<Record>(id, old.as_bytes()).unwrap();
    assert_eq!(
        decoded.linked_objects(None).unwrap().get(&object),
        Some(&manifest)
    );
    assert_eq!(encode_record(&decoded).unwrap(), old.as_bytes());

    record
        .attachments
        .insert("example".into(), [(object, manifest)].into());
    let bytes = encode_record(&record).unwrap();
    assert_ne!(ObjectId::of(&bytes), id);
    let new = decode_record::<Record>(ObjectId::of(&bytes), &bytes).unwrap();
    assert_eq!(
        new.linked_objects(Some("example")).unwrap().get(&object),
        Some(&manifest)
    );
}
