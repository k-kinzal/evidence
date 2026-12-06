# The Ledger

If you know Git's object model, much of the ledger will feel familiar: content-addressed,
immutable, and linked by hashes. The differences matter just as much as the similarities,
so this section walks through each property of the model and what it means in practice.

## Records Are Identified by Their Content

A record's ID is the SHA-256 of its bytes. The same content produces the same ID in every
project on every machine; different content produces a different ID. You can check an ID
with any standard tool:

```console
$ shasum -a 256 .evidence/distributed/records/19/3530127eae1dca7c4c694292e1cd841569c99e7e6226b283708b291485b301
193530127eae1dca7c4c694292e1cd841569c99e7e6226b283708b291485b301  .evidence/distributed/records/19/3530127eae1dca7c4c694292e1cd841569c99e7e6226b283708b291485b301
```

Snapshots follow the same rule. A file's snapshot ID is the SHA-256 of its bytes; a
directory's ID is computed from the names and IDs of its entries, so two identical
directories get the same ID. How a snapshot is stored—whole, chunked, or encrypted—doesn't
change its ID.

In practice, that means you never have to trust the peer that sent a record or the network
it traveled across. Evidence recomputes IDs on every read, so an altered record no longer
matches its filename. Here, changing one word in a `scores` record by hand causes commands
that load it to fail:

```console
$ evidence log scores
error: invalid record hash sha256:5bd0d18bbf350c7b0ea3a2745a21c0b6463d77dcc1410730031a9612cfcad73c
$ evidence status
error: invalid record hash sha256:5bd0d18bbf350c7b0ea3a2745a21c0b6463d77dcc1410730031a9612cfcad73c
```

Every command that loads the tampered record refuses to continue.

## Records Never Change

Once written, a record is never modified. Evidence writes records with a create-only
operation: if a file with that name already exists, it must hold the exact same bytes.
Every change is represented by adding new records:

- A new version of a subject or its definition is a new record.
- `evidence revert` records an earlier version again as a new `revert` record.
- Deleting an evidence file records a new version marked as deleted.
- A merge or conflict resolution is a new record as well.

This immutability is what makes the rest of Evidence dependable. A pin names the snapshot
it was made against, and a claim names the version of its source; because the content
behind an ID never changes, what they point to never shifts either.

It's also why there's no equivalent of a force push. A transfer only copies records the
other side doesn't have yet, so it can never overwrite existing ones.

## History Belongs to Each Evidence ID

This is the biggest difference from Git. In Git, a commit captures the whole repository
and a branch points to one commit. Evidence has no project-wide snapshot. Instead, each
evidence ID has its own history, and every record names the previous record *of the same
ID* as its parent.

```mermaid
flowchart RL
  t2["total: run"] --> t1["total: define"]
  s1["scores: pin"]
  b2["bands: run"] --> b1["bands: define"]
  sal["salaries: pin"]
  bud["budget: pin"]
```

*Figure: Separate histories in one project. Each chain belongs to one evidence ID;
dependencies between IDs, such as `total` reading `scores`, are named inside records, not
drawn as parents.*

As a result, updating one table doesn't create a new version of anything else, and a peer
can send you the latest `scores` without touching `summary`.

Because each record includes its parent's ID in the bytes that are hashed, rewriting an
old record changes the ID of every record after it. You can't quietly rewrite history.

The time and author in a record are self-reported. Evidence displays them but never
relies on them: the only basis for order is the link to the parent.

## Histories Fork and Join

When two projects record different versions of the same ID from the same parent, the
history forks. That's normal, not an error. Whoever updates next joins the fork with a
two-parent record: a `merge` when the versions can be combined, or a `conflict` when they
can't. A conflict isn't a failure to record—it's a record of what couldn't be decided
automatically, and its resolution is yet another record. Nothing is discarded.
[Contributing to a Project](../distributed/contributing.md) walks through both.

## Transfers Only Add

Each project keeps its own records and creates new versions independently, without
coordinating with anyone. A push or fetch copies only the records the other side lacks
along with the objects they need; it never overwrites or deletes anything.

A project doesn't need every record, either. A targeted update fetches only the selected
IDs and their dependencies.

Some content can't be transferred at all, such as an encrypted subject with no shared
copy. Its record still travels so peers know the version exists and what it depends on,
and the record explains why its content can't be restored:

```json
{
    "version": 1,
    "id": "salaries",
    "line": "main",
    "branch": "main",
    "parents": [],
    "kind": "pin",
    "at": "2026-11-28T07:08:09.900849Z",
    "path": "notes/salaries.md.evid",
    "definition": "\"$schema\" = \"https://evidence-cli.github.io/schemas/v1/evid.schema.json\"\nid = \"salaries\"\n",
    "dependencies": [],
    "local_only": "the private editable subject has no replay inputs"
}
```

## The Receiver Decides

Nothing a peer sends advances your history on its own. Evidence applies a fetched version
when it descends from your current one; concurrent versions are joined by a merge or
conflict record that your own project writes. Two settings narrow this further:
`branch.<name>.remote` restricts a branch so only one remote can advance it, and a
daemon's `[extensions.daemon.write]` decides whose records a shared peer accepts. Both are covered
in [Maintaining a Project](../distributed/maintaining.md).

Because each receiver makes that decision locally, the ledger needs no consensus protocol.
A team can still agree on a main line by convention—everyone tracks the same upstream—but
correctness rests on the records themselves, not on the peer hosting them.

## Adoption Is Atomic

Adopting a version usually means changing several files together: a subject, its evidence
file, the selected Ledger head, and private state. Evidence stages them and commits them as a single
unit, so a crash leaves either all of them updated or none.
[The Journal](journal.md) explains how.

## Structure Is Public, Content Can Be Confidential

A record's structure always travels openly: its ID, its parents, the evidence file's text,
and the IDs it depends on. Snapshot content, however, can stay encrypted. Confidentiality
follows the dependency graph, so knowledge derived from confidential content remains
confidential. [Snapshot Encryption](encryption.md) explains the rules.
