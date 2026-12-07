#![allow(clippy::unwrap_used)]

use super::*;

fn definition(title: &str) -> Record {
    Record::new(
        "notes".into(),
        "notes.md.evid".into(),
        format!(
            "\"$schema\" = \"{}\"\nid = 'notes'\n[meta]\ntitle = {title:?}\n",
            format::EVID_SCHEMA_URL
        ),
    )
}

fn conflict(worktree: &mut Worktree<'_>, parents: Vec<ObjectId>) -> ObjectId {
    let record = merge::combine(
        &worktree.records,
        parents,
        MAIN,
        MAIN,
        &worktree.store.object_store(),
        None,
    )
    .unwrap();
    assert_eq!(record.kind, RecordKind::Conflict);
    assert_eq!(record.conflicts, ["meta.title"]);
    worktree.author(record).unwrap()
}

#[test]
fn a_conflict_covering_more_concurrent_edits_supersedes_an_earlier_conflict() {
    let dir = tempfile::tempdir().unwrap();
    crate::Project::init(dir.path()).unwrap();
    let layout = Layout::open(dir.path()).unwrap();
    let mut worktree = Worktree::open(&layout).unwrap();
    let ancestor = worktree.author(definition("Original")).unwrap();
    let mut edit = |title| {
        let mut record = definition(title);
        record.parents.push(ancestor);
        worktree.author(record).unwrap()
    };
    let left = edit("Left edit");
    let right = edit("Right edit");
    let first = conflict(&mut worktree, vec![left, right]);
    assert_eq!(worktree.current_heads()["notes"], [first]);

    let mut later = definition("Third edit");
    later.parents.push(ancestor);
    let third = worktree.author(later).unwrap();
    let expanded = conflict(&mut worktree, vec![left, right, third]);
    let reloaded = Worktree::open(&layout).unwrap();
    assert_eq!(reloaded.current_heads()["notes"], [expanded]);
    assert_eq!(reloaded.records[&expanded].ancestor, Some(ancestor));
    assert!(reloaded.records.contains_key(&first));

    let mut resolution = definition("Reconciled title");
    resolution.kind = RecordKind::Resolve;
    resolution.parents = vec![expanded];
    let accepted = worktree.author(resolution).unwrap();
    let reloaded = Worktree::open(&layout).unwrap();
    assert_eq!(reloaded.current_heads()["notes"], [accepted]);
    let history = reloaded.log("notes", None, false).unwrap();
    for version in [ancestor, left, right, third, expanded, accepted] {
        assert!(history.contains(&version), "missing {version}");
    }
    assert!(!history.contains(&first));
    assert!(reloaded.log("notes", None, true).unwrap().contains(&first));
}

#[cfg(unix)]
#[test]
fn a_replay_ancestor_unlocks_by_project_key_and_by_exact_inputs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    crate::Project::init(root).unwrap();
    fs::write(
        root.join("raw.txt.evid"),
        format!(
            "\"$schema\" = \"{}\"\nid = 'raw'\n",
            format::EVID_SCHEMA_URL
        ),
    )
    .unwrap();
    let input = root.join("raw.txt");
    let original = b"private source material\n";
    fs::write(&input, original).unwrap();
    fs::write(
        root.join("report.txt.evid"),
        format!(
            "\"$schema\" = \"{}\"\nid = 'report'\n[evidence]\nfrom = ['raw']\nby = 'copy'\n[commands.copy]\nrun = ['cp', '{{input.raw}}', '{{output}}']\n",
            format::EVID_SCHEMA_URL
        ),
    )
    .unwrap();
    let mut project = crate::Project::open(root).unwrap();
    let update = project.update(&crate::UpdateOptions::default()).unwrap();
    assert!(!update.has_failures(), "{update:?}");
    let expected = ObjectId::of(original);
    assert_eq!(fs::read(root.join("report.txt")).unwrap(), original);
    let layout = Layout::open(root).unwrap();
    let mut worktree = Worktree::open(&layout).unwrap();
    let ancestor = worktree.default_version("report").unwrap();
    let replay = worktree.records[&ancestor]
        .adoption
        .replay
        .as_ref()
        .unwrap()
        .clone();
    assert_eq!(replay.inputs, ["raw"]);
    assert!(replay.project_key_wrap.is_some());
    assert!(replay.inputs_wrap.is_some());

    // Without the project key wrap, exact dependency possession still restores the snapshot.
    let mut inputs_only = replay.clone();
    inputs_only.project_key_wrap = None;
    let ws = Workspace::load(&layout).unwrap();
    assert_eq!(
        crate::replay::open_snapshot(&layout, &ws, "report", &inputs_only).unwrap(),
        Some(expected)
    );

    // Changing the input breaks inputs-only recovery, while the project key still opens it.
    fs::write(&input, b"different local bytes\n").unwrap();
    assert!(
        crate::replay::open_snapshot(&layout, &ws, "report", &inputs_only)
            .unwrap()
            .is_none()
    );
    worktree.view.applied.remove("report").unwrap();
    fs::remove_file(root.join("report.txt")).unwrap();
    assert_eq!(
        worktree
            .read_version(ancestor)
            .unwrap()
            .map(|version| (version.snapshot, version.storage)),
        Some((
            ObjectRef {
                digest: expected,
                kind: ObjectKind::Blob
            },
            format::SnapshotStorage::Encrypted
        ))
    );
}

#[test]
fn version_prefixes_are_scoped_to_evidence_and_must_be_unambiguous() {
    let dir = tempfile::tempdir().unwrap();
    crate::Project::init(dir.path()).unwrap();
    let layout = Layout::open(dir.path()).unwrap();
    let mut worktree = Worktree::open(&layout).unwrap();
    let mut prefixes = BTreeMap::new();
    let mut ambiguous = None;
    for revision in 0..17 {
        let hash = worktree
            .author(definition(&format!("Revision {revision}")))
            .unwrap();
        let hex = hash.to_hex();
        let prefix = &hex[..1];
        if let Some(previous) = prefixes.insert(prefix.to_owned(), hash) {
            assert_ne!(previous, hash);
            ambiguous = Some((prefix.to_owned(), hash));
            break;
        }
    }
    let (prefix, hash) = ambiguous.unwrap();
    let reloaded = Worktree::open(&layout).unwrap();
    assert!(matches!(
        reloaded.version("notes", &prefix),
        Err(Error::Usage(message)) if message == format!("ambiguous version `{prefix}` for notes")
    ));
    assert_eq!(
        reloaded
            .version("notes", &format!("sha256:{}", hash.to_hex().to_uppercase()))
            .unwrap(),
        hash
    );
    assert!(matches!(
        reloaded.version("other", &hash.to_hex()),
        Err(Error::NotFound(key)) if key == format!("other@{}", hash.to_hex())
    ));
    for invalid in ["", "not-hex"] {
        assert!(matches!(
            reloaded.version("notes", invalid),
            Err(Error::Usage(message)) if message == format!("invalid version `{invalid}`")
        ));
    }
    assert!(matches!(
        reloaded.default_version("notes"),
        Err(Error::Conflict(message)) if message == "notes has concurrent versions"
    ));
    assert!(matches!(
        reloaded.default_version("other"),
        Err(Error::NotFound(id)) if id == "other"
    ));
}

#[test]
fn pushing_to_the_same_store_preserves_records_and_local_view() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    crate::Project::init(root).unwrap();
    let mut project = crate::Project::open(root).unwrap();
    fs::write(
        root.join("notes.md.evid"),
        definition("Current notes").definition,
    )
    .unwrap();
    fs::write(root.join("notes.md"), "local notes\n").unwrap();
    assert!(
        !project
            .update(&crate::UpdateOptions::default())
            .unwrap()
            .has_failures()
    );
    fs::write(
        root.join(".evidence/config.local.toml"),
        "[remote.same]\nurl = './'\n",
    )
    .unwrap();
    let project = crate::Project::open(root).unwrap();
    let layout = Layout::open(root).unwrap();
    let worktree = Worktree::open(&layout).unwrap();
    let before = worktree.default_version("notes").unwrap();
    let workspace = Workspace::load(&layout).unwrap();
    assert!(worktree.issues(&workspace).iter().any(|issue| {
        issue.id == "notes"
            && issue.code == "local-only"
            && issue.message == "the private editable subject has no replay inputs"
    }));
    let view = || serde_json::to_vec(&load_view(&layout).unwrap()).unwrap();
    let view_bytes = view();

    let report = project.push(None).unwrap();
    assert_eq!((report.records, report.objects), (0, 0));
    assert!(report.unshared.is_empty());
    assert_eq!(view(), view_bytes);
    assert_eq!(fs::read(root.join("notes.md")).unwrap(), b"local notes\n");
    let final_worktree = Worktree::open(&layout).unwrap();
    assert_eq!(final_worktree.default_version("notes").unwrap(), before);
    assert_eq!(final_worktree.records.len(), worktree.records.len());
}

#[test]
fn garbage_collection_preserves_private_versions_that_can_still_be_restored() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut project = crate::Project::init(root).unwrap();
    fs::write(
        root.join("notes.md.evid"),
        format!(
            "\"$schema\" = \"{}\"\nid = 'notes'\nvisibility = 'local'\n[meta]\ntitle = \"Private notes\"\n",
            format::EVID_SCHEMA_URL
        ),
    )
    .unwrap();
    let earlier = b"first private observation\n";
    let latest = b"revised private observation\n";
    let mut versions = Vec::new();
    for body in [earlier.as_slice(), latest.as_slice()] {
        fs::write(root.join("notes.md"), body).unwrap();
        let report = project
            .pin(&crate::PinOptions {
                targets: vec!["notes".into()],
                ..crate::PinOptions::default()
            })
            .unwrap();
        assert!(report.recorded && !report.has_failures(), "{report:?}");
        let history = project.version_log("notes", None, false).unwrap();
        assert!(history[0].record.local_only.is_some());
        versions.push(history[0].version);
    }
    assert_ne!(versions[0], versions[1]);

    let layout = Layout::open(root).unwrap();
    let worktree = Worktree::open(&layout).unwrap();
    let snapshots = [ObjectId::of(earlier), ObjectId::of(latest)];
    assert_eq!(
        worktree
            .local_snapshots(false)
            .unwrap()
            .into_iter()
            .map(|(id, _)| id)
            .collect::<BTreeSet<_>>(),
        BTreeSet::from(snapshots)
    );
    let store = layout
        .store()
        .unwrap()
        .scoped(evidence_ledger::objects::Storage::Encrypted);
    let unreferenced = store.put_bytes(b"an object with no reference").unwrap();
    assert!(store.contains(&unreferenced));

    let report = project.gc().unwrap();
    assert!(report.corrupt.is_empty(), "{report:?}");
    assert!(report.removed >= 1, "{report:?}");
    assert!(!store.contains(&unreferenced));
    assert!(snapshots.iter().all(|snapshot| store.contains(snapshot)));

    let restored = project
        .revert_version("notes", Some(&versions[0].to_string()))
        .unwrap();
    assert_eq!(fs::read(root.join("notes.md")).unwrap(), earlier);
    let history = project.version_log("notes", None, false).unwrap();
    assert_eq!(history[0].version, restored);
    assert_eq!(history[0].record.kind, RecordKind::Revert);
    assert_eq!(history[0].record.parents, [versions[1]]);
}

#[test]
fn automatic_gc_collects_orphans_at_the_record_threshold_and_after_a_day() {
    use std::time::{Duration, SystemTime};

    const TEST_THRESHOLD: usize = 8;
    assert_eq!(crate::distributed::inspect::AUTO_GC_RECORD_THRESHOLD, 1024);

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    crate::Project::init(root).unwrap();
    fs::write(
        root.join(".evidence/config.local.toml"),
        "[store]\nencryption = false\n",
    )
    .unwrap();
    let layout = Layout::open(root).unwrap();
    let mut worktree = Worktree::open(&layout).unwrap();
    for revision in 0..(TEST_THRESHOLD - 1) {
        worktree
            .author(definition(&format!("Observation {revision}")))
            .unwrap();
    }
    assert_eq!(worktree.records.len(), TEST_THRESHOLD - 1);
    let store = layout
        .store()
        .unwrap()
        .scoped(evidence_ledger::objects::Storage::Plain);
    let first = store.put_bytes(b"orphan before the threshold").unwrap();
    let last = layout.gc_report_path();
    let collect = || {
        crate::distributed::inspect::auto_gc_with_threshold(
            &layout,
            None,
            i64::try_from(TEST_THRESHOLD).unwrap(),
        )
        .unwrap();
    };
    collect();
    assert!(store.contains(&first));
    assert!(!last.exists());

    worktree
        .author(definition(&format!("Observation {}", TEST_THRESHOLD - 1)))
        .unwrap();
    assert_eq!(worktree.records.len(), TEST_THRESHOLD);
    collect();
    assert!(!store.contains(&first));
    assert_eq!(fs::read(&last).unwrap(), b"[]");

    let second = store
        .put_bytes(b"orphan since the last collection")
        .unwrap();
    collect();
    assert!(store.contains(&second));
    let old = SystemTime::now() - Duration::from_secs(2 * 86_400);
    fs::File::open(&last)
        .unwrap()
        .set_times(fs::FileTimes::new().set_modified(old))
        .unwrap();
    collect();
    assert!(!store.contains(&second));
    assert!(fs::metadata(&last).unwrap().modified().unwrap() > old);
}

#[test]
fn worktree_reads_a_two_mebibyte_branch_index_entry() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut project = crate::Project::init(root).unwrap();
    fs::write(root.join("notes.txt"), "the branch starts here\n").unwrap();
    fs::write(
        root.join("notes.txt.evid"),
        format!(
            "\"$schema\" = \"{}\"\nid = 'notes'\nvisibility = 'public'\n",
            format::EVID_SCHEMA_URL
        ),
    )
    .unwrap();
    project
        .pin(&crate::PinOptions {
            targets: vec!["notes".into()],
            ..crate::PinOptions::default()
        })
        .unwrap();
    project.change_branch("proposal", false).unwrap();
    project.switch_branch("proposal").unwrap();

    let index = evidence_ledger::index::Index::at(root.join(".evidence/private/worktree.sqlite"));
    let journal = evidence_ledger::journal::Journal::at(root.join(".evidence"));
    let mut bytes = index.get("worktree", "branch").unwrap().unwrap();
    bytes.resize(2 * 1024 * 1024, b' ');
    let mut tx = journal.begin("large-view").unwrap();
    tx.stage_index(&index, "worktree", "branch", Some(&bytes))
        .unwrap();
    tx.commit().unwrap();

    let (current, names) = crate::Project::open(root).unwrap().branches().unwrap();
    assert_eq!(current, "proposal");
    assert_eq!(
        names,
        std::collections::BTreeSet::from(["main".to_owned(), "proposal".to_owned()])
    );
}

#[test]
fn capture_keeps_the_accepted_subject_until_a_pin_and_records_deletion_once() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut project = crate::Project::init(root).unwrap();
    fs::write(
        root.join(".evidence/config.local.toml"),
        "[user]\nname = 'Record author'\n",
    )
    .unwrap();
    project.reload().unwrap();
    let definition_path = root.join("notes.md.evid");
    let subject_path = root.join("notes.md");
    let original = b"original accepted subject\n";
    let changed = b"locally modified subject\n";
    fs::write(&definition_path, definition("First title").definition).unwrap();
    fs::write(&subject_path, original).unwrap();
    let options = crate::PinOptions {
        targets: vec!["notes".into()],
        ..crate::PinOptions::default()
    };
    let first_pin = project.pin(&options).unwrap();
    assert!(
        first_pin.recorded && !first_pin.has_failures(),
        "{first_pin:?}"
    );
    let layout = Layout::open(root).unwrap();
    let mut worktree = Worktree::open(&layout).unwrap();
    let original_record = worktree.view.applied["notes"].record;
    assert_eq!(
        worktree.view.applied["notes"].disk,
        Some(ObjectId::of(original))
    );

    let revised = definition("Revised title").definition;
    fs::write(&definition_path, &revised).unwrap();
    fs::write(&subject_path, changed).unwrap();
    let empty = BTreeSet::new();
    let skipped = BTreeSet::from(["notes".to_owned()]);
    let at = Timestamp::now();
    worktree.discover_edits(at, &skipped).unwrap();
    assert_eq!(worktree.view.applied["notes"].record, original_record);

    worktree.discover_edits(at, &empty).unwrap();
    let defined = worktree.view.applied["notes"].record;
    let record = &worktree.records[&defined];
    assert_eq!(record.kind, RecordKind::Define);
    assert_eq!(record.parents, [original_record]);
    assert_eq!(record.definition, revised);
    assert_eq!(record.author.as_deref(), Some("Record author"));
    assert_eq!(record.at, Some(at));
    assert_eq!(
        worktree.view.applied["notes"].disk,
        Some(ObjectId::of(original))
    );
    assert_eq!(fs::read(&subject_path).unwrap(), changed);

    let second_pin = project.pin(&options).unwrap();
    assert!(
        second_pin.recorded && !second_pin.has_failures(),
        "{second_pin:?}"
    );
    let mut worktree = Worktree::open(&layout).unwrap();
    let pinned = worktree.view.applied["notes"].record;
    assert_eq!(worktree.records[&pinned].kind, RecordKind::Pin);
    assert_eq!(worktree.records[&pinned].parents, [defined]);
    assert_eq!(
        worktree.view.applied["notes"].disk,
        Some(ObjectId::of(changed))
    );

    fs::remove_file(&definition_path).unwrap();
    worktree.discover_edits(at, &skipped).unwrap();
    assert_eq!(worktree.view.applied["notes"].record, pinned);
    worktree.discover_edits(at, &empty).unwrap();
    let mut reopened = Worktree::open(&layout).unwrap();
    let deleted = reopened.view.applied["notes"].record;
    let tombstone = &reopened.records[&deleted];
    assert!(tombstone.deleted);
    assert_eq!(tombstone.parents, [pinned]);
    assert_eq!(tombstone.kind, RecordKind::Define);
    assert_eq!(tombstone.adoption, AcceptedSubject::default());
    assert_eq!(tombstone.author.as_deref(), Some("Record author"));
    assert_eq!(tombstone.at, Some(at));
    assert!(reopened.view.applied["notes"].disk.is_none());
    assert_eq!(fs::read(&subject_path).unwrap(), changed);
    let record_count = reopened.records.len();
    reopened.discover_edits(at, &empty).unwrap();
    assert_eq!(reopened.view.applied["notes"].record, deleted);
    assert_eq!(reopened.records.len(), record_count);
}

#[test]
fn an_invalid_remote_name_stops_update_before_adopting_any_version() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    crate::Project::init(root).unwrap();
    let definition = definition("Current notes").definition;
    fs::write(root.join("notes.md.evid"), &definition).unwrap();
    fs::write(root.join("notes.md"), "local notes\n").unwrap();
    let mut project = crate::Project::open(root).unwrap();
    assert!(
        !project
            .update(&crate::UpdateOptions::default())
            .unwrap()
            .has_failures()
    );
    let before = project.version_log("notes", None, false).unwrap()[0].version;
    let config = root.join(".evidence/config.local.toml");
    fs::write(&config, "[remote.\"bad peer\"]\nurl = './'\n").unwrap();
    project.reload().unwrap();
    assert!(matches!(
        project.update(&crate::UpdateOptions::default()),
        Err(Error::Config(message)) if message == "invalid remote name `bad peer`"
    ));
    assert_eq!(
        project.version_log("notes", None, false).unwrap()[0].version,
        before
    );
    assert_eq!(
        fs::read_to_string(root.join("notes.md.evid")).unwrap(),
        definition
    );
    assert_eq!(fs::read(root.join("notes.md")).unwrap(), b"local notes\n");
    fs::write(config, "[remote.local]\nurl = './'\n").unwrap();
    project.reload().unwrap();
    assert!(
        !project
            .update(&crate::UpdateOptions::default())
            .unwrap()
            .has_failures()
    );
    assert_eq!(
        project.version_log("notes", None, false).unwrap()[0].version,
        before
    );
}

#[test]
fn an_ambiguous_or_unresolved_branch_preserves_the_current_worktree() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    crate::Project::init(root).unwrap();
    let mut project = crate::Project::open(root).unwrap();
    let original = definition("Current notes").definition;
    fs::write(root.join("notes.md.evid"), &original).unwrap();
    fs::write(root.join("notes.md"), "local notes\n").unwrap();
    assert!(
        !project
            .update(&crate::UpdateOptions::default())
            .unwrap()
            .has_failures()
    );

    let layout = Layout::open(root).unwrap();
    let mut worktree = Worktree::open(&layout).unwrap();
    let before = worktree.default_version("notes").unwrap();
    let view = || serde_json::to_vec(&load_view(&layout).unwrap()).unwrap();
    let view_bytes = view();
    let first_line = ObjectId::of(b"first branch line").to_string();
    let second_line = ObjectId::of(b"second branch line").to_string();
    let draft_line = ObjectId::of(b"draft branch line").to_string();
    for (name, line, title) in [
        ("review", &first_line, "First branch"),
        ("review", &second_line, "Other branch with the same name"),
        ("draft", &draft_line, "Concurrent edit one"),
        ("draft", &draft_line, "Concurrent edit two"),
    ] {
        let mut record = definition(title);
        record.branch = name.into();
        record.line.clone_from(line);
        record.parents.push(before);
        worktree.author(record).unwrap();
    }
    assert!(matches!(
        project.switch_branch("missing"),
        Err(Error::NotFound(branch)) if branch == "missing"
    ));
    assert!(matches!(
        project.switch_branch("review"),
        Err(Error::Conflict(message)) if message == "multiple branches are named `review`"
    ));
    assert!(matches!(
        project.switch_branch("draft"),
        Err(Error::Conflict(message)) if message == "branch `draft` has unresolved concurrent versions"
    ));
    assert_eq!(project.branches().unwrap().0, MAIN);
    assert_eq!(view(), view_bytes);
    assert_eq!(
        fs::read_to_string(root.join("notes.md.evid")).unwrap(),
        original
    );
    assert_eq!(fs::read(root.join("notes.md")).unwrap(), b"local notes\n");
    assert_eq!(
        Worktree::open(&layout)
            .unwrap()
            .default_version("notes")
            .unwrap(),
        before
    );
}
