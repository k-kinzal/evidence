#![allow(clippy::unwrap_used)]

use std::fs;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};

use evidence_ledger::objects::{CHUNK_SIZE, ChunkStore, Error, ObjectId};

fn part_path(root: &Path, kind: &str, id: ObjectId) -> PathBuf {
    let hex = id.to_hex();
    root.join(kind).join(&hex[..2]).join(&hex[2..])
}

#[test]
fn writes_a_full_chunk_and_preserves_the_terminal_bytes() {
    assert_eq!(CHUNK_SIZE, 4_194_304);
    let dir = tempfile::tempdir().unwrap();
    let store = ChunkStore::new(dir.path().join("objects"), dir.path().join("tmp"));
    let prefix = vec![b'a'; CHUNK_SIZE];
    let suffix = b"end";
    let mut writer = store.writer();
    writer.write_all(&prefix[..CHUNK_SIZE - 1]).unwrap();
    writer.flush().unwrap();
    writer.write_all(b"aend").unwrap();
    let id = writer.finish().unwrap();
    let prefix_id = ObjectId::of(&prefix);
    let suffix_id = ObjectId::of(suffix);
    let bytes = [prefix.as_slice(), suffix].concat();
    let digest = ObjectId::of(&bytes);
    assert!(store.contains(&id));
    assert!(!store.contains(&suffix_id));
    assert_eq!(store.manifest_chunks(&id).unwrap(), [prefix_id, suffix_id]);
    let replica = ChunkStore::new(dir.path().join("replica"), dir.path().join("replica-tmp"));
    replica.import_part(false, &prefix_id, &prefix).unwrap();
    assert_eq!(replica.read_part(false, &prefix_id).unwrap(), prefix);
    assert_eq!(store.read_part(false, &suffix_id).unwrap(), suffix);
    let manifest = store.read_part(true, &id).unwrap();
    assert_eq!(&manifest[..8], b"EVCHNK01");
    assert_eq!(&manifest[8..16], &(bytes.len() as u64).to_be_bytes());
    assert_eq!(&manifest[16..48], digest.as_bytes());
    assert_eq!(ObjectId::of(&manifest), id);
    let mut reader = store.open(&id).unwrap();
    assert_eq!(reader.size(), bytes.len() as u64);
    assert_eq!(reader.digest(), digest);
    assert_eq!(reader.read(&mut []).unwrap(), 0);
    let mut restored = Vec::new();
    assert_eq!(reader.read_to_end(&mut restored).unwrap(), bytes.len());
    assert!(restored == bytes, "restored bytes differ from input");
    assert_eq!(reader.read(&mut [0; 1]).unwrap(), 0);
    let report = store.verify().unwrap();
    assert_eq!(report.checked, 3);
    assert!(report.corrupt.is_empty());

    let empty = store.put(std::io::empty()).unwrap();
    assert!(store.manifest_chunks(&empty).unwrap().is_empty());
    let mut reader = store.open(&empty).unwrap();
    assert_eq!(reader.size(), 0);
    assert_eq!(reader.digest(), ObjectId::of(b""));
    assert_eq!(reader.read(&mut [0; 1]).unwrap(), 0);
}

#[test]
fn rejects_wrong_content_and_detects_corruption_even_in_partial_replicas() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("objects");
    let store = ChunkStore::new(&root, dir.path().join("tmp"));
    let bytes = b"valid payload";
    let chunk = ObjectId::of(bytes);
    assert!(matches!(
        store.import_part(false, &chunk, b"different"),
        Err(Error::Corrupt(_))
    ));
    assert!(matches!(store.read_part(false, &chunk), Err(Error::NotFound(id)) if id == chunk));
    let oversized = vec![0; CHUNK_SIZE + 1];
    let too_big = ObjectId::of(&oversized);
    assert!(matches!(
        store.import_part(false, &too_big, &oversized),
        Err(Error::Corrupt(_))
    ));
    assert!(matches!(store.read_part(false, &too_big), Err(Error::NotFound(id)) if id == too_big));
    let id = store.put(bytes.as_slice()).unwrap();
    fs::remove_file(part_path(&root, "chunk", chunk)).unwrap();
    let partial = store.verify_available().unwrap();
    assert_eq!(partial.checked, 1);
    assert!(partial.corrupt.is_empty());
    assert_eq!(store.verify().unwrap().corrupt, [id]);

    store.import_part(false, &chunk, bytes).unwrap();
    store.import_part(false, &chunk, bytes).unwrap();
    assert_eq!(store.read_part(false, &chunk).unwrap(), bytes);
    assert!(store.verify_available().unwrap().corrupt.is_empty());
    fs::write(part_path(&root, "chunk", chunk), b"modified").unwrap();
    let report = store.verify_available().unwrap();
    assert_eq!(report.checked, 2);
    assert_eq!(report.corrupt, [id, chunk]);
    assert!(matches!(
        store.import_part(false, &chunk, bytes),
        Err(Error::Corrupt(_))
    ));
    let damaged = part_path(&root, "chunk", chunk);
    fs::remove_file(&damaged).unwrap();
    fs::create_dir(&damaged).unwrap();
    assert!(matches!(
        store.read_part(false, &chunk),
        Err(Error::Corrupt(_))
    ));
}

#[cfg(unix)]
#[test]
fn a_link_with_matching_bytes_is_still_an_invalid_chunk() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("objects");
    let store = ChunkStore::new(&root, dir.path().join("tmp"));
    let bytes = b"stored bytes";
    let manifest = store.put(bytes.as_slice()).unwrap();
    let chunk = ObjectId::of(bytes);
    let original = part_path(&root, "chunk", chunk);
    let outside = dir.path().join("other-file");
    fs::rename(&original, &outside).unwrap();
    std::os::unix::fs::symlink(&outside, &original).unwrap();

    assert!(matches!(
        store.read_part(false, &chunk),
        Err(Error::Corrupt(_))
    ));
    let verification = store.verify_available().unwrap();
    assert_eq!(verification.corrupt, [manifest, chunk]);
    assert_eq!(fs::read(outside).unwrap(), bytes);
}

#[test]
fn rejects_malformed_manifests_and_verifies_the_stream_digest() {
    let dir = tempfile::tempdir().unwrap();
    let store = ChunkStore::new(dir.path().join("objects"), dir.path().join("tmp"));
    let id = store.put(b"hello".as_slice()).unwrap();
    let correct = store.read_part(true, &id).unwrap();
    let mut bad_magic = correct.clone();
    bad_magic[0] ^= 1;
    let mut bad_count = correct.clone();
    bad_count[8..16].copy_from_slice(&0_u64.to_be_bytes());
    for malformed in [&correct[..47], &correct[..79], &bad_magic, &bad_count] {
        let id = ObjectId::of(malformed);
        store.import_part(true, &id, malformed).unwrap();
        assert!(matches!(store.open(&id), Err(Error::Corrupt(_))));
    }

    for (offset, rejected_bytes) in [(15, b"".as_slice()), (16, b"hello".as_slice())] {
        let mut invalid = correct.clone();
        invalid[offset] ^= 1;
        let id = ObjectId::of(&invalid);
        store.import_part(true, &id, &invalid).unwrap();
        let mut out = Vec::new();
        assert!(store.open(&id).unwrap().read_to_end(&mut out).is_err());
        assert_eq!(out, rejected_bytes);
        assert!(store.verify_available().unwrap().corrupt.contains(&id));
    }
}
