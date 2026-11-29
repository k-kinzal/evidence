#![allow(clippy::unwrap_used)]

use std::fs;

use cas_fs::TreeEntry;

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
    crate::Project::init(dir.path()).unwrap();
    let layout = Layout::open(dir.path()).unwrap();
    let store = layout.store().unwrap().scoped(Storage::Plain);
    let chunks = chunk_store(&layout);
    let content = b"both directory entries have the same bytes\n";
    let blob = store.put_bytes(content).unwrap();
    let tree = listing(&[("first.txt", blob), ("second.txt", blob)]);
    assert_eq!(store.put_tree(&tree).unwrap(), tree.id());
    let root = export(
        &store,
        &chunks,
        (ObjectKind::Tree, tree.id()),
        &mut HashMap::new(),
        0,
    )
    .unwrap();
    let reader = chunks.open(&root).unwrap();
    let size = reader.size();
    let (exported, manifests) = read_tree(reader, size).unwrap();
    assert_eq!(exported, tree);
    assert_eq!(manifests, [chunks.put(content.as_slice()).unwrap(); 2]);
    let public = PlainSnapshot {
        object: root,
        definition: ObjectId::of(b"published evidence definition"),
        directory: true,
    };
    assert_eq!(snapshot_id(&layout, public).unwrap(), tree.id());
    let restored = import_snapshot(&layout, public).unwrap();
    let destination = dir.path().join("restored");
    store.materialize(&restored, &destination).unwrap();
    assert_eq!(fs::read(destination.join("first.txt")).unwrap(), content);
    assert_eq!(fs::read(destination.join("second.txt")).unwrap(), content);

    let other = ObjectId::of(b"other bytes");
    for (first, second) in [(blob, other), (other, blob)] {
        let inconsistent = listing(&[("first.txt", first), ("second.txt", second)]);
        let frame = framed(&inconsistent.encode(), &manifests);
        let bad = PlainSnapshot {
            object: chunks.put(frame.as_slice()).unwrap(),
            ..public
        };
        assert_eq!(snapshot_id(&layout, bad).unwrap(), inconsistent.id());
        assert!(matches!(
            import_snapshot(&layout, bad),
            Err(Error::Invalid(message)) if message == "invalid shared plaintext snapshot"
        ));
        assert!(!store.contains(&inconsistent.id()));
        assert_eq!(
            verify(&layout, [public, bad]).unwrap().corrupt,
            [bad.object]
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
        read_tree(frame.as_slice(), size).unwrap(),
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
            read_tree(invalid, displayed_size),
            Err(Error::Invalid(message)) if message == "invalid shared plaintext snapshot"
        ));
    }
    for names in [
        vec![".git"],
        vec![".EVIDENCE"],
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
            read_tree(frame.as_slice(), frame.len() as u64),
            Err(Error::Invalid(message)) if message == "invalid shared plaintext snapshot"
        ));
    }
}
