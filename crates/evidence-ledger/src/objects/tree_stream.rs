//! Deterministic streaming representation of a CAS directory tree.

use std::io::{self, Read, Write};

use super::{EntryKind, ObjectId, Store, Tree};

const MAX_TREE: usize = 64 * 1024 * 1024;
const MAX_DEPTH: usize = 256;

/// Writes a canonical deterministic stream encoding of tree `id` and all its descendant blobs.
pub fn write_tree_stream(
    store: &Store,
    id: ObjectId,
    reserved_names: &[&str],
    out: &mut impl Write,
) -> crate::Result<()> {
    write_tree(store, id, reserved_names, out, 0)
}

fn write_tree(
    store: &Store,
    id: ObjectId,
    reserved_names: &[&str],
    out: &mut impl Write,
    depth: usize,
) -> crate::Result<()> {
    if depth > MAX_DEPTH {
        return Err(invalid());
    }
    let tree = store.read_tree(&id)?;
    let encoded = tree.encode();
    crate::validate_shared_tree(&tree, reserved_names)?;
    if encoded.len() > MAX_TREE || ObjectId::of(&encoded) != id {
        return Err(invalid());
    }
    write_frame(out, &encoded)?;
    for entry in tree.entries() {
        if entry.kind == EntryKind::Tree {
            write_tree(store, entry.id, reserved_names, out, depth + 1)?;
        } else {
            let mut file = store.open_blob(&entry.id)?;
            let len = file.metadata().map_err(stream)?.len();
            out.write_all(&len.to_be_bytes()).map_err(stream)?;
            if io::copy(&mut file, out).map_err(stream)? != len {
                return Err(invalid());
            }
        }
    }
    Ok(())
}

/// Reads and verifies a canonical tree stream into `store`, returning the root tree's [`ObjectId`].
pub fn read_tree_stream(
    store: &Store,
    reserved_names: &[&str],
    input: &mut impl Read,
) -> crate::Result<ObjectId> {
    let id = read_tree(store, reserved_names, input, None, 0)?;
    if input.read(&mut [0]).map_err(stream)? != 0 {
        return Err(invalid());
    }
    Ok(id)
}

fn read_tree(
    store: &Store,
    reserved_names: &[&str],
    input: &mut impl Read,
    expected: Option<ObjectId>,
    depth: usize,
) -> crate::Result<ObjectId> {
    if depth > MAX_DEPTH {
        return Err(invalid());
    }
    let size = usize::try_from(read_size(input)?)
        .ok()
        .filter(|n| *n <= MAX_TREE)
        .ok_or_else(invalid)?;
    let mut encoded = vec![0; size];
    input.read_exact(&mut encoded).map_err(stream)?;
    let tree = Tree::decode(&encoded)?;
    crate::validate_shared_tree(&tree, reserved_names)?;
    let id = ObjectId::of(&encoded);
    if tree.encode() != encoded || expected.is_some_and(|expected| id != expected) {
        return Err(invalid());
    }
    for entry in tree.entries() {
        if entry.kind == EntryKind::Tree {
            read_tree(store, reserved_names, input, Some(entry.id), depth + 1)?;
        } else {
            let size = read_size(input)?;
            let mut bytes = input.by_ref().take(size);
            if store.put_reader(&mut bytes)? != entry.id || bytes.limit() != 0 {
                return Err(invalid());
            }
        }
    }
    Ok(store.put_tree(&tree)?)
}

fn read_size(input: &mut impl Read) -> crate::Result<u64> {
    let mut size = [0; 8];
    input.read_exact(&mut size).map_err(stream)?;
    Ok(u64::from_be_bytes(size))
}

fn write_frame(out: &mut impl Write, bytes: &[u8]) -> crate::Result<()> {
    out.write_all(&(bytes.len() as u64).to_be_bytes())
        .map_err(stream)?;
    out.write_all(bytes).map_err(stream)
}

fn invalid() -> crate::Error {
    crate::Error::Invalid("invalid tree stream".into())
}

fn stream(error: io::Error) -> crate::Error {
    crate::Error::io("tree stream", error)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::fs;
    use std::io;
    use std::path::Path;

    use super::{read_tree_stream, write_tree_stream};
    use crate::Error;
    use crate::objects::Store;

    #[test]
    fn tree_stream_validates_size_before_reading_bytes() {
        const TREE_LIMIT: u64 = 64 * 1024 * 1024;
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("cas"));
        let path = dir.path().join("subject");
        fs::create_dir(&path).unwrap();
        fs::write(path.join("notes.txt"), "archived notes\n").unwrap();
        let original = store.put_path(&path).unwrap();
        let mut frame = Vec::new();
        write_tree_stream(&store, original, &[".git"], &mut frame).unwrap();
        let destination = Store::at(dir.path().join("restored"));
        assert_eq!(
            read_tree_stream(&destination, &[".git"], &mut frame.as_slice()).unwrap(),
            original
        );

        let permitted = TREE_LIMIT.to_be_bytes();
        let truncated =
            read_tree_stream(&destination, &[".git"], &mut permitted.as_slice()).unwrap_err();
        assert!(matches!(truncated, Error::Io { path, source }
            if path == Path::new("tree stream") && source.kind() == io::ErrorKind::UnexpectedEof));

        for size in [TREE_LIMIT + 1, u64::MAX] {
            let oversized = size.to_be_bytes();
            let error =
                read_tree_stream(&destination, &[".git"], &mut oversized.as_slice()).unwrap_err();
            assert!(matches!(error, Error::Invalid(message) if message == "invalid tree stream"));
        }
        let restored = dir.path().join("materialized");
        destination.materialize(&original, &restored).unwrap();
        assert_eq!(
            fs::read(restored.join("notes.txt")).unwrap(),
            b"archived notes\n"
        );
    }
}
