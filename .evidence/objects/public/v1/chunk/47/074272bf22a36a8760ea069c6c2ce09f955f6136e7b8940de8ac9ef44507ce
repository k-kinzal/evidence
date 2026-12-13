# The Ledger

AGENTS.md places a foundation under `evidence`: a general-purpose decentralized data model
that every record follows, handling only content identity, immutability, causal history,
synchronization, crash-safe atomicity, and confidentiality—never the domain semantics of
client records. This chapter specifies that foundation (`evidence-ledger`) so it stands on
its own as a reusable distributed ledger engine and defines the exact boundary through which
Evidence Core (or any other client application) builds on top of it.

## Records

The Ledger is generic over a client-defined **record** type `R: Record`. A record represents
one immutable version of one logical stream identifier (`id`). The Ledger never interprets
client payloads; instead, each record exposes a minimal structural projection (`RecordLinks`)
and optional shared object roots:

```mermaid
classDiagram
    direction LR
    class RecordLinks {
        id : stream identifier
        branch : display name
        line : immutable branch line
        parents : sorted unique ObjectIds
        ancestor : optional common ancestor
        path : portable relative path
        dependencies : set of stream IDs
    }
    class ClientRecord {
        opaque domain payload
        wire() projection
        validate_wire()
        validate()
        objects() : ObjectRoot[]
        RESERVED_NAMES
    }
    class ObjectRoot {
        visibility : public | confidential
        id : manifest ObjectId
        kind : blob | tree
    }
    ClientRecord "1" --> "1" RecordLinks : exposes structure
    ClientRecord "1" --> "0..*" ObjectRoot : names shared content
    RecordLinks "1" --> "0..*" RecordLinks : parents (same stream id)
    RecordLinks "1" ..> "0..*" RecordLinks : dependencies (by stream id)
```

### Boundary of Responsibilities

| Concern | Ledger (`evidence-ledger`) | Client (e.g., Evidence Core) |
|---|---|---|
| Identity & canonicalization | `ObjectId` (SHA-256), RFC 8785 JCS, `cas-fs-tree 1`, `EVCHNK01`, `EVPTREE1` | Domain record schema and payload fields |
| Graph & causal validity | Parent existence, same-stream edges, acyclicity, strictly sorted unique parents, `ancestor` soundness, no self-dependencies | Meaning of record kinds (`define`, `run`, `pin`, `merge`, `conflict`, `resolve`, `revert`) |
| Heads & branches | `BranchManifest`, `heads`, `ancestors`, `common_ancestor`, `parent_first`, `select` | Branch switching, 3-way merge algorithms, conflict markers, adoption decisions |
| Synchronization | Add-only replication, radix-16 range-fingerprint reconciliation, `PeerTransport`, mTLS/ACL/quotas | Remote configuration, target syntax, CLI output |
| Confidentiality | `propagate` lattice, HKDF `ScopedKey`, `Envelope` AAD, `EVGRNT01` grants, DEK wrap/unwrap, encrypted CAS | Visibility policy syntax, deciding which definitions/results are public vs confidential |
| Atomicity & storage | Redo/undo journals, locks, `FactStorage`, `PartStorage`, `Index`, `objects::Store` | Project layout (`.evidence/`), worktree files, reserved names |

Every record entering the Ledger must satisfy these structural invariants:

- `id` is non-empty and contains no control characters; `issue_id` / `issue_id_with` can mint fresh opaque stream IDs (`<prefix><32 lowercase hex>`).
- `branch` is a valid identifier (`[a-z0-9][a-z0-9._-]{0,127}`).
- `(line == "main") ↔ (branch == "main")`; any non-`main` `line` must be a valid canonical `ObjectId`.
- `path` is a portable relative path (non-empty, no `\`, `:`, control characters, or empty/`.`/`..` segments).
- `parents` are strictly ascending by `ObjectId` (sorted, no duplicates), never contain the record's own ID, exist in the store, and share the exact same stream `id`.
- `ancestor`, if present, is not the record's own ID, requires non-empty `parents`, and must be a causal ancestor of every ID in `parents`.
- `dependencies` contain valid stream IDs and never contain the record's own `id`.
- Canonical byte length is at most `MAX_RECORD` (4 MiB).

Clients distinguish `validate_wire()` (relay-safe checks on version and public headers without opening confidential payloads) from `validate()` (full admission validation run before authoring or accepting records) and `wire()` (projecting an unlocked in-memory record back to its canonical stored wire form).

## Identity

Records and content objects are identified strictly by their content. An **identity**
(`ObjectId`) is the SHA-256 digest of the identified bytes, formatted canonically as `sha256:`
followed by exactly 64 **lowercase** hexadecimal digits. Parsing and formatting form a strict
bijection: uppercase hexadecimal digits, wrong lengths, or other prefixes are rejected.

The identity of a file is the digest of its raw bytes. The identity of a directory is the
digest of its **tree** (`cas-fs-tree 1`): a header line `cas-fs-tree 1\n`, followed by one
LF-terminated line per entry `<kind> <64 lowercase hex> <name>\n`, where `<kind>` is `file`,
`exec`, `link`, or `tree`, sorted strictly ascending by UTF-8 `<name>` with no duplicate or
invalid names (empty, `.`, `..`, or containing `/`, `\n`, `\r`, `\0`). A symbolic link is
identified by the UTF-8 bytes of its target path. `Tree::decode` enforces canonical LF line
endings, lowercase hex, and strict ascending order so `Tree::decode(b) = Ok(t) ⇔ t.encode() = b`.

```text
data/a.txt       "hello\n"     sha256:5891b5b522d5df086d0ff0b110fbd9d21bb4fc7163af34d08286a2e846f6be03
data/sub/b.txt   "x\n"
data/sub         tree          sha256:745adce8e70ccfdf87ab9662dde344c570a2de9bdf10b97425eea8ea9345d73c
data             tree          sha256:4d2f18575444c98ce906d3b1e8597d2f05ebdf6c18815c8c7ecbf4a0998d58a4

cas-fs-tree 1
file 5891b5b522d5df086d0ff0b110fbd9d21bb4fc7163af34d08286a2e846f6be03 a.txt
tree 745adce8e70ccfdf87ab9662dde344c570a2de9bdf10b97425eea8ea9345d73c sub
```

The identity of a record is the digest of its compact canonical JSON encoding under RFC 8785
(JSON Canonicalization Scheme: UTF-16 property-name ordering, ECMAScript number serialization,
preserved array order). Integer fields are restricted to the interoperable range
`−(2⁵³−1) ..= (2⁵³−1)`; larger exact integers must be serialized as strings. Any record whose
bytes do not match its exact canonical encoding is rejected on decode even if its digest
matches.

Identity does not depend on storage representation. Shared streams are split into chunks of
at most 4 MiB listed in a manifest carrying the whole-stream digest; encrypted local objects
are stored under their ciphertext digest while a private local lookup maps plaintext logical
IDs to ciphertext IDs, preventing plaintext-guessing oracles over published digests.

Because identity is derived from content, no participant need trust the relay or storage
medium. Every record, manifest, chunk, reassembled stream, and decrypted object is verified
against its identity and canonical grammar on load, import, and audit. Corrupted or forged
data fails verification and is never adopted.

## Immutability

Once written, a record, branch manifest, or object part never changes. All immutable facts and
parts are written **create-only**: writing an ID that already exists succeeds as a no-op if
and only if the stored bytes are identical, and fails with a corruption error if the bytes
differ. No protocol operation mutates or deletes an existing record.

All logical changes—updates, deletions, reverts, merges, conflicts, and resolutions—are
represented by appending new records whose `parents` reference prior versions. In Evidence
Core, for example, editing a subject appends a `pin` or `run` record, deleting a piece of knowledge appends
a `define` record with `deleted = true`, taking back a prior version appends a `revert`
record, and joining concurrent versions appends a `merge` or `conflict` record.

## History

History is maintained **per stream identifier (`id`)**, not as a single global repository
chain. A record names its direct causal predecessors in the same stream as `parents`; an
initial version has no parents. Dependencies on other streams appear in `dependencies` but
never as `parents`, so recording a version of one stream never rewrites another and partial
replicas can synchronize individual streams with their transitive dependencies.

Because `parents` are hashed into the record's content identity, every record cryptographically
commits to its entire causal ancestry (`Anc`). Causal edges are acyclic (`WellFormed`), and
because stores are append-only, adding new records never alters the ancestry of any existing
record (`anc_closed_inv`). Self-reported timestamps and authors are client metadata and are
never used by the Ledger to determine causal order.

The **heads** of a stream on a branch `line` under a visibility predicate `visible` are the
visible records on `line` that have no strict visible descendant on `line` (`History::heads`).
Formally (proved in `formal/ledger/Ledger/DAG.lean`):

- **Antichain**: No two distinct heads on a branch line are ancestors of one another (`heads_antichain`), and the set-difference algorithm used by `History::heads` matches the declarative head definition (`heads_alg_iff_isHead`).
- **Dominance**: Every visible record on a branch line is an ancestor of at least one head on that line (`heads_dominate`).
- **Topological order**: `History::parent_first()` performs post-order DFS emitting every record strictly after all of its parents (`parent_first_topological`) so receivers can validate causal closure in a single pass.
- **Partial-replica closure**: `History::selected_ids()` / `select()` restricts any well-formed store to selected targets plus their causal ancestors, always preserving `WellFormed` (`selectClosure_well_formed`).

### Branches

A **branch** is a named set of per-stream histories identified by a display `name` and an
immutable `line`. The initial branch has `name = "main"` and `line = "main"`. Every other
branch is anchored by an immutable `BranchManifest`:

- Canonical RFC 8785 JSON tuple `[1, name, nonce, seed]`, where `name ≠ "main"`, `nonce` is a
  fresh 32-byte random `ObjectId` (injectable via `Entropy`), and `seed` is a map from valid
  stream IDs to their starting record `ObjectId`s.
- **Causal-closure admission & arrival-order invariance**: `save_manifest`, `stage_manifest`,
  wire `OfferBranch`, and full-branch `Peer::fetch(branch, None, ...)` across all transports
  (`Peer::memory`, `Peer::local`, and TCP/stream `Peer::from_stream`) require every seeded
  `(stream, hash)` entry to exist in the store/fetched inventory and belong to `stream`
  (`ManifestClosed`), so no arrival order can poison or brick a full replica
  (`syncLedger_well_formed`). On partial replicas importing scoped histories (`import_history` /
  `stage_import`), any seed hash already present locally must match its declared `stream` (rejecting
  poisoned seeds immediately), while honest out-of-scope missing seeds remain arrival-order
  commutative and `History::effective_seed(line)` exposes only verified present seed bindings
  (`effectiveSeed_sound`, equal to `manifest.seed` whenever closed via
  `effectiveSeed_eq_seed_of_closed`).
- The branch's permanent `line` is `ObjectId::of(canonical_bytes)` (at most `MAX_RECORD`).

Because two independently created branches with the same display name have distinct nonces
and therefore distinct `line` identities, branch names never silently collide across peers.
Branch manifests transfer even before any record is written on the branch.

In Evidence Core, `evidence branch NAME` creates a manifest from the current single-head
state, `evidence switch NAME` materializes the target branch when the worktree is clean and
resolved, `evidence branch -d NAME` removes the local branch pointer while retaining immutable
records, and `evidence merge NAME` combines branches stream by stream.

### Merging and Conflicts

To combine concurrent versions (`parents`), the Ledger provides deterministic base selection:
`History::common_ancestor(parents)` computes the intersection `shared` of all `ancestors(p)`
for `p ∈ parents`, removes every node that appears as a direct parent of any node in `shared`,
and selects the remaining node with the smallest `ObjectId`.

Formally (proved in `formal/ledger/Ledger/DAG.lean`):

- Because `shared` is downward-closed, removing direct parents of `shared` yields the **exact**
  set of maximal common ancestors (`direct_parent_pruning_iff_maximal`).
- Selection is **permutation-invariant** (`common_ancestor([a, b]) == common_ancestor([b, a])`)
  and **idempotent** (`common_ancestor([a, a]) == Some(a)`), guaranteeing that independent
  participants always choose the exact same merge base without coordination.

How payloads are merged or marked conflicted is defined by the client (for example, Evidence
Core implements line-based plaintext merges, conflict records, and resolution workflows on top
of `common_ancestor` and deterministic envelope sealing).

```mermaid
flowchart LR
    p0["v0<br/>initial"]
    p1["v1 · peer A"]
    p2["v2 · peer B"]
    m["merge<br/>deterministic base = v0"]
    a["v3 · peer A"]
    b["v4 · peer B"]
    c["conflict<br/>base = merge"]
    r["resolve"]
    p0 --> p1 --> m
    p0 --> p2 --> m
    m --> a --> c
    m --> b --> c
    c --> r
```

A conflict head is superseded when another visible head covers all its conflicting parents
and settles the conflict (or introduces a different conflicting parent set).

## Participants and Synchronization

A **participant** holds a local Ledger (a worktree with working files, a bare relay/hub, or an
embedded/in-memory node). Participants record versions offline and synchronize asynchronously
through add-only transfers over `PeerTransport`.

Replication forms a **join-semilattice** over compatible content-addressed stores (`sync` is
associative, commutative, and idempotent—proved in `formal/ledger/Ledger/Sync.lean`),
yielding **Strong Eventual Consistency (SEC)**: any two honest participants that exchange the
same set of valid records—in any order, across arbitrary partitions, retries, or duplicate
deliveries—converge to the exact same record graph, `inventory_id()` (hashed purely over sorted
immutable `FactStorage` manifests and records with explicit `EVINV01\0` domain separation and
element-count prefixes, invariant to `catalog.sqlite`), and branch `heads()`.

### Range-Based Set Reconciliation and Wire Protocol

Network peers exchange length-prefixed frames (`u32` big-endian length, allocated incrementally;
control messages capped at `MAX_CONTROL` = 4 MiB, data payloads at `MAX_PAYLOAD` = 16 MiB)
carrying JSON control messages (`Request` / `Reply`) and raw verified byte payloads:

1. **Fetch (`Scope` → `Range` → `Record` → `Branches`)**:
   - The client selects `Scope { branch, targets }` (where `targets` expands transitively via
     `History::selected_ids` to include matching IDs, paths, aliases, path prefixes,
     dependencies, branch seed records, and all causal ancestors).
   - Client and server reconcile the sorted set of matching record IDs using **radix-16
     prefix-tree range fingerprinting**: for each hex prefix, both compute
     `SHA-256("evidence-range/v1" || id_1 || ... || id_n)`.
   - Matching `(count, fingerprint)` skips the entire subtree without transferring IDs or
     records. On mismatch, ranges with `count ≤ 64` (`LEAF`) return their sorted leaf ID list
     (verified by the client against prefix, strict sorting, `count`, and leaf fingerprint);
     larger ranges split into the 16 child hex prefixes.
   - **Adversarial termination & cardinality conservation (`RangeReconciler`)**: the pure
     client-side state machine enforces a hard root cardinality cap (`MAX_RECONCILE_RECORDS` =
     1,000,000), a hard total step ceiling (`MAX_TOTAL_RANGE_STEPS` = 2,000,000, with effective
     budget `min(max(MAX_RANGE_STEPS, 2 * count), MAX_TOTAL_RANGE_STEPS)`), and strict
     parent-child cardinality conservation (`∑ child.count == parent.count` across every split,
     rejecting immediately if a running child sum exceeds `parent.count`). Under collision-free
     fingerprints, reconciliation is provably sound and complete against honest peers
     (`reconcile_mem_iff`) and unconditionally bounded against arbitrary adversarial servers
     (`adv_reconcile_terminates_bounded`).
   - Only missing records are requested via `Record(id)` and verified via `decode_record`.
   - Under collision-free fingerprints, reconciliation is provably sound and complete
     (`reconcile_mem_iff`).
2. **Offer (`Offer(id)` → `NeedRecord` / `Need(Part)` → `Accepted(Offer)`)**:
   - Senders push records parent-first. The server receives record bytes and missing shared
     object parts into an isolated staging overlay **outside** the repository writer lock so
     slow network peers cannot starve local writers, validates full admission (`encode_record`
     + causal edges + part digests), and commits atomically.
3. **On-Demand Parts (`Get(Part)`)**:
   - Servers only serve parts reachable from their published records (`published_parts`).

```mermaid
sequenceDiagram
    participant A as Peer A
    participant H as Relay / Peer B
    A->>H: Offer(record_id), parents first
    H-->>A: NeedRecord (if absent)
    A->>H: canonical record bytes
    H->>H: decode_record + Policy write check + stage outside lock
    H-->>A: Need(Part) for missing manifests/chunks
    A->>H: verified part bytes
    H->>H: lock + validate edges + atomic commit
    H-->>A: Accepted(Offer { added, objects, complete })
    A->>H: Scope(branch, targets) + Range("")
    H-->>A: Range { count, fingerprint, ids? } (radix-16 descent on mismatch)
    A->>H: Record(missing_id) / Branches(branch)
    H-->>A: canonical record bytes / BranchManifests
```

What a received record means is decided by the receiving client, never by the Ledger. The
Ledger tracks per-peer **receipts** (which records were accepted from which named peer) and
`_authored` markers locally so clients can enforce trust policies (such as
`branch.NAME.remote`) without consensus. Partial replicas may hold a scoped subset of records
and omit object parts; `SharedObjects::verify_roots` distinguishes absent parts (`missing`)
from integrity failures (`corrupt`).

In Evidence Core, `evidence update`, `evidence push`, and `evidence clone` drive these
primitives over filesystem or `tls://` remotes; `--offline` skips fetch, dry runs use
in-memory `History::preview` without creating files or locks, and pushing to the same local
store is a no-op.

## Atomicity

The Ledger enforces all-or-nothing crash recovery on local filesystems through two composable
mechanisms coordinated by a single lock boundary (`Journal`):

1. **Single-Transaction Redo Journal (`Transaction`)**:
   - A writer acquires the exclusive `WriteLock` and runs `Journal::recover()` before writing.
   - File replacements, directory swaps, deletions, staged shared object parts, local SQLite
     `Index` row mutations, and final publications (immutable records, receipts, adopted heads)
     are staged inside a transaction directory together with `manifest.json`.
   - `Transaction` enforces hierarchical target-path disjointness across `entries`, `deletions`,
     and `final_entries` (rejecting exact duplicates and ancestor/descendant path containment
     after component normalization) so destructive staged-file renames during crash replay remain
     strictly idempotent on hierarchical filesystems.
   - All staged bytes and parent directories are synchronized (`fsync`) before writing the
     durable `COMMITTED` marker.
   - On recovery: any transaction without `COMMITTED` is discarded cleanly (exact pre-state);
     any transaction with `COMMITTED` is rolled forward idempotently (`apply` tolerates already-moved
     staged entries, already-deleted targets, and repeated SQLite upserts; directory swaps use
     a `.previous` backup and restore on failure), then `COMMITTED` is unlinked before removing
     the directory.
2. **Multi-Unit Operation Undo Journal (`Journal::operation`)**:
   - When multiple dependent adoptions must become provisionally visible to subsequent steps
     under one atomic decision, each committed unit first records a monotonically numbered
     pre-image undo entry (prior files, prior SQLite row values, newly created directories,
     and `-wal`/`-shm` sidecar cleanup for newly created SQLite databases) before moving
     provisional values into place.
   - A single operation `COMMITTED` marker accepts the whole sequence and retires it via an
     atomic rename to `completed-operation`.
   - Without `COMMITTED`, recovery replays undo entries newest-first (retiring each entry to
     `*.done` atomically) to restore the exact pre-operation state even across mid-rollback
     crashes (`undo_crash_recovery_idempotent`). If a rollback itself fails, a durable `FAILED`
     marker halts further automatic recovery to prevent silent data loss.

Formally (proved in `formal/ledger/Ledger/Journal.lean`), both redo and undo state machines
guarantee crash atomicity across pre-commit, mid-apply, multi-crash recovery under destructive
staged-file consumption (`redo_crash_atomicity`, `redo_recovery_crash_idempotent`), and both
inter-entry `.done` retirement and intra-entry rollback crashes
(`undo_operation_restores_init`, `undo_crash_recovery_idempotent`,
`undo_intra_entry_crash_idempotent`).

When `Ledger` runs over custom storage ports (`with_backends` / `with_storage`) without a
filesystem `Journal`, individual immutable fact/part writes are create-only atomic and
multi-record imports (`import_history`) advance in parent-first causal-prefix order so an
interrupted transfer leaves a valid causal prefix rather than partial corruption; multi-file
all-or-nothing batching requires a filesystem `Journal` (or a transactional port wrapper).

Readers acquire a shared `ReadLock` without initializing storage or running recovery; if
`ReadLock::pending() != 0`, inspection is deferred until a writer completes recovery. Direct
OS filesystem reads outside the lock can observe provisional files between crash and recovery.

## Confidentiality

The Ledger provides a pure structural information-flow library and cryptographic primitives
independent of client record semantics (`evidence_ledger::confidentiality`); clients invoke
`propagate` / `propagate_with_policy` when deciding record/object visibility, since `Ledger<R>`
itself does not interpret client payload visibility:

1. **Confidentiality Propagation Lattice (`propagate` / `propagate_with_policy`)**:
   - Inputs: optional requested `Visibility` (`Public` | `Confidential`), encryption availability
     and default visibility policy (`default_encrypted` / `default_visibility`), and each
     dependency's `DependencyVisibility` (`Public` | `Confidential` | `Unknown`).
   - Formally proved invariants (`formal/ledger/Ledger/Confidentiality.lean`, modeling the full
     `propagate_with_policy` contract):
     - Any `Confidential` or `Unknown` dependency **forbids** `Ok(Public)` (`no_confidential_leak`,
       `no_unknown_leak`).
     - `Ok(Public)` is returned only when every dependency is confirmed `Public` and
       `Confidential` was not requested (`public_implies_all_public`, `public_implies_not_requested_confidential`).
     - When encryption is unavailable, `Ok(Confidential)` is never returned (`no_encryption_never_confidential`);
       when encryption is available with default `Public` visibility, any non-public dependency
       automatically upgrades unrequested visibility to `Ok(Confidential)` (`default_public_auto_upgrades_on_nonpublic`).
     - Tightening any dependency along `Public ≤ Unknown ≤ Confidential` is totally monotone
       under `Ok(Public) ≤ Ok(Confidential) ≤ Err(_)` (`propagateWithPolicy_monotone_total`)
       and propagates transitively across dependency graphs (`graph_confidentiality_transitive`).
2. **Purpose-Isolated Key Hierarchy (`ScopedKey`)**:
   - All symmetric subkeys are derived from a 32-byte participant master key via HKDF-SHA256
     (salt `evidence-ledger-hkdf/v1`) with domain-separated info labels:
     - `ledger/record-envelope/v1` — private record payload envelopes
     - `ledger/local-state/v1` — participant-local state encryption
     - `ledger/grant-body/v1` — project-key confidential body grants
     - `ledger/record-field/v1/<field>` — sealed record metadata fields (e.g., pins)
     - `ledger/derived/v1` (canonical JSON tuple with namespace & owner) — extension/derived isolation
   - Each `ScopedKey` binds `<scope>\0<item_context>` as AEAD additional authenticated data,
     preventing cross-purpose decryption or ciphertext transplantation.
3. **Authenticated Record Envelopes (`Envelope`)**:
   - Seals confidential record payloads with `ScopedKey::record_envelope`, binding the entire
     canonical RFC 8785 public header as AAD so tampering with `id`, `line`, `parents`,
     `dependencies`, or any public header field fails decryption.
   - `Envelope::seal_merge` derives a deterministic 24-byte nonce via HKDF-SHA256
     (`evidence-ledger-nonce/v1` over `merge-nonce/v1\0 || H(aad) || H(plaintext)`) so
     independent peers performing the same automatic merge produce identical record IDs.
4. **Confidential Body Grants (`ConfidentialGrant`, `EVGRNT01`) & Dual-Wrap DEK**:
   - Encrypted shared streams carry an 8-byte header `EVGRNT01`, an 8-byte big-endian metadata
     length (capped at 4 MiB), opaque metadata, and the body stream, encrypted with
     XChaCha20-Poly1305 STREAM LE31 using canonical JSON `["ledger-grant/v1", record_id, access]`
     as AAD.
   - Access modes:
     - `project_key`: encrypted under `ScopedKey::grant_body`.
     - `possession`: prefixed with a fresh 16-byte random salt; key derived via **Argon2id**
       (production parameters: 64 MiB memory, 3 iterations, 4 lanes, 32-byte output) from the
       framed dependency digest `SHA-256("ledger-dependency-digest/v1\0" || len(id) || id || len(bytes) || bytes ...)`.
   - `EncryptionKey::wrap` / `unwrap` support dual-wrapping a single random data encryption key
     (DEK) under both a project key and a dependency-derived key so confidential snapshots are
     encrypted once and openable by either key holders or exact dependency holders.

### Structure Without Content

Record structure—stream IDs, portable paths, branch lines, parent links, dependency IDs, and
ciphertext object addresses—remains visible so relays can synchronize, validate causal edges,
and propagate confidentiality without holding keys. Clients should choose portable paths
suitable for structural disclosure. Storage and reproduction policies for Evidence Core are
specified in [Reproduction](reproduction.md).

## Sharing Through Git and Peers

Git repositories and peer transport share the exact same immutable content-addressed layout.
When backed by the filesystem (`Ledger::at(root)` using `FsFactStorage` + `SharedObjects::at`),
a standalone Ledger owns the following layout relative to `root`:

| Relative path under `Ledger::at(root)` | Scope and contents |
|---|---|
| `records/`, `branches/` | Immutable canonical records and `BranchManifest`s (`FactStorage`) |
| `heads/` | Per-branch (`sha256(line)`), per-stream (`sha256(id)`) adopted revision pointers |
| `objects/{public,confidential}/v1/` | Shareable `EVCHNK01` manifests and chunks (`PartStorage`) |
| `local/receipts/`, `local/catalog.sqlite`, `local/journal/`, `local/lock` | Participant-local transfer receipts, rebuildable tip projection, redo/undo journal, locks |

Clients choose where to mount the Ledger and any additional client-local state (for example,
Evidence Core mounts `Ledger::at(".evidence/distributed")`, places local CAS under
`.evidence/objects/{blob,tree,sealed}/`, and keeps owner-only `0700`/`0600` keys and
`worktree.sqlite` under `.evidence/private/`).

`catalog.sqlite` (`indexed` and `tips/<line>` tables) is purely a rebuildable local projection
of immutable facts; whenever it is absent, empty, or behind `FactStorage` (`indexed != physical`,
such as after a fresh Git clone, deletion followed by writes, or `git pull`), `Ledger::records()`,
`Ledger::frontier()`, `Ledger::worktree_frontier()`, and `Ledger::indexed_count()` all
transparently fall back to scanning `FactStorage`.

## Peer transport

The transport module (`evidence_ledger::transport`) provides:

- **In-memory** (`Peer::memory`) and **arbitrary stream** (`Peer::from_stream` + `PeerServer::handle_stream`) transports for embedded runtimes, fuzzing, and deterministic simulation.
- **Local filesystem** (`Peer::local`) direct ledger transfer.
- **Loopback TCP** (`Peer::tcp`) and **mutually authenticated TLS 1.3** (`Peer::tls`, `Peer::tls_with`, `serve_with_tls`, default port 7467). Non-loopback endpoints strictly require mTLS.

For mTLS, PEM paths can be supplied programmatically via `TlsIdentity::from_paths` or loaded
from `EVIDENCE_TLS_CA`, `EVIDENCE_TLS_CERT`, and `EVIDENCE_TLS_KEY` via `TlsIdentity::from_env`
(all three must be set together). Both peers authenticate certificates against the configured
trust roots; the server computes each client's leaf certificate SHA-256 fingerprint as its
`PeerIdentity`.

`Policy` enforces transport access control and abuse limits:

- **Principal rules**: `sha256:<64 hex>` (client cert fingerprint), `loopback`, or IPv4/IPv6 CIDR.
- **Read allowlist** (`with_read_allow`): optional list of principals allowed to connect.
- **Per-branch write ACL**: exact branch name rules take precedence over wildcard `"*"` rules;
  a read-only peer (`receive = false`) rejects all writes.
- **Quotas**: per-session `push_bytes` (default 256 MiB) and persisted per-principal
  `peer_bytes` (default 4 GiB), plus a concurrent session cap (32 sessions).

Transport identity grants access to published records and reachable shared parts only;
opening confidential records or bodies still requires the corresponding content key or exact
dependency possession.

## The Object Store

The local content-addressed object store (`objects::Store`) stores files (`blob/`) and
directory Merkle trees (`tree/`) under their logical SHA-256 identities (`<2 hex>/<62 hex>`),
completely independent of records. Writes stage to `tmp/` and persist create-only so readers
never observe partial bytes and duplicate writes verify existing content.

Encrypted local objects are stored under `sealed/{blob,tree}/` addressed by ciphertext digest,
with a private plaintext-to-ciphertext lookup directory scoped to the store path. `Store`
supports independent storage-class views (`Storage::Plain` / `Storage::Encrypted`), full
integrity verification (`Store::verify`), reachability-based pruning (`Store::prune_roots`),
and client-configurable `reserved_names` (`with_reserved_names`) to block escaping,
multi-hop chained, oversized (`> 4096` bytes), or reserved-path symlinks during
materialization.

Clients compose `Ledger::verify_records`, `Store::verify`, `Store::prune_roots`, and
`SharedObjects::gc` under the exclusive `Journal::lock` (`WriteLock`) so garbage collection
never races with concurrent local authoring or incoming wire `Offer` commits (which stage
parts in an isolated overlay outside the lock and commit them under the same `WriteLock`),
refusing to delete anything when corruption is detected.

### Versioned object formats

- **Encrypted object stream (`EVOBJ001`)**: 8-byte ASCII magic `EVOBJ001`, 20-byte random
  nonce prefix, followed by XChaCha20-Poly1305 STREAM LE31 frames of 64 KiB plaintext + 16-byte
  tag with caller-supplied AAD (`blob` or `tree` in `objects::Store`; canonical grant context
  in `EVGRNT01`). The final frame carries `< 64 KiB` (empty if length is an exact multiple).
  Callers must buffer decrypted output privately until authentication and digest checks pass.
- **Sealed metadata**: 24-byte XChaCha20-Poly1305 nonce + ciphertext + 16-byte tag with AAD.
  Key IDs are `SHA-256("evidence-local-key-id/v1\0" || 32-byte key)`.
- **Chunk stream manifest (`EVCHNK01`)**: 8-byte ASCII magic `EVCHNK01`, 8-byte big-endian
  stream length, 32-byte whole-stream SHA-256 digest, and ordered 32-byte chunk SHA-256 IDs.
  Each chunk is 4 MiB (`CHUNK_SIZE`) except the final chunk (`< 4 MiB`); an empty stream has
  zero chunks. Manifests are addressed by their own SHA-256 and capped at 4 MiB.
  `ChunkReader` verifies every chunk before yielding bytes and verifies total length and
  stream digest at EOF; callers streaming from `ChunkReader` must read through EOF and discard
  any buffered output if an error is returned before EOF. `verify_available` checks all present
  parts while tolerating missing chunks in partial replicas; `verify` requires completeness.
- **Shared public directory tree (`EVPTREE1`)**: 8-byte ASCII magic `EVPTREE1`, 8-byte
  big-endian encoded tree length (capped at 64 MiB), canonical `cas-fs-tree 1` bytes, and
  ordered 32-byte child manifest IDs matching the tree entries. Maximum directory depth is
  256. Case-insensitive duplicate entry names, `\` or `:`, client `reserved_names`, and
  escaping/chained/oversized (`> 4096` bytes)/absolute symlinks are rejected. Materializing
  symlinks requires OS symlink support.

## Replaceable Ports and Quality Assurance

To keep `evidence-ledger` general-purpose, embeddable, and deterministically verifiable, all
external side effects sit behind explicit ports:

- **`FactStorage`** (`FsFactStorage`, `MemoryFactStorage`): immutable records and branch manifests.
  Implementations must satisfy create-only idempotence (duplicate writes with identical bytes
  return `Ok(false)`; differing bytes for an existing ID fail without mutating stored data),
  thread safety (`Send + Sync`), and non-destructive reads.
- **`PartStorage`** (`FsPartStorage`, `MemoryPartStorage`, `OverlayPartStorage`): chunked shared
  objects obeying the same create-only idempotence, non-destructive corruption detection, and
  `Send + Sync` contracts.
- **`Entropy`** (`OsEntropy`, `SeededEntropy`): cryptographic or seeded deterministic randomness.
- **`PeerTransport` / `PeerServer` / `Peer::from_stream` / `RangeReconciler`**: memory, local
  filesystem, TCP/mTLS, or arbitrary in-memory/faulty byte streams over a pure I/O-free
  reconciliation state machine.

The Ledger's distributed-system invariants are verified across four complementary layers:

1. **Formal Verification (Lean 4 — `formal/ledger/`)**: Machine-checked proofs verified with
   `lake build` and kernel-level `Lean.collectAxioms` / `isExtern` auditing (`AuditAxioms.lean`,
   enforced in PR CI) covering full `propagate_with_policy` confidentiality non-interference
   and transitive graph closure (`Ledger/Confidentiality.lean`), causal DAG acyclicity, head
   algorithm equivalence, post-order DFS `parent_first`, partial-replica `selectClosure`,
   `common_ancestor` direct-parent pruning, and arrival-order-invariant `BranchManifest` seed
   closure (`Ledger/DAG.lean`), full `(records, manifests)` join-semilattice SEC convergence,
   honest range reconciliation completeness, and unconditional adversarial `RangeReconciler`
   bounded termination (`adv_reconcile_never_out_of_fuel`, `adv_reconcile_terminates_bounded`
   in `Ledger/Sync.lean`), plus destructive-consumption redo multi-crash and intra-entry undo
   crash atomicity (`Ledger/Journal.lean`).
2. **Deterministic Simulation Testing (`evidence_ledger::sim`, `tests/dst.rs`)**: Seed-reproducible
   multi-node simulations with fault-injecting storage ports, wall-clock-free duplex wire streams
   with mid-stream cuts/payload bit-flips/fragmented reads, directed asymmetric network partitions,
   both `ProjectKey` and `Possession` confidential grants, targeted `Some(targets)` partial-replica
   cluster sync, server-side and client-side Byzantine attacks (including reverse-order
   `OfferBranch` and adversarial `Reply::Range` servers), filesystem `Ledger::at` + `Journal` +
   `catalog.sqlite` crash/rebuild DST, concurrent `Offer`/author/GC lock contention, ACL/quota
   isolation, hierarchical `DisjointKeys` conflict rejection, and real-path `.previous` /
   intra-entry undo crash recovery.
3. **Property-Based Testing (`tests/properties.rs`, `tests/store.rs`)**: `proptest` verification
   of `ObjectId` and `Tree` canonical bijections, RFC 8785 JCS `±(2⁵³−1)` safe-integer bounds
   (including `Envelope`), non-canonical valid-hash rejection, single-bit tamper detection,
   `Record` extension contracts (`wire`, `validate_wire`, `path_alias`, `History::open_payloads`)
   through keyless relays, `Ledger::in_memory()` vs `Ledger::at(dir)` (including
   post-`catalog.sqlite`-deletion) vs `Ledger::with_storage()` port equivalence, `RangeReconciler`
   honest/adversarial properties, `BranchManifest` arrival-order safety and transport parity,
   multi-hop symlink containment, 4 MiB / 64 KiB frame boundaries, confidentiality lattice
   properties, key-scope isolation, Dual-Wrap DEK, and Criss-Cross / 3-parent DAG SEC commutativity.
4. **Fuzzing (`fuzz/fuzz_targets/ledger_parse.rs`, `ledger_protocol.rs`)**: Continuous
   libFuzzer coverage (with corpus caching in nightly CI) of all pure-Ledger binary/JSON/policy
   parsers, AEAD-authenticated `EVGRNT01` post-decrypt grant parsing, child-seeded `EVPTREE1`
   tree/symlink traversal, structure-aware SHA-256-matched `PeerServer` sessions (including
   merges, non-`main` branches, and reverse-order `OfferBranch`), and both raw and structured
   client-side adversarial `Reply::Range` sequences.
