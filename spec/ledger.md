# The Ledger

AGENTS.md places a foundation under evidence: a data model that every record follows, which
handles only the structure of connections between records and never their meaning. This
chapter defines that foundation. It starts from what a record is, derives from content
identity the properties AGENTS.md requires of every record (immutability, history,
decentralization, atomicity, security), and ends with the two places records are kept: a Git
repository and the object store. The running example is the project of
[The Currency of Knowledge](freshness.md): the hand-written table `scores`, the total `total`
generated from it, and the hand-written report `summary`.

## Records

A **record** is one version of one evidence ID. The Core writes a record whenever something
about a pair is decided: a definition is changed, a run is adopted, a judgment is pinned,
concurrent versions are combined, a conflict is found or resolved, or an earlier version is
taken back. The kind of the record says which of these happened.

| Kind | Recorded when |
|---|---|
| `define` | the evidence file was created, edited, or removed |
| `run` | the result of a production was adopted |
| `pin` | a subject or its claims were pinned |
| `merge` | concurrent versions were combined without disagreement |
| `conflict` | concurrent versions disagree and the disagreement is kept for resolution |
| `resolve` | a conflict was resolved |
| `revert` | an earlier version was adopted again |

A record states everything another participant needs to recreate the version, except the
content itself, which it names:

```mermaid
classDiagram
    direction LR
    class Record {
        evidence ID
        kind
        branch name and line
        parents
        path of the evidence file
        full text of the definition
        dependencies as evidence IDs
        deleted, if it removes the pair
        local_only, why content stays local
        base, for merge and conflict
        conflicts, the parts that disagree
        at and author, self-reported
    }
    class Content {
        a plaintext snapshot
        or an encrypted replay object
        or the locator values of an acquisition
        and the pins, plaintext or sealed
    }
    Record "1" --> "0..*" Record : parents, same evidence ID
    Record "1" --> "0..1" Content : how it can be restored
    Record "1" ..> "0..*" Record : dependencies, by evidence ID only
```

The Core defines the record schema and validates evidence definitions, project-reserved
path names, and restoration metadata. The Ledger validates the canonical encoding,
portable relative paths, parent links within the same evidence ID, and the identities
of stored objects. It also applies the client's reserved names when handling shared
trees. The Core and the receiving participant decide which versions to adopt.

## Identity

Records and their content are identified by their content. An identity is the SHA-256 digest
of the identified bytes, written `sha256:` followed by 64 lowercase hexadecimal digits, so
anyone can compute and check it with standard tools.

The identity of a file is the digest of its bytes. The identity of a directory is the digest
of its **tree**, a canonical listing of its entries: a header line `cas-fs-tree 1`, then one
line per entry with its kind (`file`, `exec`, `link`, or `tree`), the identity of the entry,
and its name, sorted by name. A symbolic link is identified by its target text. A
subdirectory appears as a `tree` entry with its own tree identity, so the identity of a
directory is determined entirely by the identities of what it contains. A `.git` directory at
the top of a directory subject is not part of its content.

```text
data/a.txt       "hello\n"     sha256:5891b5b522d5df086d0ff0b110fbd9d21bb4fc7163af34d08286a2e846f6be03
data/sub/b.txt   "x\n"
data/sub         tree          sha256:745adce8e70ccfdf87ab9662dde344c570a2de9bdf10b97425eea8ea9345d73c
data             tree          sha256:4d2f18575444c98ce906d3b1e8597d2f05ebdf6c18815c8c7ecbf4a0998d58a4

cas-fs-tree 1
file 5891b5b522d5df086d0ff0b110fbd9d21bb4fc7163af34d08286a2e846f6be03 a.txt
tree 745adce8e70ccfdf87ab9662dde344c570a2de9bdf10b97425eea8ea9345d73c sub
```

Equal directories therefore have equal identities on every machine, and changing one file
of a large directory produces a new identity for that file and for the trees on its path,
while everything else is shared with the previous version.

The identity of a record is the digest of its compact canonical JSON encoding. Records use the JSON Canonicalization Scheme (RFC 8785), including UTF-16 property-name ordering, ECMAScript number serialization and the original array order. Integer fields are restricted to the interoperable range from −(2⁵³−1) through 2⁵³−1. Larger exact values use strings. A record whose
bytes are not exactly the canonical encoding of what they contain is rejected, even if its
digest matches, because otherwise two encodings of the same record would have different
identities. A record is at most 4 MiB.

Identity does not depend on how content is stored. Content kept for sharing is split into
parts of at most 4 MiB, listed in a manifest that also records the digest of the whole; the
identity is still the digest of the whole content. Content kept encrypted is stored under the
digest of its ciphertext, and the identity of the content it encrypts is kept in a private
index on the participant's machine. A participant can therefore reuse and verify encrypted
content by its identity without the identity of confidential content being published, since
publishing it would let anyone confirm a guess about the content.

Because the identity is the content, nobody has to trust where content came from. A record is
checked against its identity and canonical form whenever it is loaded, a shared part or
manifest whenever it is received or read, reassembled content against the digest of the
whole, and decrypted content against the identity it was stored under. Content that fails is
rejected, whether it was written locally, copied by hand, or received from a peer, and the
local store as a whole is verified by `evidence gc`. A record altered in a peer's
store makes every clone or update from that peer fail with `invalid record hash` and the
identity of the record, and nothing from it is adopted.

## Immutability

Once written, a record or an object never changes. Both are written create-only: writing a
record or object that already exists succeeds only when its bytes are identical, which
identity guarantees, and changes nothing. No operation rewrites or deletes a record, so what
an identity names never moves. This is what lets a pin name the versions it judged, and a
fixed citation name a revision, without either being invalidated by later activity.

Every change is therefore a new record. Updating, reverting, and deleting are expressed as
follows:

| What happens | What is recorded |
|---|---|
| a hand-written subject is edited and pinned | a `pin` record naming the new content |
| a production runs and its result is adopted | a `run` record naming the result |
| the evidence file is edited | a `define` record with the new definition text |
| the evidence file is removed | a `define` record marked deleted, whose parent is the last version; the subject file is left where it is |
| an earlier version is taken back | a `revert` record that repeats the content of the earlier version and whose parent is the version it replaces |
| concurrent versions meet | a `merge` or `conflict` record with all of them as parents |

`evidence revert ID` takes back the version before the current one, or, after a merge, the
base of the merge; `evidence revert ID@VERSION` takes back a named version, given by a prefix
of its identity. A deleted pair can therefore be brought back: reverting to a version before
the deletion restores its evidence file and its content, and records the revival as one more
version.

## History

History is kept per evidence ID, not for the project as a whole. A record names as its
parents the immediately preceding records of the same evidence ID; the first record of an ID
has none. The chain of parents is the history of that ID. Dependencies on other evidence IDs
are named inside the record but never as parents. Recording a new version of one pair
therefore never creates a version of another, and a participant can receive one pair's
history without receiving anyone else's.

Because the parents are part of the identified content, the identity of a record depends on
its entire history. Rewriting an old record changes its identity, which changes the identity
of every later record that names it, so tampering cannot be hidden. For the same reason the
connection to the parent is the only basis for order. The time and the author in a record are
self-reported: they are shown, but never used to decide which version came first or which of
two versions to keep. Automatically created `merge` and `conflict` records carry neither.

The **heads** of an evidence ID are its versions on a branch that no other version of that ID
on the branch descends from. When there is one head, it is the version of the ID. When there
are several, the history has forked, and the participant that sees the fork joins it with a
record that has all heads as parents. `evidence log ID` lists the versions of an ID from the
newest, and `evidence diff` compares two versions, or a version and the working files, for
both the subject and the definition.

### Branches

A new branch carries an immutable seed manifest containing its name, nonce and the
per-ID heads at creation. It transfers even when no record has been written on the branch.
Peers resolve the line from that manifest and reject ambiguous branch names.


A **branch** is a named set of histories. Every record states the branch it was recorded on,
by name and by **line**, an identifier fixed when the branch is created. The main branch is
`main` and its line is `main`; any other branch receives a line derived from its name, its
starting versions, and random bytes. Two participants who each create a branch named `draft`
therefore create two different branches, and switching to a name that belongs to more than
one line is refused rather than guessed.

A branch is created from the current state, `evidence branch NAME`, and starts from the
current version of every evidence ID; it can be created only when nothing on the current
branch is forked or in conflict. `evidence switch NAME` makes the working files show the
branch: it is refused while any working file holds an edit that has not been recorded, or
while the target branch has unresolved versions, and the evidence files of pairs that do not
exist on the target branch are removed until the participant switches back, while their
subjects stay where they are. `evidence branch -d NAME` deletes a branch from the
participant's own list; its records remain, because records are never deleted.
`evidence merge NAME` integrates another branch into the current one, evidence ID by evidence
ID, by the rules of the next section.

### Merging and Conflicts

Concurrent versions are combined against their **base**, the latest version both descend
from; when several such versions exist, the one with the smallest identity is taken, so every
participant chooses the same base. Each part of the record is decided on its own: a part changed on only one side takes
that side's value, a part changed identically on both sides takes that value, and a part
changed differently on both sides is a disagreement. Changing different things is thus never
a conflict, while no disagreement is ever settled by discarding one side.

| Both sides changed | Result |
|---|---|
| different evidence IDs | nothing to combine; each ID has one head |
| different claims, productions, or values of one definition | `merge` with a definition containing both changes |
| different lines of a plaintext text subject written by hand | `merge` whose content contains both edits |
| the same line of that subject, differently | `conflict` on `subject` |
| binary, directory, or encrypted subjects, differently | `conflict` on `subject` |
| one removed the evidence file, the other changed the pair | `conflict` on `deleted` |
| the same value of the definition, differently | `conflict` naming that value, such as `title` |

Generated results with different content are never combined line by line. The receiver can
reuse a replay result that matches the accepted input versions. When several results can be
opened, equal snapshot identities allow the same record to be selected deterministically.
Compare output identities only among candidates for the accepted method and inputs.
When independent definition edits compose a new method, its parents retain their observations.
A merged method with no applicable result needs a run. Competing adoptions for the same
method and inputs require resolution when their output identities differ. An applicable
result whose bytes are unavailable waits for restoration.

Concurrent changes to the same pin or acquisition locator produce a conflict. Independent
plaintext pins merge per claim. Plaintext subject merging is limited to 256 KiB per side and
four million comparison cells.

A **conflict** is a record like any other. It has every disagreeing version as a parent,
names its base, lists the parts that disagree, and keeps the content of the base, so the
candidates remain reachable through its parents. While an evidence ID is in conflict, its
working files keep the version they had, and everything that depends on it waits rather than
being generated from an unresolved input; `evidence update` reports the conflict and exits
with status 1. The conflict is resolved either by taking one recorded side,
`evidence resolve ID --take ours|theirs|VERSION`, or by `evidence resolve ID`, which writes
both sides into the files between conflict markers, definitions as comments and plaintext
subjects as text; the person edits them, and pinning the result records it. A pin is refused
while conflict markers remain. Either way the resolution is a `resolve` record whose parent
is the conflict, so both the disagreement and how it was settled stay in history.

The following history of `scores` is the one produced when two participants first made
compatible and then incompatible edits:

```mermaid
flowchart LR
    p0["pin · alice<br/>initial table"]
    p1["pin · alice<br/>bob,3 → bob,4"]
    p2["pin · bob<br/>adds carol,7"]
    m["merge<br/>both edits, no time or author"]
    a["pin · alice<br/>alice,5 → alice,6"]
    b["pin · bob<br/>alice,5 → alice,8"]
    c["conflict<br/>subject, base = merge"]
    r["resolve · bob<br/>alice,6"]
    p0 --> p1 --> m
    p0 --> p2 --> m
    m --> a --> c
    m --> b --> c
    c --> r
```

A conflict head is superseded when another visible head covers all its conflicting
parents and either settles the conflict or has a different set of conflicting
parents. The superseded conflict remains an immutable record. It appears in
`log --all` even if the visible branch heads have no path to it. An explicit branch
merge keeps both the incoming and current heads as parents when the incoming head
is already a descendant of the current head. If the incoming heads are already
ancestors of the current heads, there is nothing to merge.

## Participants and Synchronization

A **participant** is one copy of a project: a **worktree**, a project directory with working
files, or a **bare peer**, created with `evidence init --bare`, which holds only records and
shared content and has no working files. Each participant holds its records locally and can
record versions, update, branch, and resolve without contacting anyone.

Participants exchange records with **remotes**, named in configuration as `remote.NAME.url`.
A remote is the path of another participant's project directory, or `tls://HOST[:PORT]` for a
participant served by the daemon described in [Extensions](extensions.md), on port 7467 unless
another is given.

| Command | What it transfers |
|---|---|
| `evidence update` | fetches the current branch's records from every remote, then adopts, integrates, or waits per evidence ID; `--offline` skips the fetch, `--branch NAME` fetches another branch without applying it |
| `evidence push [REMOTE]` | sends the current branch's records and the shared objects they name; a bare peer sends all its records |
| `evidence clone REMOTE [DIR]` | creates a worktree, records the remote as `origin`, and updates it |

A transfer only adds. The receiver stores the records and objects it lacks, each verified
against its identity, and a record only after its parents; nothing on either side is
overwritten or deleted, so no transfer can destroy another participant's history. A push
reports what it sent and lists every evidence ID whose content it could not send, and why.

```mermaid
sequenceDiagram
    participant A as alice (worktree)
    participant H as hub (bare peer)
    participant B as bob (worktree)
    A->>A: pin scores (new record, new plaintext content)
    A->>H: push: offer each record, parents first
    H->>H: verify identity, canonical form, known parents of the same ID
    H->>A: ask for the object parts it lacks
    A->>H: send parts, which H verifies and stores create-only
    H-->>A: report records and parts added, content not shareable
    B->>H: update: fetch records of branch main
    H-->>B: records B lacks, which B verifies and stores parents first
    B->>B: per evidence ID: adopt, integrate, or wait
    B->>H: fetch the objects of the versions to adopt
    B->>B: restore content through the journal
```

What a received record means is decided by the receiver. A received version is adopted when
it descends from the version the receiver has, and only when the receiver's working files
still hold exactly what was last recorded there. An unrecorded local edit is never replaced:
the incoming version waits, the edit stays, and the receiver records or moves the edit first.
Versions that are concurrent with the receiver's are joined by a `merge` or `conflict` that
the receiver records itself. A receiver may further restrict a branch with
`branch.NAME.remote`, so that besides its own records only records received from that remote
can advance the branch. This is how a team treats one peer as authoritative without the
Ledger needing any consensus.

A participant need not hold everything. An update or a fetch for named targets selects those
evidence IDs and everything they depend on, transitively, and nothing else. A dry run can read incoming records into memory. It creates no receipts, locks,
transactions, objects or working files. An offline preview uses only local records. A participant holding everything can
serve as the center, typically a bare peer that every worktree pushes to and updates from, but
the center is a convenience: every record carries its own proof of identity and history, so
correctness rests on the records, not on whoever relays them.

The state that describes one worktree, which branch it is on, which version of each evidence
ID its files hold, and which records arrived from which remote, is local and never
transferred. Two participants holding the same records can therefore have different files.
Whether a received version is current is decided by the Core exactly as for a version
recorded locally, against what its method read and what its pins judged.

A targeted fetch can select an Evidence ID, a sidecar or subject path, a directory
path prefix, or an `ID#CLAIM` target. The latter includes the pair that owns the
claim. It transfers dependencies and parents as described above. A push to the
same local store is a no-op, with zero records, zero object parts, and no notices.

## Atomicity

A writer takes the exclusive project lock before recovering interrupted work. A journal unit
stages file replacements, deletions, immutable ledger records, shareable object parts and
SQLite row changes. Staged data and parent directories are synchronized before the durable
decision. Recovery can repeat file moves and index updates after an interruption.

Switch and branch merge prepare their destination paths, restorations, records and applied
heads together. Update and pin may evaluate several dependent adoptions. An operation undo
journal saves the previous files and database rows before applying each unit for the next
production to read. A single final marker accepts the complete operation. Without that
marker recovery restores the saved values in reverse order. A failed production may be
recorded as a failed attempt alongside successful independent productions. External command
side effects outside the declared adoption are controlled by that command.

Status and graph inspection use a shared project lock. While recovery is pending, status
reports the pending count and defers inspection. Dry runs take a shared read interval and
never initialize storage, create keys or run recovery. A process that reads ordinary
filesystem paths directly does not participate in the project lock. Such a process can see
provisional bytes during an update or between a crash and recovery.

## Confidentiality

Core determines whether a result may be public from its explicit policy and the storage
classes of its dependencies. An unresolved or confidential dependency prevents plaintext
publication. A private version 2 definition is sealed for the project key. Its public header
carries the evidence ID, path, branch, parents, dependency IDs and ciphertext links.

### Structure Without Content

Relays can read filenames and the dependency graph even when they cannot open a definition. Choose paths that are suitable for disclosure. Storage and recovery policy are specified in
[Obtaining and checking an adopted version](reproduction.md).

## Sharing Through Git and Peers

Git and peer transfer use the same immutable records, branch manifests and shareable chunks.
The currently adopted shareable values are indexed per evidence ID. A fresh checkout reads
these references without constructing a repository-wide lockfile.

| Location under `.evidence/` | Scope and contents |
|---|---|
| `distributed/records/`, `distributed/branches/` | Immutable versions and per-branch seed manifests |
| `distributed/heads/` | Per-branch, per-identifier pointers to the chosen immutable records |
| `objects/{plain,replay,pins}/v1/` | Shareable manifests and chunks used by Git and by peer transport |
| `private/worktree.sqlite` | Participant-local state, history and applied branch view |
| `private/`, `objects/{blob,tree,sealed}/` | Keys, private indexes and local materializations |
| `distributed/local/`, `journal/`, `lock` | Local transfer receipts, recovery data and writer lock |

Projects may track a public subject directly in Git. A record still names its immutable
snapshot so that peer transfer, partial checkouts and recovery do not depend on the
current Git working tree. Git can deduplicate identical blob bytes. With chunked large files,
tracking both the materialized file and all chunks can consume additional Git space.
Projects can track the immutable representation and ignore the generated materialization.
Git permissions govern any definition or subject deliberately committed in cleartext.

## Peer transport

The transport library provides filesystem, loopback TCP and mutually authenticated TLS
connections. Use `tls://hostname:port` for a network peer. Configure the CA bundle,
certificate chain and private key as PEM files through `EVIDENCE_TLS_CA`, `EVIDENCE_TLS_CERT`
and `EVIDENCE_TLS_KEY` on each participant. The client checks the server name and both peers
verify the other's certificate against the configured trust roots. A TLS identity grants
transport access to published records and their reachable parts. Opening a confidential
definition or subject requires the corresponding content grant.

## The Object Store

The object store holds the content of versions under their identities, and it is the only
place the Ledger keeps subject content. It knows nothing about records or evidence files.

The local store lies in `.evidence/objects/`, or wherever `store.path` places it. Plaintext
files and trees are stored at `blob/` and `tree/` followed by the first two hexadecimal
digits of their identity and the remaining 62, so that each object can be checked with
`sha256sum`. Encrypted objects are stored under `sealed/`, named by the digest of their
ciphertext. Objects are written to a temporary file and renamed into place, so no reader ever
sees a partial object, and writing an object that exists changes nothing. Shared stores keep
content as manifests and parts under `manifest/` and `chunk/`, addressed the same way, and
records lie in `.evidence/distributed/records/`.

`evidence gc` verifies and collects. It verifies the records, the local objects, and the
shared parts, and reports every object that fails. When anything fails, it removes nothing,
because a damaged store is not a basis for deciding what is unreferenced. Otherwise it removes
the local objects that nothing retained still reaches. Retained are the adopted content of
every pair, the inputs and results of runs, the versions named by pins, fixed revisions
written in definitions, the versions retained by derived records and by the local history of
runs and pins, and the private content of versions that cannot be transferred. Temporary files
left behind by an interrupted write are removed as well. Records and
shared objects are never removed, because they are what other participants and checkouts
rely on.

```text
$ evidence gc
Checked 61 record(s) and object(s). Removed 0 unreferenced snapshot(s).
```

A project can set `gc.auto` to collect as part of updating. Collection then runs after an
update at most once a day, and only once the participant holds at least 1024 records.


### Versioned object formats

The encrypted object stream starts with the eight ASCII bytes `EVOBJ001`, then
a fresh 20-byte nonce prefix. XChaCha20-Poly1305 STREAM LE31 authenticates each
64 KiB plaintext frame with a 16-byte tag and caller-supplied context as additional
authenticated data. The final frame carries less than 64 KiB, including an empty
frame when the length is an exact multiple. The counter and final flag are part
of the STREAM nonce. Applications must hold decrypted bytes privately until
authentication and digest checks finish. Small sealed metadata uses a fresh
24-byte nonce, ciphertext and a 16-byte tag, with an application-specific
authenticated context. Its key ID is SHA-256 of the domain prefix
`evidence-local-key-id/v1\0` followed by the 32-byte key. The key ID identifies
which key can open the envelope.

The local object store splits a hex address after the first two digits. Sealed
ciphertext lives under `sealed/blob/` or `sealed/tree/`, keyed by its ciphertext
digest. The private lookup maps plaintext addresses of each kind to the
ciphertext addresses and is scoped to the object-store location. The additional
authenticated data for these objects is the ASCII text `blob` or `tree`. The
plaintext digest remains the logical content ID.

A chunk manifest begins with `EVCHNK01`, an unsigned 64-bit big-endian stream
length, a 32-byte SHA-256 of the stream, and the ordered 32-byte SHA-256 addresses
of its chunks. A manifest is itself addressed by its SHA-256. Each chunk is 4 MiB
except the final one, which can be shorter. An empty stream has no chunks.
`ChunkStore::open` validates the manifest. The reader verifies each chunk before
yielding its bytes, and verifies the stream's total length and digest when it reads
through EOF. Callers that require full verification must consume it through EOF.
`verify_available` verifies present parts and accepts missing chunks in a partial
replica. It checks the full stream digest once all chunks are available. Use
`verify` when missing parts should count as failures.

Materializing a tree containing symbolic links requires a platform that supports
restoring those entries as links. Unsupported platforms report an error. Changing
a symbolic link into a file would change the tree identity.
