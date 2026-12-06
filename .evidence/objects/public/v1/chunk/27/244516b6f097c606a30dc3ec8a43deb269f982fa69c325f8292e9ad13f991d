# Records

A *record* is an immutable version of a single evidence ID. Every pin, adopted production
result, merge, conflict, and resolution is stored as a record. This section examines the
records in the running project, shows how they link into histories, and explains how a
working copy tracks which record it has applied.

## The Model: A Version Is a Small Signed-by-Hash Document

If you know Git, think of a record as a commit for a single evidence ID. It names its
parents, records what kind of change occurred, and includes enough metadata for another
project to restore the version: the evidence file's text, the IDs it depends on, and
where to find the subject's bytes. It doesn't contain the bytes themselves—those live in
[objects](objects.md) referenced by the record.

```mermaid
flowchart RL
  run["total: run<br>lock → manifest 07270c…"] -- "parent" --> def["total: define"]
  run -. "dependency" .-> scores["scores: pin"]
```

*Figure: The two records of `total`. The parent link stays within one ID; dependencies
name other IDs.*

## Looking at a Record

The record address is the SHA-256 of its RFC 8785 canonical JSON bytes. The first two hex digits form the subdirectory under `.evidence/distributed/records/`. Use `evidence log ID` to inspect the revisions that belong to a subject.

| Field | Meaning |
| --- | --- |
| `version`, `id`, `path` | The wire version (1), evidence ID and project-relative definition path |
| `branch`, `line`, `parents` | The branch name, immutable branch line and causal predecessors |
| `kind`, `at`, `author` | The adoption decision and any self-reported attribution |
| `definition`, `envelope` | The public definition text or its authenticated encrypted payload |
| `dependencies` | Identifiers used by this revision |
| `adoption`, `attachments` | The selected result, recovery grant, pins, and namespaced public attachments |
| `deleted`, `base`, `conflicts`, `needs_run` | Deletion, merge base, unresolved fields and outstanding execution |

A shared branch head references the selected record. A different branch or participant may select another revision from the same history.

## Kinds of Records

| Kind | Recorded when |
|------|---------------|
| `define` | An evidence file is created, changed, or removed |
| `run` | A production's result is adopted |
| `pin` | A written subject or its claims are pinned with `evidence update --pin` |
| `merge` | Concurrent versions, or a branch, are combined |
| `conflict` | Concurrent versions cannot be combined automatically |
| `resolve` | A conflict is resolved |
| `revert` | An earlier version is recorded again |

`evidence log` prints one line per record: short ID, kind, time, what changed, and the
parents.

```console
$ evidence log total
sha256:a9ed3c100080 run  2026-11-28T07:08:08.513759Z    subject  sha256:7f1a214f4353
sha256:7f1a214f4353 define  2026-11-28T07:08:08.111097Z    +id +productions.sum.inputs.scores +productions.sum.name +productions.sum.run +productions.sum.stdout +productions.sum.writes +version
```

The `define` line lists the keys added to the evidence file, while the `run` line reports
that only the subject changed. Editable subjects have no separate `define` record; their
first `pin` carries the definition.

## Histories with Several Parents

The first record of an ID has no parents, and most later records have one. Records that
integrate concurrent work have two. These come from the team project in
[Contributing to a Project](../distributed/contributing.md):

```console
$ evidence log scores
sha256:de12186303ad resolve  2026-11-28T07:06:39.740828Z    subject  sha256:4907ae12959b
sha256:4907ae12959b conflict      subject  sha256:a9f61dd6a42a sha256:ce58701788a2
sha256:ce58701788a2 pin  2026-11-28T07:06:38.705636Z    subject  sha256:338d9d2585ab
sha256:a9f61dd6a42a pin  2026-11-28T07:06:38.456525Z    subject  sha256:338d9d2585ab
sha256:338d9d2585ab merge      subject  sha256:40babdbe9756 sha256:a10cbe51354d
sha256:a10cbe51354d pin  2026-11-28T07:06:36.354771Z    subject  sha256:9339f07b3498
sha256:40babdbe9756 pin  2026-11-28T07:06:36.002012Z    subject  sha256:9339f07b3498
sha256:9339f07b3498 pin  2026-11-28T07:06:35.160243Z    +id +storage.encryption +title +version subject
```

```mermaid
flowchart RL
  res["resolve de1218"] --> con["conflict 4907ae"]
  con --> p3["pin a9f61d"]
  con --> p4["pin ce5870"]
  p3 --> mer["merge 338d9d"]
  p4 --> mer
  mer --> p1["pin 40babd"]
  mer --> p2["pin a10cbe"]
  p1 --> root["pin 9339f0"]
  p2 --> root
```

*Figure: The history of `scores`: two forks, one joined by a merge, one by a conflict and
its resolution.*

Every parent must be a record of the same ID that is already present; a record with a
missing or foreign parent is rejected.

## What Each Working Copy Keeps for Itself

`.evidence/private/worktree.sqlite` records the applied revision, branch selection, execution state and local history. Under `.evidence/distributed/local/`, the catalog indexes revision tips and source receipts identify the records received from an upstream. These local rows can differ between two participants holding the same portable history.

## Tampering

Any record whose bytes don't match its filename is rejected by every command that loads it
(see [The Ledger](ledger.md#records-are-identified-by-their-content) for the error). The
same check applies to records arriving from a peer, so a damaged or altered record can
never enter your history.
