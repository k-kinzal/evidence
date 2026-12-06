# evidence-ledger

The Ledger stores immutable records and their content. A record's ID is the SHA-256
digest of its canonical bytes. Each version names its causal predecessors in the
same history, and a participant can fetch records and their dependencies from
another ledger. The client supplies the record schema, the shareable object
references, and the decisions about which versions to adopt.

| Interface | Responsibility |
|---|---|
| `Ledger<R>` and `Record` | Verify and append records of a client-defined type |
| `History<R>` | Walk ancestry, find heads and common ancestors, and select related records |
| `Ledger::receive` and `Ledger::stage_import` | Accept verified records and shared object parts over `evidence_ledger::transport` |
| `SharedObjects` | Read and publish streams, list and resolve shared trees, and transfer object parts |
| `objects::Store` | Store and verify local plaintext or encrypted blobs and Merkle trees |
| `journal::Journal` | Lock the worktree and commit or recover changes to files and directories |

The Evidence Core is the client for Evidence records. It interprets definitions, propagates
confidentiality through the knowledge graph, and determines merge outcomes and restoration
methods. The ledger uses the object references it receives to transfer content, including
records whose content is unavailable to a peer. Core supplies the project-reserved path
names, the paths for its local state and keys, and the Git configuration. The Ledger
verifies portable paths and stores keys at the supplied paths. [The Ledger](../../spec/ledger.md)
describes the filesystem layout and encodings.

## Example

```rust
use evidence_ledger::objects::{ObjectKind, Store, hash_path};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let data = dir.path().join("data");
    std::fs::create_dir_all(data.join("sub"))?;
    std::fs::write(data.join("a.txt"), "a")?;
    std::fs::write(data.join("sub/b.txt"), "b")?;

    let store = Store::open(dir.path().join("objects"))?;
    let tree = store.put_path(&data)?; // the directory as a Merkle tree
    assert_eq!(tree, hash_path(&data)?); // same id without storing

    let (kind, blob) = store.resolve(&tree, "sub/b.txt")?;
    assert_eq!(kind, ObjectKind::Blob);
    assert_eq!(store.read_blob(&blob)?, b"b");
    assert!(store.verify()?.corrupt.is_empty());
    Ok(())
}
```

## Layout on disk

Each object is stored in a directory named after the first two hex digits of its id:

```text
objects/
  blob/9f/2c…   file contents
  tree/77/ab…   encoded directory listings (`cas-fs-tree 1` header, one `kind hex name` line per entry)
  sealed/          authenticated encrypted blobs and trees, addressed by ciphertext
  public/v1/       shareable public snapshots and attachments
  confidential/v1/ encrypted shared replay and pin objects
  tmp/             temporary files during writes
```

Tree entries distinguish files, executable files, symbolic links, and directories.
`ChunkStore` splits shared objects into chunks and verifies the manifest, individual
chunks, and stream digest before restoration completes.

License: MIT OR Apache-2.0.
