# evidence-ledger

`evidence-ledger` is a general-purpose, decentralized, content-addressed record and object
ledger. It stores immutable records identified by the SHA-256 digest of their RFC 8785
canonical JSON bytes, tracks per-stream causal DAG histories and branch lines, enforces
information-flow confidentiality and purpose-isolated key scopes, synchronizes replicas via
radix-16 range-fingerprint set reconciliation, and commits local mutations through
crash-recoverable redo/undo journals.

The Ledger never interprets client record semantics: any application (including Evidence Core)
supplies its own record schema via the [`Record`] trait, declares shareable object roots, and
retains full ownership of merge/adoption policies.

## Core Interfaces & Replaceable Ports

| Interface | Responsibility |
|---|---|
| `Ledger<R>` & `Record` | Verify canonical encoding and causal edges, persist and query immutable records |
| `History<R>` & `BranchManifest` | Walk ancestry, compute branch `heads`, deterministic `common_ancestor`, `parent_first`, and scoped selections |
| `FactStorage` (`FsFactStorage`, `MemoryFactStorage`) | Replaceable persistence port for immutable records and branch manifests |
| `PartStorage` (`MemoryPartStorage`, `OverlayPartStorage`) | Replaceable persistence port for chunked shared object manifests and chunks |
| `Entropy` (`OsEntropy`, `SeededEntropy`) | Replaceable randomness port for production keys/nonces and deterministic simulation |
| `transport::Peer` / `PeerServer` / `PeerTransport` | Synchronize records and parts over memory, arbitrary `Read+Write` streams, filesystem, TCP, or mTLS with ACLs and quotas |
| `SharedObjects` & `objects::ChunkStore` | Chunked (`EVCHNK01`) and Merkle tree (`EVPTREE1`) shared content with partial-replica verification and GC |
| `objects::Store` | Local plaintext or XChaCha20-Poly1305 STREAM (`EVOBJ001`) encrypted blobs and `cas-fs-tree 1` Merkle trees |
| `confidentiality` | `propagate` lattice, HKDF-SHA256 `ScopedKey`, AAD-bound `Envelope`, Argon2id possession/master-key `ConfidentialGrant` (`EVGRNT01`), dual-wrapped DEK bodies (`DualWrapBody`) |
| `journal::Journal` & `index::Index` | Writer/reader locks and crash-recoverable redo & multi-unit undo transactions |
| `sim` | Deterministic Simulation Testing (DST) fault-injecting storage ports and duplex wire channels |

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

Each content-addressed object is fanned out by the first two lowercase hex digits of its ID:

```text
records/<2 hex>/<62 hex>       immutable canonical JSON records
branches/<2 hex>/<62 hex>      immutable branch seed manifests
heads/<sha256(line)>/...       adopted per-stream revision pointers
objects/
  blob/<2 hex>/<62 hex>        local plaintext file blobs
  tree/<2 hex>/<62 hex>        canonical directory listings (`cas-fs-tree 1`)
  sealed/{blob,tree}/...       authenticated encrypted local objects (`EVOBJ001`)
  public/v1/{manifest,chunk}/  shareable public chunked objects (`EVCHNK01`, `EVPTREE1`)
  confidential/v1/...          encrypted shared grants (`EVGRNT01`)
  tmp/                         atomic staging area
```

## Quality Assurance

- **Formal proofs (Lean 4)**: [`formal/ledger/`](../../formal/ledger/Ledger.lean) (`cd formal/ledger && lake build`)
- **Deterministic Simulation Testing**: `cargo test -p evidence-ledger --test dst`
- **Property-Based Testing**: `cargo test -p evidence-ledger --test properties`
- **Fuzzing**: `fuzz/fuzz_targets/ledger_parse.rs` and `fuzz/fuzz_targets/ledger_protocol.rs`
- **Specification**: [The Ledger](../../spec/ledger.md)

License: MIT OR Apache-2.0.
