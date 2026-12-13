#![cfg(test)]

use std::fs;
use std::path::Path;

use evidence_ledger::objects::{
    EntryKind, Error, ObjectId, ObjectKind, Storage, Store, Tree, TreeEntry, hash_path,
    hash_path_filtered, hash_path_ref,
};
use proptest::prelude::*;

fn write(path: &Path, bytes: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

#[test]
fn directory_snapshot_round_trips() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("src");
    write(&src.join("a.txt"), "alpha");
    write(&src.join("sub/b.txt"), "beta");
    write(&src.join("sub/deeper/c.txt"), "gamma");

    let store = Store::open(tmp.path().join("store")).unwrap();
    let id = store.put_path(&src).unwrap();
    assert_eq!(store.kind(&id), Some(ObjectKind::Tree));
    assert_eq!(
        hash_path(&src).unwrap(),
        id,
        "hash-only must match stored id"
    );

    let (kind, b) = store.resolve(&id, "sub/b.txt").unwrap();
    assert_eq!(kind, ObjectKind::Blob);
    assert_eq!(store.read_blob(&b).unwrap(), b"beta");
    assert_eq!(store.resolve(&id, "").unwrap(), (ObjectKind::Tree, id));
    for path in ["not-in-tree", "sub/b.txt/child"] {
        assert!(
            matches!(store.resolve(&id, path), Err(Error::PathNotFound(found)) if found == path),
            "{path}"
        );
    }

    let out = tmp.path().join("out");
    store.materialize(&id, &out).unwrap();
    assert_eq!(
        fs::read_to_string(out.join("sub/deeper/c.txt")).unwrap(),
        "gamma"
    );
    assert_eq!(hash_path(&out).unwrap(), id);
}

#[test]
fn failures_preserve_existing_bytes_and_prune_clears_stale_temporary_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("store");
    let store = Store::open(&root).unwrap();
    let keep = store.put_bytes(b"retained").unwrap();
    let target = dir.path().join("existing.txt");
    fs::write(&target, "local content").unwrap();
    assert!(matches!(
        store.materialize(&keep, &target),
        Err(Error::Io { path, source })
            if path == target && source.kind() == std::io::ErrorKind::AlreadyExists
    ));
    assert_eq!(fs::read(&target).unwrap(), b"local content");
    let unknown = ObjectId::of(b"absent");
    assert!(matches!(store.open_blob(&unknown), Err(Error::NotFound(id)) if id == unknown));
    assert!(matches!(
        store.scoped(Storage::Encrypted).put_bytes(b"private"),
        Err(Error::EncryptionUnavailable)
    ));
    assert_eq!(store.list(ObjectKind::Blob).unwrap(), [keep]);

    let tmp = root.join("tmp/abandoned");
    fs::write(&tmp, b"unfinished write").unwrap();
    let report = store.prune([keep]).unwrap();
    assert_eq!(report.kept, 1);
    assert_eq!(report.removed, []);
    assert!(!tmp.exists());
    assert_eq!(store.read_blob(&keep).unwrap(), b"retained");
}

#[test]
fn failed_stream_import_removes_staged_bytes_without_creating_an_object() {
    use std::io::Read as _;

    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().join("objects")).unwrap();
    let mut write_only = fs::File::create(tmp.path().join("unreadable-source")).unwrap();
    let read_error = write_only.read(&mut [0]).unwrap_err();
    let prefix = b"a partial payload";
    let writer = store.clone();
    let (done, result) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        done.send(writer.put_reader(prefix.as_slice().chain(write_only)))
            .unwrap();
    });
    let completed = result.recv_timeout(std::time::Duration::from_secs(5));
    assert!(
        completed.is_ok(),
        "a terminal read error must abort the import"
    );
    assert!(matches!(
        completed.unwrap(),
        Err(Error::Io { path, source })
            if path.parent() == Some(store.root().join("tmp").as_path())
                && source.raw_os_error() == read_error.raw_os_error()
    ));
    worker.join().unwrap();
    assert_eq!(store.list(ObjectKind::Blob).unwrap(), []);
    assert!(!store.contains(&ObjectId::of(prefix)));
    assert_eq!(fs::read_dir(store.root().join("tmp")).unwrap().count(), 0);
}

#[test]
fn invalid_storage_paths_are_reported_as_io_errors() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("objects");
    let store = Store::at(&root);
    assert_eq!(store.list(ObjectKind::Blob).unwrap(), []);
    assert!(!root.exists());

    let blobs = root.join("blob");
    write(&blobs, "a file where the object directory should be");
    assert!(matches!(
        store.list(ObjectKind::Blob),
        Err(Error::Io { path, .. }) if path == blobs
    ));
    fs::remove_file(&blobs).unwrap();
    write(&blobs.join("zz"), "unrelated metadata");
    assert_eq!(store.list(ObjectKind::Blob).unwrap(), []);

    let payload = b"a colliding object";
    let hex = ObjectId::of(payload).to_hex();
    let conflict = blobs.join(&hex[..2]).join(&hex[2..]);
    write(&conflict.join("local.txt"), "preserve this directory");
    assert!(matches!(
        store.put_bytes(payload),
        Err(Error::Io { path, .. }) if path == conflict
    ));
    assert!(matches!(
        store.prune([]),
        Err(Error::Io { path, .. }) if path == conflict
    ));
    assert_eq!(
        fs::read_to_string(conflict.join("local.txt")).unwrap(),
        "preserve this directory"
    );
    assert_eq!(fs::read_dir(root.join("tmp")).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn tree_snapshots_distinguish_executable_files_with_identical_content() {
    use std::os::unix::fs::PermissionsExt as _;

    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    let regular = source.join("data.txt");
    let script = source.join("run.sh");
    let content = "#!/bin/sh\nprintf 'hello\\n'\n";
    write(&regular, content);
    write(&script, content);
    fs::set_permissions(&regular, fs::Permissions::from_mode(0o644)).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o744)).unwrap();

    let store = Store::open(tmp.path().join("objects")).unwrap();
    let id = store.put_path(&source).unwrap();
    let tree = store.read_tree(&id).unwrap();
    assert_eq!(tree.entries().len(), 2);
    assert_eq!(tree.entries()[0].name, "data.txt");
    assert_eq!(tree.entries()[0].kind, EntryKind::File);
    assert_eq!(tree.entries()[1].name, "run.sh");
    assert_eq!(tree.entries()[1].kind, EntryKind::Executable);
    assert_eq!(tree.entries()[0].id, tree.entries()[1].id);
    let restored = tmp.path().join("restored");
    store.materialize(&id, &restored).unwrap();
    assert_eq!(hash_path(&restored).unwrap(), id);
    assert_eq!(
        fs::read_to_string(restored.join("run.sh")).unwrap(),
        content
    );
}

#[test]
fn tree_parser_distinguishes_corrupt_encodings_and_invalid_names() {
    let hash = ObjectId::of(b"contents").to_hex();
    for (encoded, message) in [
        ("wrong header\n".to_owned(), "missing tree header"),
        (
            format!("cas-fs-tree 1\nfile {hash}\n"),
            "malformed tree entry",
        ),
        (
            format!("cas-fs-tree 1\nsocket {hash} data\n"),
            "unknown tree entry kind",
        ),
        (
            "cas-fs-tree 1\nfile 1234 data\n".to_owned(),
            "invalid id in tree entry",
        ),
    ] {
        assert!(
            matches!(Tree::decode(encoded.as_bytes()), Err(Error::Corrupt(error)) if error == message),
            "{encoded:?}"
        );
    }
    assert!(matches!(
        Tree::decode(&[0xff]),
        Err(Error::Corrupt("tree is not UTF-8"))
    ));
    let invalid = format!("cas-fs-tree 1\nfile {hash} ..\n");
    assert!(
        matches!(Tree::decode(invalid.as_bytes()), Err(Error::InvalidName(name)) if name == "..")
    );
    for name in ["", ".", "..", "nested/file", "line\nbreak", "null\0byte"] {
        let tree = Tree::new(vec![TreeEntry {
            name: name.to_owned(),
            kind: EntryKind::File,
            id: ObjectId::of(b"contents"),
        }]);
        assert!(
            matches!(tree, Err(Error::InvalidName(rejected)) if rejected == name),
            "{name:?}"
        );
    }
    for (kind, encoded) in [
        (EntryKind::File, "file"),
        (EntryKind::Executable, "exec"),
        (EntryKind::Symlink, "link"),
        (EntryKind::Tree, "tree"),
    ] {
        assert_eq!(kind.to_string(), encoded);
        assert_eq!(encoded.parse::<EntryKind>(), Ok(kind));
    }
}

#[test]
fn tree_verification_requires_both_a_matching_digest_and_a_valid_encoding() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().join("objects")).unwrap();
    let malformed = "not a tree\n";
    let malformed_id = ObjectId::of(malformed.as_bytes());
    let wrong_id = ObjectId::of(b"different content");
    for (id, body) in [(malformed_id, malformed), (wrong_id, "cas-fs-tree 1\n")] {
        let hash = id.to_hex();
        write(
            &store.root().join("tree").join(&hash[..2]).join(&hash[2..]),
            body,
        );
    }
    let report = store.verify().unwrap();
    assert_eq!(report.checked, 2);
    let mut expected = [malformed_id, wrong_id];
    expected.sort_unstable();
    assert_eq!(report.corrupt, expected);
}

#[test]
fn one_change_changes_only_its_path() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("src");
    write(&src.join("x/1.txt"), "1");
    write(&src.join("y/2.txt"), "2");
    let store = Store::open(tmp.path().join("store")).unwrap();
    let before = store.put_path(&src).unwrap();
    let before_y = store.resolve(&before, "y").unwrap().1;

    write(&src.join("x/1.txt"), "changed");
    let after = store.put_path(&src).unwrap();
    assert_ne!(before, after);
    assert_eq!(store.resolve(&after, "y").unwrap().1, before_y);
}

#[test]
fn filter_skips_entries() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("src");
    write(&src.join("keep.txt"), "k");
    write(&src.join(".git/HEAD"), "ref");
    let with_git = hash_path(&src).unwrap();
    let without = hash_path_filtered(&src, &|p: &Path| !p.starts_with(".git")).unwrap();
    assert_ne!(with_git, without);

    let store = Store::open(tmp.path().join("store")).unwrap();
    let id = store
        .put_path_filtered(&src, &|p: &Path| !p.starts_with(".git"))
        .unwrap();
    assert_eq!(id, without);
    let tree = store.read_tree(&id).unwrap();
    assert_eq!(tree.entries().len(), 1);
    assert_eq!(tree.entries()[0].kind, EntryKind::File);
}

#[test]
fn verify_detects_corruption_and_prune_removes_unreachable() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().join("store")).unwrap();
    let keep = store.put_bytes(b"keep").unwrap();
    let drop = store.put_bytes(b"drop").unwrap();
    assert_eq!(store.verify().unwrap().corrupt, []);

    let hex = keep.to_hex();
    let path = store.root().join("blob").join(&hex[..2]).join(&hex[2..]);
    fs::write(&path, b"tampered").unwrap();
    assert_eq!(store.verify().unwrap().corrupt, vec![keep]);
    fs::write(&path, b"keep").unwrap();

    let report = store.prune([keep]).unwrap();
    assert_eq!(report.removed, vec![drop]);
    assert!(store.contains(&keep));
    assert!(!store.contains(&drop));
}

#[test]
fn verifies_an_incomplete_replica_without_ignoring_corruption() {
    use evidence_ledger::objects::ChunkStore;

    let tmp = tempfile::tempdir().unwrap();
    let source = ChunkStore::new(tmp.path().join("source"), tmp.path().join("tmp"));
    let replica_root = tmp.path().join("replica");
    let replica = ChunkStore::new(&replica_root, tmp.path().join("tmp"));
    let manifest = source.put(b"shared bytes".as_slice()).unwrap();
    replica
        .import_part(true, &manifest, &source.read_part(true, &manifest).unwrap())
        .unwrap();

    assert_eq!(replica.verify().unwrap().corrupt, [manifest]);
    assert_eq!(replica.verify_available().unwrap().corrupt, []);

    let chunk = source.manifest_chunks(&manifest).unwrap()[0];
    replica
        .import_part(false, &chunk, &source.read_part(false, &chunk).unwrap())
        .unwrap();
    assert_eq!(replica.verify().unwrap().corrupt, []);

    let hex = chunk.to_hex();
    fs::write(
        replica_root.join("chunk").join(&hex[..2]).join(&hex[2..]),
        b"tampered",
    )
    .unwrap();
    assert_eq!(
        replica.verify_available().unwrap().corrupt,
        [manifest, chunk]
    );
}

#[test]
fn storage_classes_verify_and_prune_identical_trees_independently() {
    use evidence_ledger::objects::EncryptionKey;
    use zeroize::Zeroizing;

    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().join("objects"))
        .unwrap()
        .with_encryption(
            EncryptionKey::new(Zeroizing::new([42; 32])),
            tmp.path().join("lookup"),
            true,
        )
        .unwrap();
    let tree = tmp.path().join("tree");
    write(&tree.join("child.txt"), "identical");
    let plain = store.scoped(Storage::Plain);
    let encrypted = store.scoped(Storage::Encrypted);
    let root = plain.put_path(&tree).unwrap();
    let child = ObjectId::of(b"identical");
    assert!(encrypted.read_blob(&child).is_err());
    assert_eq!(encrypted.put_path(&tree).unwrap(), root);
    assert_eq!(store.verify().unwrap().checked, 4);
    assert_eq!(plain.verify().unwrap().checked, 2);
    assert_eq!(encrypted.verify().unwrap().checked, 2);

    let hex = child.to_hex();
    let raw = store.root().join("blob").join(&hex[..2]).join(&hex[2..]);
    fs::write(&raw, b"tampered").unwrap();
    assert_eq!(store.verify().unwrap().corrupt, vec![child]);
    assert_eq!(encrypted.read_blob(&child).unwrap(), b"identical");
    let expected_plain_bytes = b"tampered".len() + plain.read_tree(&root).unwrap().encode().len();
    let report = store
        .prune_versions([(root, Some(Storage::Encrypted))])
        .unwrap();
    let mut removed = report.removed;
    removed.sort_unstable();
    let mut expected_removed = [child, root];
    expected_removed.sort_unstable();
    assert_eq!(removed, expected_removed);
    assert_eq!(report.bytes_freed, expected_plain_bytes as u64);
    assert_eq!(report.kept, 2);
    assert!(!plain.contains(&root));
    assert!(!plain.contains(&child));
    assert_eq!(encrypted.resolve(&root, "child.txt").unwrap().1, child);
    assert_eq!(store.verify().unwrap().checked, 2);
    let retired = b"retired encrypted bytes";
    let retired_id = encrypted.put_bytes(retired).unwrap();
    let report = encrypted.prune([root]).unwrap();
    assert_eq!(report.removed, [retired_id]);
    assert_eq!(report.kept, 2);
    assert_eq!(report.bytes_freed, 28 + retired.len() as u64 + 16);
    assert_eq!(encrypted.read_blob(&child).unwrap(), b"identical");
}

#[test]
fn damaged_encrypted_index_does_not_fall_back_to_plaintext() {
    use evidence_ledger::objects::EncryptionKey;
    use zeroize::Zeroizing;

    let tmp = tempfile::tempdir().unwrap();
    let lookup = tmp.path().join("lookup");
    let store = Store::open(tmp.path().join("objects"))
        .unwrap()
        .with_encryption(
            EncryptionKey::new(Zeroizing::new([42; 32])),
            lookup.clone(),
            true,
        )
        .unwrap();
    let plain = store.scoped(Storage::Plain);
    let payload = b"retained in both storage classes";
    let id = plain.put_bytes(payload).unwrap();
    assert_eq!(store.put_bytes(payload).unwrap(), id);
    let hex = id.to_hex();
    let index = lookup.join("blob").join(&hex[..2]).join(&hex[2..]);
    let original = fs::read(&index).unwrap();
    fs::write(&index, [0xff]).unwrap();
    assert!(matches!(
        store.read_blob(&id),
        Err(Error::Io { path, source })
            if path == index && source.kind() == std::io::ErrorKind::InvalidData
    ));

    fs::write(&index, b"not an object reference").unwrap();
    assert!(matches!(
        store.open_blob(&id),
        Err(Error::Corrupt("invalid encrypted object index"))
    ));
    assert_eq!(plain.read_blob(&id).unwrap(), payload);
    fs::remove_file(&index).unwrap();
    assert!(matches!(
        store.scoped(Storage::Encrypted).read_blob(&id),
        Err(Error::NotFound(missing)) if missing == id
    ));
    assert_eq!(store.read_blob(&id).unwrap(), payload);
    fs::write(index, original).unwrap();
    assert_eq!(store.read_blob(&id).unwrap(), payload);
    assert_eq!(store.verify().unwrap().corrupt, []);
}

#[cfg(unix)]
#[test]
fn preserves_symlinks_and_exec_bit() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("src");
    write(&src.join("run.sh"), "#!/bin/true\n");
    fs::set_permissions(src.join("run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    std::os::unix::fs::symlink("run.sh", src.join("link")).unwrap();
    let store = Store::open(tmp.path().join("store")).unwrap();
    let id = store.put_path(&src).unwrap();
    let out = tmp.path().join("out");
    store.materialize(&id, &out).unwrap();
    assert_eq!(
        fs::read_link(out.join("link")).unwrap(),
        Path::new("run.sh")
    );
    let mode = fs::metadata(out.join("run.sh"))
        .unwrap()
        .permissions()
        .mode();
    assert_ne!(mode & 0o111, 0);
    assert_eq!(hash_path(&out).unwrap(), id);
}

proptest! {
    #[test]
    fn blob_round_trip(bytes in proptest::collection::vec(any::<u8>(), 0..4096)) {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::open(tmp.path()).unwrap();
        let id = store.put_bytes(&bytes).unwrap();
        prop_assert_eq!(id, evidence_ledger::objects::ObjectId::of(&bytes));
        prop_assert_eq!(store.read_blob(&id).unwrap(), bytes);
    }

    #[test]
    fn tree_ids_are_content_defined(names in proptest::collection::btree_set("[a-z]{1,8}", 1..8)) {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a");
        let b = tmp.path().join("b");
        // Same content written in opposite orders must produce the same id.
        for n in &names { write(&a.join(n), n); }
        for n in names.iter().rev() { write(&b.join(n), n); }
        prop_assert_eq!(hash_path(&a).unwrap(), hash_path(&b).unwrap());
    }
}

#[test]
fn encrypted_stream_authenticates_the_final_chunk_and_keeps_logical_ids() {
    use evidence_ledger::objects::EncryptionKey;
    use zeroize::Zeroizing;

    let tmp = tempfile::tempdir().unwrap();
    let objects = tmp.path().join("objects");
    let lookup = tmp.path().join("lookup");
    let key = EncryptionKey::new(Zeroizing::new([42; 32]));
    let store = Store::open(&objects)
        .unwrap()
        .with_encryption(key, lookup.clone(), true)
        .unwrap();
    for len in [0, 64 * 1024 - 1, 64 * 1024, 64 * 1024 + 1] {
        let bytes = vec![100; len];
        let id = store.put_bytes(&bytes).unwrap();
        assert_eq!(id, ObjectId::of(&bytes));
        assert_eq!(store.read_blob(&id).unwrap(), bytes);
        let hex = id.to_hex();
        assert!(
            !objects
                .join("blob")
                .join(&hex[..2])
                .join(&hex[2..])
                .exists()
        );
    }

    let id = ObjectId::of(&vec![100; 64 * 1024]);
    let hex = id.to_hex();
    let index = lookup.join("blob").join(&hex[..2]).join(&hex[2..]);
    let original_id: ObjectId = fs::read_to_string(&index).unwrap().parse().unwrap();
    let original_hex = original_id.to_hex();
    let sealed = objects.join("sealed/blob");
    let original_path = sealed.join(&original_hex[..2]).join(&original_hex[2..]);
    let mut object = fs::read(original_path).unwrap();
    let wrong = ObjectId::of(b"different ciphertext identity");
    let wrong_hex = wrong.to_hex();
    let wrong_dir = sealed.join(&wrong_hex[..2]);
    fs::create_dir_all(&wrong_dir).unwrap();
    fs::write(wrong_dir.join(&wrong_hex[2..]), &object).unwrap();
    fs::write(&index, wrong.to_string()).unwrap();
    assert!(matches!(
        store.read_blob(&id),
        Err(Error::Corrupt("encrypted object digest mismatch"))
    ));

    object.truncate(object.len() - 16);
    let damage = ObjectId::of(&object);
    let damage_hex = damage.to_hex();
    let parent = sealed.join(&damage_hex[..2]);
    fs::create_dir_all(&parent).unwrap();
    fs::write(parent.join(&damage_hex[2..]), object).unwrap();
    fs::write(index, damage.to_string()).unwrap();
    assert!(store.read_blob(&id).is_err());
    assert_eq!(store.verify().unwrap().corrupt, vec![id]);
}

#[test]
fn plain_reads_and_duplicate_writes_verify_the_existing_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("objects")).unwrap();
    let bytes = b"original plaintext";
    let id = store.put_bytes(bytes).unwrap();
    let hex = id.to_hex();
    let path = store.root().join("blob").join(&hex[..2]).join(&hex[2..]);
    fs::write(&path, b"other plaintext").unwrap();

    assert!(matches!(store.read_blob(&id), Err(Error::DigestMismatch(found)) if found == id));
    assert!(matches!(store.put_bytes(bytes), Err(Error::DigestMismatch(found)) if found == id));
    assert_eq!(fs::read(&path).unwrap(), b"other plaintext");
}

#[test]
fn a_blob_with_tree_bytes_does_not_shadow_the_tree_or_its_children() {
    use evidence_ledger::objects::{ObjectRef, include_all};
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("cas")).unwrap();
    let source = dir.path().join("source");
    write(&source.join("child"), "retained");
    let root = store.capture(&source, &include_all).unwrap();
    let blob = store
        .put_bytes(&store.read_tree(&root.digest).unwrap().encode())
        .unwrap();
    assert_eq!(root.digest, blob);
    assert_eq!(hash_path_ref(&source, &include_all).unwrap(), root);
    store.prune([root.digest]).unwrap();
    let target = dir.path().join("restored");
    store.materialize_ref(root, &target).unwrap();
    assert_eq!(fs::read(target.join("child")).unwrap(), b"retained");
    let file = dir.path().join("file");
    store
        .materialize_ref(
            ObjectRef {
                kind: ObjectKind::Blob,
                digest: blob,
            },
            &file,
        )
        .unwrap();
    let file_address = hash_path_ref(&file, &include_all).unwrap();
    assert_eq!(file_address.digest, root.digest);
    assert_ne!(file_address, root);
    assert_eq!(
        fs::read(file).unwrap(),
        store.read_tree(&root.digest).unwrap().encode()
    );
    store
        .prune_roots([(root.digest, Some(ObjectKind::Tree), None)])
        .unwrap();
    assert!(!store.contains_ref(ObjectRef {
        kind: ObjectKind::Blob,
        digest: blob
    }));
    assert!(store.contains_ref(root));
    let retained = dir.path().join("retained-tree");
    store.materialize_ref(root, &retained).unwrap();
    assert_eq!(fs::read(retained.join("child")).unwrap(), b"retained");
}

#[cfg(unix)]
#[test]
fn materialize_rejects_symlinks_escaping_the_tree_root() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("cas")).unwrap();
    for bad_target in ["/etc/passwd", "../outside"] {
        let link_blob = store.put_bytes(bad_target.as_bytes()).unwrap();
        let tree = Tree::new(vec![TreeEntry {
            name: "escape".into(),
            kind: EntryKind::Symlink,
            id: link_blob,
        }])
        .unwrap();
        store.put_tree(&tree).unwrap();
        let out = dir.path().join(format!("out-{}", link_blob.to_hex()));
        assert!(
            store.materialize(&tree.id(), &out).is_err(),
            "materialize must reject `{bad_target}`"
        );
    }
}
