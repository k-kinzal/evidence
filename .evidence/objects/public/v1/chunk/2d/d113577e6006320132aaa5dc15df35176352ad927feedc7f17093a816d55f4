#![allow(clippy::unwrap_used)]

use std::fs;

use crate::objects::{Storage, TreeEntry};

use super::*;

fn listing(entries: &[(&str, ObjectId)]) -> Tree {
    Tree::new(
        entries
            .iter()
            .map(|(name, id)| TreeEntry {
                name: (*name).to_owned(),
                kind: EntryKind::File,
                id: *id,
            })
            .collect(),
    )
    .unwrap()
}

fn framed(encoded: &[u8], manifests: &[ObjectId]) -> Vec<u8> {
    let mut frame = TREE_MAGIC.to_vec();
    frame.extend_from_slice(&(encoded.len() as u64).to_be_bytes());
    frame.extend_from_slice(encoded);
    for manifest in manifests {
        frame.extend_from_slice(manifest.as_bytes());
    }
    frame
}

#[test]
fn shared_directories_restore_identical_children_and_reject_inconsistent_addresses() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("local")).scoped(Storage::Plain);
    let shared = SharedObjects::at(dir.path().join("shared"));
    let chunks = shared.chunks(Visibility::Public);
    let content = b"both directory entries have the same bytes\n";
    let blob = store.put_bytes(content).unwrap();
    let tree = listing(&[("first.txt", blob), ("second.txt", blob)]);
    assert_eq!(store.put_tree(&tree).unwrap(), tree.id());
    let root = shared
        .publish_snapshot(&store, ObjectKind::Tree, tree.id())
        .unwrap();
    let reader = chunks.open(&root).unwrap();
    let size = reader.size();
    let (exported, manifests) = read_tree(reader, size, &[]).unwrap();
    assert_eq!(exported, tree);
    assert_eq!(manifests, [chunks.put(content.as_slice()).unwrap(); 2]);
    let partial = SharedObjects::at(dir.path().join("partial"));
    assert!(
        !partial
            .copy_from([ObjectRoot::public(root, ObjectKind::Tree)], |part| {
                if part.manifest && part.id == manifests[0] {
                    Ok(None)
                } else {
                    shared.read(part)
                }
            })
            .unwrap()
    );
    assert_eq!(
        partial.files(root).unwrap(),
        BTreeMap::from([("first.txt".into(), blob), ("second.txt".into(), blob)])
    );
    assert_eq!(
        partial.resolve_file(root, "first.txt").unwrap(),
        Some(manifests[0])
    );
    assert_eq!(partial.resolve_file(root, "absent.txt").unwrap(), None);
    assert!(!partial.contains(Visibility::Public, &manifests[0]));
    assert_eq!(
        shared.snapshot_id(root, ObjectKind::Tree).unwrap(),
        tree.id()
    );
    let restored = shared
        .restore_snapshot(&store, root, ObjectKind::Tree)
        .unwrap();
    let destination = dir.path().join("restored");
    store.materialize(&restored, &destination).unwrap();
    assert_eq!(fs::read(destination.join("first.txt")).unwrap(), content);
    assert_eq!(fs::read(destination.join("second.txt")).unwrap(), content);

    let other = ObjectId::of(b"other bytes");
    for (first, second) in [(blob, other), (other, blob)] {
        let inconsistent = listing(&[("first.txt", first), ("second.txt", second)]);
        let frame = framed(&inconsistent.encode(), &manifests);
        let bad = chunks.put(frame.as_slice()).unwrap();
        assert_eq!(
            shared.snapshot_id(bad, ObjectKind::Tree).unwrap(),
            inconsistent.id()
        );
        assert!(matches!(
            shared.restore_snapshot(&store, bad, ObjectKind::Tree),
            Err(Error::Invalid(message)) if message == "invalid shared public snapshot"
        ));
        assert!(!store.contains(&inconsistent.id()));
        assert_eq!(
            shared
                .verify_snapshots([(ObjectKind::Tree, root), (ObjectKind::Tree, bad)])
                .unwrap()
                .corrupt,
            [bad]
        );
    }
}

#[test]
fn shared_tree_headers_entry_names_and_exact_lengths_are_checked() {
    let blob = ObjectId::of(b"file bytes");
    let manifest = ObjectId::of(b"manifest bytes");
    let tree = listing(&[("first", blob), ("second", blob)]);
    let encoded = tree.encode();
    let frame = framed(&encoded, &[manifest; 2]);
    let size = frame.len() as u64;
    assert_eq!(
        read_tree(frame.as_slice(), size, &[]).unwrap(),
        (tree, vec![manifest; 2])
    );

    let mut wrong_magic = frame.clone();
    wrong_magic[0] = b'X';
    let mut oversized = frame.clone();
    oversized[8..16].copy_from_slice(&(64_u64 * 1024 * 1024 + 1).to_be_bytes());
    let mut trailing = frame.clone();
    trailing.push(0);
    let noncanonical = format!(
        "cas-fs-tree 1\nfile {} second\nfile {} first\n",
        blob.to_hex(),
        blob.to_hex()
    );
    let noncanonical = framed(noncanonical.as_bytes(), &[manifest; 2]);
    let missing_manifest = framed(&encoded, &[manifest]);
    for (invalid, displayed_size) in [
        (wrong_magic.as_slice(), size),
        (oversized.as_slice(), size),
        (trailing.as_slice(), size),
        (noncanonical.as_slice(), noncanonical.len() as u64),
        (missing_manifest.as_slice(), missing_manifest.len() as u64),
    ] {
        assert!(matches!(
            read_tree(invalid, displayed_size, &[]),
            Err(Error::Invalid(message)) if message == "invalid shared public snapshot"
        ));
    }
    for names in [
        vec![".PROJECT"],
        vec!["Readme", "README"],
        vec!["with:colon"],
        vec!["with\\backslash"],
    ] {
        let entries = names
            .into_iter()
            .map(|name| (name, blob))
            .collect::<Vec<_>>();
        let invalid = listing(&entries);
        let frame = framed(&invalid.encode(), &vec![manifest; entries.len()]);
        assert!(matches!(
            read_tree(frame.as_slice(), frame.len() as u64, &[".project"]),
            Err(Error::Invalid(message)) if message == "invalid shared public snapshot"
        ));
    }
    let project_dir = listing(&[(".PROJECT", blob)]);
    let frame = framed(&project_dir.encode(), &[manifest]);
    assert_eq!(
        read_tree(frame.as_slice(), frame.len() as u64, &[])
            .unwrap()
            .0,
        project_dir
    );
}

#[test]
fn verify_roots_distinguishes_missing_from_corrupt_and_gc_removes_unreachable_parts() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("local")).scoped(Storage::Plain);
    let shared = SharedObjects::at(dir.path().join("shared"));

    let keep_blob = store.put_bytes(b"live content").unwrap();
    let drop_blob = store.put_bytes(b"dead content").unwrap();
    let keep_root = shared
        .publish_snapshot(&store, ObjectKind::Blob, keep_blob)
        .unwrap();
    let drop_root = shared
        .publish_snapshot(&store, ObjectKind::Blob, drop_blob)
        .unwrap();
    let absent_root = ObjectId::of(b"never published");

    let report = shared
        .verify_roots([
            ObjectRoot::public(keep_root, ObjectKind::Blob),
            ObjectRoot::public(absent_root, ObjectKind::Blob),
        ])
        .unwrap();
    assert!(report.checked >= 2);
    assert_eq!(report.missing, vec![absent_root]);
    assert!(report.corrupt.is_empty());

    let removed = shared
        .gc([ObjectRoot::public(keep_root, ObjectKind::Blob)])
        .unwrap();
    assert!(
        removed >= 2,
        "expected unreachable manifest + chunk removed"
    );
    assert!(shared.contains(Visibility::Public, &keep_root));
    assert!(!shared.contains(Visibility::Public, &drop_root));
}

#[test]
fn shared_snapshots_reject_escaping_and_absolute_symlinks() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("local")).scoped(Storage::Plain);
    let shared = SharedObjects::at(dir.path().join("shared")).with_reserved_names(&[".evidence"]);

    for bad_target in ["/etc/passwd", "../escape.txt", ".evidence/local/key"] {
        let link_blob = store.put_bytes(bad_target.as_bytes()).unwrap();
        let tree = Tree::new(vec![TreeEntry {
            name: "badlink".into(),
            kind: EntryKind::Symlink,
            id: link_blob,
        }])
        .unwrap();
        store.put_tree(&tree).unwrap();
        assert!(
            shared
                .publish_snapshot(&store, ObjectKind::Tree, tree.id())
                .is_err(),
            "expected symlink target `{bad_target}` to be rejected"
        );
    }
}
