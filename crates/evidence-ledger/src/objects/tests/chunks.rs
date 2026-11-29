#![allow(clippy::unwrap_used)]

use super::*;

#[test]
fn the_last_manifest_slot_accepts_one_chunk_and_rejects_the_next() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("objects");
    let store = ChunkStore::new(&root, dir.path().join("tmp"));
    let chunk = vec![b'x'; CHUNK_SIZE];
    let existing = store.put(chunk.as_slice()).unwrap();
    let chunk_id = store.manifest_chunks(&existing).unwrap()[0];

    // Build the manifest's list at its physical 4 MiB limit without streaming
    // the half tebibyte of identical bytes those earlier entries represent.
    let capacity = 131_070;
    let mut writer = store.writer();
    writer.chunks = vec![chunk_id; capacity - 1];
    writer.bytes.extend_from_slice(b"last chunk");
    writer.save_chunk().unwrap();
    assert_eq!(writer.chunks.len(), capacity);
    let stored = writer.chunks[capacity - 1];
    assert_eq!(store.read_part(false, &stored).unwrap(), b"last chunk");
    assert!(writer.bytes.is_empty());

    writer.bytes.extend_from_slice(b"one too many");
    assert!(matches!(
        writer.save_chunk(),
        Err(Error::Corrupt(
            "byte stream exceeds the chunk manifest capacity"
        ))
    ));
    assert_eq!(writer.chunks.len(), capacity);
    assert_eq!(writer.bytes, b"one too many");
    assert!(matches!(
        store.read_part(false, &ObjectId::of(b"one too many")),
        Err(Error::NotFound(_))
    ));
}
