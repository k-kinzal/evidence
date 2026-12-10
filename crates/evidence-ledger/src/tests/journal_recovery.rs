#![allow(clippy::unwrap_used)]

use super::*;

#[test]
fn replayed_deletions_tolerate_a_target_that_is_already_absent() {
    let dir = tempfile::tempdir().unwrap();
    let journal = Journal::at(dir.path());
    let removed = dir.path().join("remove.txt");
    let absent = dir.path().join("already-absent.txt");
    std::fs::write(&removed, b"retired").unwrap();
    let mut transaction = journal.begin("test").unwrap();
    transaction.stage_delete(&removed);
    transaction.stage_delete(&absent);
    let journal_note = dir.path().join("journal/README.txt");
    std::fs::write(&journal_note, b"operator note").unwrap();
    let manifest = Manifest {
        original_names: BTreeMap::new(),
        indexes: BTreeMap::new(),
        entries: transaction.entries.clone(),
        deletions: transaction.deletions.clone(),
        final_entries: transaction.final_entries.clone(),
    };
    std::fs::write(
        transaction.dir.join(MANIFEST),
        serde_json::to_vec(&manifest).unwrap(),
    )
    .unwrap();
    std::fs::write(transaction.dir.join(COMMITTED), b"").unwrap();
    assert_eq!(journal.pending(), 1);
    assert_eq!(journal.recover().unwrap(), 1);
    assert!(!removed.exists() && !absent.exists());
    assert_eq!(std::fs::read(&journal_note).unwrap(), b"operator note");
    assert_eq!(journal.pending(), 0);
}

#[test]
fn a_blocked_destination_leaves_all_targets_and_the_journal_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let journal = Journal::at(dir.path());
    let original = dir.path().join("original");
    let blocker = dir.path().join("blocker");
    std::fs::write(&original, b"before").unwrap();
    std::fs::write(&blocker, b"file").unwrap();
    let mut tx = journal.begin("publish").unwrap();
    tx.stage_bytes(&original, b"after").unwrap();
    tx.stage_bytes(&blocker.join("child"), b"other").unwrap();
    assert!(tx.commit().is_err());
    assert_eq!(journal.pending(), 0);
    assert_eq!(std::fs::read(original).unwrap(), b"before");
}

#[test]
fn restores_the_previous_directory_if_the_staged_replacement_cannot_move() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("subject");
    let backup = dir.path().join("previous");
    let staged = dir.path().join("staged");
    std::fs::create_dir_all(target.join("nested")).unwrap();
    std::fs::write(target.join("nested/accepted.txt"), b"previous contents").unwrap();
    std::fs::create_dir(&backup).unwrap();
    std::fs::write(backup.join("stale.txt"), b"stale backup").unwrap();

    assert!(matches!(
        place(&staged, &target, &backup),
        Err(Error::Io { path, source })
            if path == target && source.kind() == std::io::ErrorKind::NotFound
    ));
    assert_eq!(
        std::fs::read(target.join("nested/accepted.txt")).unwrap(),
        b"previous contents"
    );
    assert!(!backup.exists());

    std::fs::create_dir(&staged).unwrap();
    std::fs::write(staged.join("accepted.txt"), b"replacement contents").unwrap();
    place(&staged, &target, &backup).unwrap();
    assert_eq!(
        std::fs::read(target.join("accepted.txt")).unwrap(),
        b"replacement contents"
    );
    assert!(!target.join("nested").exists());
    assert!(!staged.exists() && !backup.exists());
}

#[cfg(unix)]
#[test]
fn dropping_the_writer_lock_releases_it_even_with_a_duplicated_descriptor() {
    let dir = tempfile::tempdir().unwrap();
    let journal = Journal::at(dir.path());
    let guard = journal.lock().unwrap();
    let duplicate = guard.file.try_clone().unwrap();
    assert!(matches!(journal.lock(), Err(Error::Locked(_))));
    drop(guard);
    let next = journal.lock().unwrap();
    drop(duplicate);
    drop(next);
}

#[test]
fn an_unavailable_replacement_preserves_the_already_staged_value() {
    let dir = tempfile::tempdir().unwrap();
    let journal = Journal::at(dir.path());
    let target = dir.path().join("result");
    let mut tx = journal.begin("publish").unwrap();
    tx.stage_bytes(&target, b"original staged value").unwrap();
    assert!(tx.stage_path(&target, &dir.path().join("absent")).is_err());
    tx.commit().unwrap();
    assert_eq!(std::fs::read(target).unwrap(), b"original staged value");
}

#[test]
fn dependent_adoptions_rollback_together_and_preserve_database_rows() {
    let dir = tempfile::tempdir().unwrap();
    let journal = crate::journal::Journal::at(dir.path());
    let index = crate::index::Index::at(dir.path().join("local.sqlite"));
    let subject = dir.path().join("subject");
    let extra = dir.path().join("extra");
    std::fs::write(&subject, b"old").unwrap();
    let lock = journal.lock().unwrap();
    let mut initial = journal.begin("initial").unwrap();
    initial
        .stage_index(&index, "test", "head", Some(b"old"))
        .unwrap();
    initial.commit().unwrap();

    let outcome: crate::Result<()> = journal.operation(|| {
        let mut first = journal.begin("first")?;
        first.stage_bytes(&subject, b"one")?;
        first.stage_index(&index, "test", "head", Some(b"one"))?;
        first.commit()?;
        assert!(journal.read_lock().is_err());
        assert_eq!(std::fs::read(&subject).unwrap(), b"one");
        let mut second = journal.begin("second")?;
        second.stage_bytes(&subject, b"two")?;
        second.stage_bytes(&extra, b"two")?;
        second.stage_index(&index, "test", "head", Some(b"two"))?;
        second.commit()?;
        Err(crate::Error::Invalid("stop the operation".into()))
    });
    assert!(outcome.is_err());
    assert_eq!(std::fs::read(subject).unwrap(), b"old");
    assert!(!extra.exists());
    assert_eq!(index.get("test", "head").unwrap().unwrap(), b"old");
    drop(lock);
    assert_eq!(journal.read_lock().unwrap().pending(), 0);
}

#[test]
fn failed_rollback_marker_blocks_recovery_instead_of_silently_discarding_damage() {
    let dir = tempfile::tempdir().unwrap();
    let journal = crate::journal::Journal::at(dir.path());
    let op_dir = dir.path().join("journal/operation");
    std::fs::create_dir_all(&op_dir).unwrap();
    std::fs::write(op_dir.join("FAILED"), b"rollback failed").unwrap();

    let err = journal.recover().unwrap_err();
    assert!(err.to_string().contains("rollback failed"), "{err}");
    assert!(op_dir.join("FAILED").is_file());
}
