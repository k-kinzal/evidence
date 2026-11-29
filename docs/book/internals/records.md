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

Records live under `.evidence/distributed/records/`, named by their ID and fanned out into
subdirectories by their first two hex digits. On disk, they're compact JSON in a canonical
format with no extra whitespace, and the ID is computed from those exact bytes:

```console
$ head -c 300 .evidence/distributed/records/10/7d6cb7b3f9f517140a34f850da0519073b9f650de2785acc54ae26a7be43be
{"version":1,"id":"bands","line":"main","branch":"main","parents":[],"kind":"define","at":"2026-11-28T07:08:09.900849Z","path":"reports/bands.txt.evid","definition":"version = 1\nid = \"bands\"\n\n[[productions]]\nname = \"count\"\nwrites = [\"subject\"]\ninputs = [\"salaries\"]\nrun = [\"sh\", \"-c
$ shasum -a 256 .evidence/distributed/records/10/7d6cb7b3f9f517140a34f850da0519073b9f650de2785acc54ae26a7be43be
107d6cb7b3f9f517140a34f850da0519073b9f650de2785acc54ae26a7be43be  .evidence/distributed/records/10/7d6cb7b3f9f517140a34f850da0519073b9f650de2785acc54ae26a7be43be
```

Formatted for readability, here's the record written when `evidence update` adopted
`total`:

```json
{
    "version": 1,
    "id": "total",
    "line": "main",
    "branch": "main",
    "parents": [
        "sha256:7f1a214f435336858d367116dcaa302e4d67a8dc84912c028466379700548fe2"
    ],
    "kind": "run",
    "at": "2026-11-28T07:08:08.513759Z",
    "path": "reports/total.txt.evid",
    "definition": "version = 1\nid = \"total\"\n\n[[productions]]\nname = \"sum\"\nwrites = [\"subject\"]\ninputs = [\"scores\"]\nstdout = true\nrun = [\"awk\", \"-F,\", \"{{ s += $2 }} END {{ print s }}\", \"{input.scores}\"]\n",
    "dependencies": [
        "scores"
    ],
    "lock": {
        "plain": {
            "object": "sha256:07270c4c608d1dda0936e21b840b345bdd5c35052a9591580e45160d9783c20b",
            "definition": "sha256:fad41e835a25cb05965449d793f02dddbe5b68d961fa3fc9e7dfadf5dd666f69"
        }
    }
}
```

Reading top to bottom, the record belongs to `total` on `main`, and its parent is
`7f1a214f…`—the `define` record written when the evidence file was first seen. Its `kind`
is `run` because a production produced it, and it embeds the full text of the evidence
file so a peer can recreate `reports/total.txt.evid` from the record alone. `dependencies`
lists `scores` as its input, and `lock.plain` matches the lockfile entry: the output
manifest (`07270c…`) and the hash of the evidence file it was accepted with.

The full set of record fields:

| Field | Meaning |
|-------|---------|
| `version` | Record format version, currently `1` |
| `id` | The evidence ID |
| `branch` | The branch name |
| `line` | An immutable identifier of the branch; `main` for the main branch |
| `parents` | IDs of direct predecessors (all records of the same evidence ID) |
| `kind` | Why the version was recorded (see below) |
| `at`, `author` | Self-reported time and author (`user.name`, when set) |
| `path` | Path of the evidence file in the project |
| `definition` | The evidence file's text |
| `dependencies` | Evidence IDs used by this version's productions, claims, or list parent |
| `lock` | How a peer can restore the subject: `plain`, `replay`, `pins`, or `acquisition` locator values |
| `local_only` | Why a peer cannot restore the subject, if it cannot |
| `deleted` | `true` when this version removes the evidence file |
| `base` | The last common version for a merge or conflict, when one exists |
| `conflicts` | Entries that could not be combined in a conflict |

A record is at most 4 MiB.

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

Records are shared, but which record a working copy has applied is local. That state lives
in `.evidence/distributed/local/`, which is Git-ignored and never sent to peers:

- `view.json` tracks the current branch and which record is applied to the working files
  for each evidence ID.
- `receipts/` tracks which records arrived from which remote, using `_authored` for
  records created in this working copy. This is what `branch.<name>.remote` checks: only
  authored records and records with a receipt from the upstream remote can advance the
  branch.

Because this state is local, two clones holding the exact same records can have different
files on disk—one might be on another branch or simply haven't updated yet.

## Tampering

Any record whose bytes don't match its filename is rejected by every command that loads it
(see [The Ledger](ledger.md#records-are-identified-by-their-content) for the error). The
same check applies to records arriving from a peer, so a damaged or altered record can
never enter your history.
