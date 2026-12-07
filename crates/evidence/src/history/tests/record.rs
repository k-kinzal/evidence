#![allow(clippy::unwrap_used)]

use super::*;
use crate::format::EVID_SCHEMA_URL;
use crate::state::ConfidentialSnapshot;
use evidence_ledger::{decode_record, encode_record};

fn notes() -> Record {
    Record::new(
        "notes".into(),
        "wiki/notes.md.evid".into(),
        format!("\"$schema\" = \"{EVID_SCHEMA_URL}\"\nid = \"notes\"\n"),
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
        if message == "record exceeds the size limit")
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
            id: "bad id".into(),
            ..candidate.clone()
        },
        Record {
            definition: format!(
                "\"$schema\" = \"{EVID_SCHEMA_URL}\"\nid = \"notes\"\nsubject = \"../../private.md\"\n"
            ),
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
    let replay = ConfidentialSnapshot {
        object: ObjectId::of(b"replay"),
        project_key_wrap: None,
        inputs_wrap: Some("deadbeef".into()),
        inputs: vec!["log".into(), "source".into()],
    };
    let mut record = Record {
        dependencies: replay.inputs.iter().cloned().collect(),
        adoption: AcceptedSubject {
            content: Some(SharedContent::Confidential(replay.clone())),
            ..AcceptedSubject::default()
        },
        ..candidate
    };
    let bytes = encode_record(&record).unwrap();
    assert_eq!(
        decode_record::<Record>(ObjectId::of(&bytes), &bytes).unwrap(),
        record
    );
    for replay in [
        ConfidentialSnapshot {
            inputs_wrap: None,
            ..replay.clone()
        },
        ConfidentialSnapshot {
            inputs: Vec::new(),
            ..replay.clone()
        },
        ConfidentialSnapshot {
            inputs: vec!["log".into(), "log".into()],
            ..replay.clone()
        },
        ConfidentialSnapshot {
            inputs: vec!["source".into(), "log".into()],
            ..replay.clone()
        },
        ConfidentialSnapshot {
            inputs: vec!["missing".into()],
            ..replay
        },
    ] {
        record.adoption.content = Some(SharedContent::Confidential(replay));
        assert!(
            matches!(
                encode_record(&record),
                Err(evidence_ledger::Error::Invalid(_))
            ),
            "{record:?}"
        );
    }
    record.adoption.content = None;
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
fn rejects_unsupported_and_noncanonical_record_encodings() {
    let mut record = notes();
    record.version = 2;
    assert!(encode_record(&record).is_err());
    record.version = 1;
    let mut bytes = encode_record(&record).unwrap();
    bytes.push(b' ');
    assert!(decode_record::<Record>(ObjectId::of(&bytes), &bytes).is_err());
}

#[test]
fn namespaced_links_survive_a_canonical_round_trip() {
    let mut record = notes();
    let object = ObjectId::of(b"object");
    let manifest = ObjectId::of(b"manifest");
    record
        .derived
        .insert("example".into(), [(object, manifest)].into());
    let bytes = encode_record(&record).unwrap();
    let decoded = decode_record::<Record>(ObjectId::of(&bytes), &bytes).unwrap();
    assert_eq!(
        decoded
            .linked_objects(Some("example"))
            .unwrap()
            .get(&object),
        Some(&manifest)
    );
}
