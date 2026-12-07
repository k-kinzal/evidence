# The Daemon

Participants synchronize by transferring records, and [The Ledger](../ledger.md#participants-and-synchronization)
defines what a transfer is. A transfer between worktrees or through a bare peer needs a shared
file system. `evidence daemon` serves the Ledger of one project over TCP instead, so that a
peer can be reached by address. It is an Extension because serving is not needed to record or
update knowledge: every participant can do both without ever reaching another.

## What the Daemon Serves

The daemon serves the project that contains its directory, a worktree or a bare peer, on the
address given by `--listen`, `127.0.0.1:7467` by default. Peers name it as a remote
`tls://HOST:PORT`, where the port defaults to 7467. It serves only the Ledger: the records of
the project and the objects in its store. It never reads or changes working files, runs
commands, merges, or resolves conflicts, because AGENTS.md leaves what to accept and how to
advance history to each receiving side. A daemon is not an authority; it is a place where
records can be fetched and, if so configured, left.

## Fetching Records

A fetch asks for the records of one branch, optionally limited to some evidence IDs together
with everything they depend on, and always closed under their ancestors, so that every record
received has its history. Rather than send the whole set, the two sides compare **ranges** of
record IDs by fingerprint. A range is the set of IDs with a given hexadecimal prefix, and its
fingerprint is a hash of its sorted IDs. Where the counts and fingerprints agree, the range is
already held; where they differ, a range of at most 64 IDs is listed and a larger one is split
into its sixteen subranges. Only the records found missing are transferred, and the content
they need is then fetched object by object. Since records and objects are identified by their
content, the receiver checks each against its ID and the received graph against itself, and
trusts neither the daemon nor the path the bytes took.

```mermaid
sequenceDiagram
    participant C as participant
    participant D as daemon
    D->>C: ready
    C->>D: scope: branch main, targets
    D->>C: ready
    loop until every range agrees or is listed
        C->>D: range with prefix p
        D->>C: count and fingerprint, and the IDs if at most 64
        Note over C: equal: already held<br/>listed: note the unknown IDs<br/>otherwise: split into p0 … pf
    end
    C->>D: record ID, for each unknown ID
    D->>C: the record
    C->>D: object key, for each object a record needs
    D->>C: the object, or missing
    Note over C: verifies IDs and the graph,<br/>then decides what to adopt
```

## Pushing Records

A daemon receives records only when its configuration says so, and only from the addresses it
names for a branch. The `[extensions.daemon]` table of the project's configuration is read once, when the
daemon starts:

```toml
[extensions.daemon]
receive = true
[extensions.daemon.write]
main = ["127.0.0.0/8"]       # addresses or networks that may push to branch main
"*" = ["192.0.2.10"]         # the fallback for every other branch
```

An offered record passes the checks in this order. A failed check ends the push with an error,
except that a record the daemon already holds is merely acknowledged:

```mermaid
flowchart TD
    offer(["a record is offered"]) --> receive{"receiving enabled?"}
    receive -- no --> ro["refused: the daemon is read-only"]
    receive -- yes --> known{"record already held?"}
    known -- no --> fetch["the record is sent and checked against its ID"]
    known -- yes --> branch
    fetch --> branch{"the sender's address may write<br/>to the record's branch?"}
    branch -- "no, record already held" --> noop["accepted, nothing added"]
    branch -- "no, record new" --> denied["refused: push to the branch is denied"]
    branch -- yes --> edges{"parents held and of the same ID,<br/>merge ancestor valid?"}
    edges -- no --> invalid["refused: invalid record"]
    edges -- yes --> objects["the objects it lacks are requested"]
    objects --> stored["record stored; reports whether it was new<br/>and whether its content is complete"]
```

The order is chosen so that the cheaper and more fundamental question is always asked first.
A daemon that does not receive reads nothing that is offered. The branch can be checked only once the record,
which names it, has been read. No content is requested for a record that may not be written or
whose place in history is invalid. A record is accepted even when the sender does not have all
of its content, because the Ledger transfers the existence and structure of a record
whose content cannot be transferred, and the record says that its content is incomplete. Like
every transfer, a push only adds. It never replaces or removes a record, so no push can rewrite
the history the daemon holds.

## Resource Limits

A daemon that others can reach must not be exhausted by them. Its limits:

| Limit | Value |
|---|---|
| sessions served at once | 32; further connections are closed |
| an idle connection | closed after 30 seconds without reading or writing |
| one message | 16 MiB; one record 4 MiB |
| everything one push session may send | `push_bytes`, 256 MiB by default |
| everything one address may ever send | `peer_bytes`, 4 GiB by default, counted across restarts |

The daemon exits with status 1 when it cannot start, for example because its directory does
not exist or its address is in use.

## Transport Authentication

A listener outside loopback requires a TLS identity. Both participants verify the peer's
certificate chain against their configured CA using TLS 1.3. Clients also verify the
server name. Each process reads its CA, certificate chain and private key from the PEM
files named by `EVIDENCE_TLS_CA`, `EVIDENCE_TLS_CERT` and `EVIDENCE_TLS_KEY`.
Use `tls://HOST[:PORT]` for such connections. A loopback listener without a TLS identity
accepts local clients using `tcp://127.0.0.1[:PORT]`.

An admitted client can fetch record headers and shared objects. Visibility policies and
dual-wrapped DEK replay keys govern access to confidential payloads. Pushes also require the
daemon's receive setting and an address rule for the offered branch.
