#![allow(clippy::unwrap_used)]

use super::*;

#[test]
fn line_edits_reconstruct_text_with_the_minimum_number_of_changes() {
    fn distance(old: &[&str], new: &[&str]) -> usize {
        match (old.split_first(), new.split_first()) {
            (None, _) => new.len(),
            (_, None) => old.len(),
            (Some((left, old_rest)), Some((right, new_rest))) => {
                if left == right {
                    distance(old_rest, new_rest)
                } else {
                    1 + distance(old_rest, new).min(distance(old, new_rest))
                }
            }
        }
    }

    let documents: Vec<Vec<&str>> = (0..=4)
        .flat_map(|len| {
            (0..1 << len).map(move |bits| {
                (0..len)
                    .map(|position| {
                        if bits & (1 << position) == 0 {
                            "a\n"
                        } else {
                            "b\n"
                        }
                    })
                    .collect()
            })
        })
        .collect();
    for old in &documents {
        for new in &documents {
            let changes = edits(old, new).unwrap();
            let mut reconstructed = String::new();
            let mut position = 0;
            let mut cost = 0;
            for (start, end, added) in &changes {
                assert!(
                    position <= *start && start <= end && *end <= old.len(),
                    "{changes:?}"
                );
                assert!(*start < *end || !added.is_empty(), "{changes:?}");
                reconstructed.extend(old[position..*start].iter().copied());
                reconstructed.push_str(added);
                cost += end - start + added.split_inclusive('\n').count();
                position = *end;
            }
            reconstructed.extend(old[position..].iter().copied());
            assert_eq!(
                reconstructed,
                new.concat(),
                "{old:?} -> {new:?}: {changes:?}"
            );
            assert_eq!(cost, distance(old, new), "{old:?} -> {new:?}: {changes:?}");
        }
    }
    assert_eq!(
        edits(&["a\n", "b\n"], &["b\n", "a\n"]).unwrap(),
        [(0, 0, "b\n".into()), (1, 2, String::new())]
    );
    assert_eq!(
        edits(&["a\n", "b\n"], &["b\n", "c\n", "a\n", "b\n"]).unwrap(),
        [(0, 0, "b\nc\n".into())]
    );
}

#[test]
fn line_edits_accept_a_four_million_cell_matrix_and_reject_a_larger_one() {
    let old = vec!["line\n"; 1_999];
    let mut new = old.clone();
    new[1_998] = "changed\n";
    assert_eq!(
        edits(&old, &new).unwrap(),
        [(1_998, 1_999, "changed\n".into())]
    );
    new.push("extra\n");
    assert_eq!(edits(&old, &new), None);
}

#[test]
fn concurrent_acquisitions_conflict_even_when_locators_are_ordered() {
    use super::super::record::LocatedSource;

    for (key, versions) in [
        ("version", ["1", "2", "10"]),
        (
            "as_of",
            [
                "2025-01-01T00:00:00Z",
                "2025-01-02T00:00:00Z",
                "2025-02-01T00:00:00Z",
            ],
        ),
        ("version", ["1", "2", "2025-02-01T00:00:00Z"]),
        ("version", ["1", "2", "preview"]),
    ] {
        let store = evidence_ledger::Ledger::in_memory();
        let definition = format!(
            "\"$schema\" = \"{}\"\n\
id = \"source\"\n\
\n\
[evidence]\n\
by = \"fetch\"\n\
\n\
[commands.fetch]\n\
run = [\"cp\", \"input.txt\", \"{{output}}\"]\n\
\n\
[commands.fetch.reproduce]\n\
locate = {{ {key} = \"observed\" }}\n\
run = [\"cp\", \"{{locate.{key}}}\", \"{{output}}\"]\n",
            format::EVID_SCHEMA_URL,
        );
        let mut ancestor = Record::new("source".into(), "source.txt.evid".into(), definition);
        let version = |value: &str| {
            SharedContent::Located(LocatedSource {
                command: "fetch".into(),
                locator: BTreeMap::from([(key.to_owned(), value.to_owned())]),
                proof: None,
            })
        };
        ancestor.adoption.content = Some(version(versions[0]));
        let ancestor_id = store.save(&ancestor).unwrap();
        let mut heads = Vec::new();
        for value in &versions[1..] {
            let mut record = ancestor.clone();
            record.parents = vec![ancestor_id];
            record.adoption.content = Some(version(value));
            heads.push(store.save(&record).unwrap());
        }
        let records = store.records().unwrap();
        let merged = combine(&records, heads, "main", "main", &store.object_store(), None).unwrap();
        assert_eq!(merged.ancestor, Some(ancestor_id));
        assert_eq!(merged.kind, RecordKind::Conflict, "{versions:?}");
        assert_eq!(merged.conflicts, ["locator"]);
        assert_eq!(merged.adoption, ancestor.adoption);
        assert_eq!(
            store.record(store.save(&merged).unwrap()).unwrap(),
            Some(merged)
        );
    }
}

#[test]
fn merges_independent_definition_changes_by_evidence_id() {
    let store = evidence_ledger::Ledger::in_memory();
    let mut base = Record::new(
        "notes".into(),
        "notes.md.evid".into(),
        format!(
            "# Documented notes\n\
\"$schema\" = \"{}\"\n\
id = \"notes\"\n\
\n\
[[evidence]]\n\
id = \"sentence\"\n\
at = \"lines:1\"\n\
from = [\"first\"]\n\
\n\
[meta]\n\
title = \"Original\"\n\
tags = [\"old\"]\n",
            format::EVID_SCHEMA_URL
        ),
    );
    base.dependencies.insert("first".into());
    let ancestor = store.save(&base).unwrap();
    let left = Record {
        parents: vec![ancestor],
        definition: base
            .definition
            .replace("Original", "New title")
            .replace("lines:1", "lines:2"),
        dependencies: BTreeSet::from(["first".into()]),
        ..base.clone()
    };
    let right = Record {
        parents: vec![ancestor],
        definition: format!(
            "{}\n[[evidence]]\nid = \"added\"\nat = \"lines:3\"\nfrom = [\"second\"]\n",
            base.definition
                .replace("tags = [\"old\"]\n", "")
                .replace("from = [\"first\"]", "from = [\"second\"]")
        ),
        dependencies: BTreeSet::from(["second".into()]),
        ..base
    };
    let left_id = store.save(&left).unwrap();
    let right_id = store.save(&right).unwrap();
    let mut parents = vec![right_id, left_id];
    parents.sort_unstable();
    let records = store.records().unwrap();
    let merged = combine(
        &records,
        vec![right_id, left_id, left_id],
        "main",
        "main",
        &store.object_store(),
        None,
    )
    .unwrap();
    assert_eq!(merged.kind, RecordKind::Merge);
    assert_eq!(merged.ancestor, Some(ancestor));
    assert_eq!(merged.parents, parents);
    assert_eq!(
        merged.dependencies,
        BTreeSet::from(["first".into(), "second".into()])
    );
    assert!(merged.conflicts.is_empty());
    assert!(merged.definition.starts_with("# Documented notes\n"));
    let definition = document::definition_in(&merged.definition).unwrap();
    assert_eq!(definition["meta"]["title"].as_str(), Some("New title"));
    assert!(!definition["meta"].as_table().unwrap().contains_key("tags"));
    let evidence = definition["evidence"].as_array().unwrap();
    assert_eq!(evidence.len(), 2);
    assert_eq!(evidence[0]["id"].as_str(), Some("sentence"));
    assert_eq!(evidence[0]["at"].as_str(), Some("lines:2"));
    assert_eq!(evidence[0]["from"][0].as_str(), Some("second"));
    assert_eq!(evidence[1]["id"].as_str(), Some("added"));
    assert_eq!(evidence[1]["at"].as_str(), Some("lines:3"));
    assert_eq!(evidence[1]["from"][0].as_str(), Some("second"));
    let id = store.save(&merged).unwrap();
    assert_eq!(store.record(id).unwrap(), Some(merged));
}

#[test]
fn merging_a_new_method_discards_conflicting_observations_and_requests_a_run() {
    let ledger = evidence_ledger::Ledger::in_memory();
    let base = Record::new(
        "value".into(),
        "value.evid".into(),
        format!(
            "\"$schema\" = \"{}\"\nid = 'value'\nvisibility = 'public'\n[evidence]\nby = 'build'\n[commands.build]\nrun = ['echo','old']\nstdout = true\n[meta]\ntitle = 'original'\n",
            format::EVID_SCHEMA_URL
        ),
    );
    let ancestor = ledger.save(&base).unwrap();
    let parents = [("'old'", "'new'"), ("'original'", "'edited'")].map(|(from, to)| {
        let mut side = base.clone();
        side.parents = vec![ancestor];
        side.definition = side.definition.replace(from, to);
        side.adoption.content = Some(SharedContent::Public {
            snapshot: PublicSnapshot {
                definition: ObjectId::of(side.definition.as_bytes()),
                object: ObjectId::of(to.as_bytes()),
                directory: false,
            },
            run: None,
        });
        ledger.save(&side).unwrap()
    });
    let history = ledger.records().unwrap();
    let merged = combine(
        &history,
        parents.to_vec(),
        "main",
        "main",
        &ledger.object_store(),
        None,
    )
    .unwrap();
    assert_eq!(merged.kind, RecordKind::Merge);
    assert!(merged.needs_run);
    assert!(merged.conflicts.is_empty());
    assert_eq!(merged.adoption, AcceptedSubject::default());
    assert!(
        parents
            .iter()
            .all(|id| merged.parents.contains(id)
                && history[id].adoption.public_snapshot().is_some())
    );
}

#[test]
fn merging_two_independent_subject_producers_keeps_a_valid_conflicted_definition() {
    let store = evidence_ledger::Ledger::in_memory();
    let base = Record::new(
        "notes".into(),
        "notes.md.evid".into(),
        format!(
            "\"$schema\" = \"{}\"\nid = 'notes'\n",
            format::EVID_SCHEMA_URL
        ),
    );
    let ancestor = store.save(&base).unwrap();
    let parents = [("first", "a"), ("second", "b")].map(|(cmd, arg)| {
        let mut side = base.clone();
        side.parents = vec![ancestor];
        side.definition.push_str(&format!(
            "\n[[evidence]]\nby = {cmd:?}\n\n[commands.{cmd}]\nrun = ['echo', {arg:?}]\nstdout = true\n"
        ));
        assert!(!format::parse(&side.definition, std::path::Path::new(&side.path)).has_errors());
        store.save(&side).unwrap()
    });
    let all = store.records().unwrap();
    let merged = combine(
        &all,
        parents.to_vec(),
        "main",
        "main",
        &store.object_store(),
        None,
    )
    .unwrap();
    assert_eq!(merged.kind, RecordKind::Conflict);
    assert_eq!(merged.ancestor, Some(ancestor));
    assert_eq!(merged.conflicts, ["definition"]);
    assert!(parents.iter().all(|parent| merged.parents.contains(parent)));
    assert_eq!(
        merged.definition,
        all[parents.iter().min().unwrap()].definition
    );
    assert!(!format::parse(&merged.definition, std::path::Path::new(&merged.path)).has_errors());
    assert_eq!(
        store.record(store.save(&merged).unwrap()).unwrap(),
        Some(merged)
    );
}

#[test]
fn merges_line_insertions_and_replacements_preserving_the_original_order() {
    let base = "first\nsecond\nthird\n終";
    let inserted = "intro\nfirst\nsecond\nthird\n終".to_owned();
    let replaced = "first\nsecond\nreplaced\n終".to_owned();
    let expected = "intro\nfirst\nsecond\nreplaced\n終";
    assert_eq!(
        merge_lines(
            base,
            &[inserted.clone(), replaced.clone(), inserted.clone()]
        )
        .as_deref(),
        Some(expected)
    );
    assert_eq!(
        merge_lines(base, &[replaced, inserted]).as_deref(),
        Some(expected)
    );
    let removed = "first\nthird\n終".into();
    let replaced_same_line = "first\nchanged\nthird\n終".into();
    assert_eq!(merge_lines(base, &[removed, replaced_same_line]), None);

    let original = vec!["line\n"; 2_000];
    let changed = vec!["modified\n"; 2_000];
    assert_eq!(edits(&original, &changed), None);
}
