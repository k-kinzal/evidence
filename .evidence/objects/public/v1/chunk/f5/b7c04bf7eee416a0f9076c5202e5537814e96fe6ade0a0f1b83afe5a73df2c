#![allow(clippy::unwrap_used)]

use super::*;

#[test]
fn opens_the_same_key_and_refuses_to_replace_it_after_objects_exist() {
    let meta = tempfile::tempdir().unwrap();
    let private = meta.path().join("private");
    assert!(project_key(meta.path(), false).unwrap().is_none());
    assert!(!private.exists());
    let key = project_key(meta.path(), true).unwrap().unwrap();
    assert_eq!(fs::read(private.join(".gitignore")).unwrap(), b"*\n");
    assert_eq!(fs::metadata(private.join("key")).unwrap().len(), 32);
    let reopened = project_key(meta.path(), false).unwrap().unwrap();
    assert_eq!(key.id(), reopened.id());
    let sealed = key.seal(b"version", b"notes were accepted").unwrap();
    assert_eq!(
        &*reopened.open(b"version", &sealed).unwrap(),
        b"notes were accepted"
    );

    fs::create_dir(private.join("lookup")).unwrap();
    fs::remove_file(private.join("key")).unwrap();
    for create in [false, true] {
        let err = project_key(meta.path(), create).unwrap_err();
        assert!(
            err.to_string().contains("encrypted snapshots exist"),
            "{err}"
        );
        assert!(!private.join("key").exists());
    }
}

#[test]
fn concurrent_initialization_uses_one_persisted_project_key() {
    let meta = tempfile::tempdir().unwrap();
    let root = meta.path();
    let ready = std::sync::Barrier::new(8);
    let keys = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..8)
            .map(|_| {
                scope.spawn(|| {
                    ready.wait();
                    project_key(root, true).unwrap().unwrap()
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .collect::<Vec<_>>()
    });

    let saved = project_key(root, false).unwrap().unwrap();
    let context = b"evidence-state";
    for key in keys {
        assert_eq!(key.id(), saved.id());
        let report = key.seal(context, b"adopted version").unwrap();
        assert_eq!(&*saved.open(context, &report).unwrap(), b"adopted version");
    }
    assert_eq!(fs::read(root.join("private/.gitignore")).unwrap(), b"*\n");
}

#[test]
fn invalid_key_and_ignore_paths_are_left_intact() {
    let meta = tempfile::tempdir().unwrap();
    let private = meta.path().join("private");
    fs::write(&private, b"a file").unwrap();
    let err = project_key(meta.path(), true).unwrap_err();
    assert!(err.to_string().contains("not a real directory"), "{err}");
    assert_eq!(fs::read(&private).unwrap(), b"a file");
    fs::remove_file(&private).unwrap();
    fs::create_dir(&private).unwrap();
    fs::write(private.join("key"), b"short").unwrap();
    let err = project_key(meta.path(), false).unwrap_err();
    assert!(err.to_string().contains("invalid key at"), "{err}");
    assert_eq!(fs::read(private.join("key")).unwrap(), b"short");

    let ignore = private.join(".gitignore");
    fs::create_dir(&ignore).unwrap();
    assert!(
        ignore_local(&private, b"*\n")
            .unwrap_err()
            .to_string()
            .contains("must be a regular file")
    );
    assert!(ignore.is_dir());
}

#[cfg(unix)]
#[test]
fn rejects_a_key_with_group_or_other_permissions() {
    use std::os::unix::fs::PermissionsExt as _;

    let meta = tempfile::tempdir().unwrap();
    let key = project_key(meta.path(), true).unwrap().unwrap();
    let path = meta.path().join("private/key");
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    let err = project_key(meta.path(), false).unwrap_err();
    assert!(
        err.to_string().contains("readable only by its owner"),
        "{err}"
    );
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(
        project_key(meta.path(), false).unwrap().unwrap().id(),
        key.id()
    );
}

#[test]
fn adds_git_rules_without_duplicating_existing_crlf_rules() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".gitignore");
    let rules = b"private/\nlocal/\n";
    fs::write(&path, b"notes.tmp").unwrap();
    ensure_rules(&path, rules).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"notes.tmp\nprivate/\nlocal/\n");
    ensure_rules(&path, rules).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"notes.tmp\nprivate/\nlocal/\n");
    let crlf = b"notes.tmp\r\nprivate/\r\nlocal/\r\n";
    fs::write(&path, crlf).unwrap();
    ensure_rules(&path, rules).unwrap();
    assert_eq!(fs::read(&path).unwrap(), crlf);
}
