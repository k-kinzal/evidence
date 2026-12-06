# Viewing the History

Your project has been recording versions since the first pin. In this section, you'll look
back at them: which versions exist, what changed in each, and how two versions differ.

## One History per Piece of Knowledge

In Git, history belongs to the repository: a commit records the whole tree, and `git log`
walks a chain of those snapshots. Evidence has no project-wide commit. Each ID has a history
of its own—a chain of records where each record points to its parent.

```mermaid
flowchart RL
    s5["sha256:3dc24f610960<br/>pin: bob,12"] --> s4["sha256:26b8937a4cbb<br/>pin: dave,4 added"]
    s4 --> s3["sha256:58c5d59c9905<br/>pin: alice,9"]
    s3 --> s2["sha256:ab2f8758bc56<br/>pin: carol,7"]
    s2 --> s1["sha256:71f3ddfdb840<br/>pin: first version"]
    t3["total<br/>run: 32"] --> t2["total<br/>run: …"] --> t1["total<br/>define"]
```

*Figure: `scores` and `total` each have their own chain of records. Arrows point from a
record to its parent.*

Because histories are separate, someone can send you a new version of one table without
touching anything else, and two people can record versions of different knowledge without
ever conflicting.

A record is identified by the SHA-256 hash of its content, which includes its parent. That
means no record can be altered without changing the identifier of every record after it.
There's nothing to amend or rewrite: Evidence only ever adds records.

## Listing Versions

`evidence log ID` lists the versions of one piece of knowledge, newest first. Here's the
score table after everything you did in the previous sections:

```console
$ evidence log scores
sha256:3dc24f610960 pin  2026-11-28T07:20:42.57927Z    subject  sha256:26b8937a4cbb
sha256:26b8937a4cbb pin  2026-11-28T07:20:33.424998Z    subject  sha256:58c5d59c9905
sha256:58c5d59c9905 pin  2026-11-28T07:20:25.665822Z    subject  sha256:ab2f8758bc56
sha256:ab2f8758bc56 pin  2026-11-28T07:20:23.531993Z    subject  sha256:71f3ddfdb840
sha256:71f3ddfdb840 pin  2026-11-28T07:20:20.410325Z    +id +storage.encryption +title +version subject
```

Each line has six columns:

1. **The version**, the record's identifier, shortened to twelve hex digits in terminal
   output.
2. **The kind of record.** `pin` records a version you pinned; you'll meet the other kinds
   shortly.
3. **The time** the record was created, in UTC.
4. **The author**, which is empty here. Evidence records the `user.name` setting, so once
   you configure it as described in [First-Time Setup](../getting-started/first-time-setup.md),
   your name appears in this column.
5. **What changed** compared with the parent. A `+` marks a field of the evidence file that
   was added, `-` one that was removed, and `~` one that changed. `subject` indicates that
   the subject's content changed.
6. **The parent**, or two parents for a merge. The first version has none.

Every pin of `scores` changed only the subject—the evidence file hasn't changed since the
first pin, when all of its fields were added.

A produced pair's history looks different:

```console
$ evidence log total
sha256:8c806bedaedc run  2026-11-28T07:20:43.774027Z    subject  sha256:7cc74bde99ef
sha256:7cc74bde99ef run  2026-11-28T07:20:33.844567Z    subject  sha256:c58c08995848
sha256:c58c08995848 run  2026-11-28T07:20:26.528761Z    subject  sha256:878a7d965c5c
sha256:878a7d965c5c run  2026-11-28T07:20:22.930302Z    subject  sha256:2bf4f29e73cc
sha256:2bf4f29e73cc run  2026-11-28T07:20:21.979014Z    subject  sha256:c0f9ed56cdc1
sha256:c0f9ed56cdc1 define  2026-11-28T07:20:21.979014Z    +id +productions.sum.inputs.scores +productions.sum.name +productions.sum.run +productions.sum.stdout +productions.sum.writes +version
```

There's one `define` record for the evidence file, plus a `run` record for each adopted
result. Not every update creates a record: runs that produced an unchanged result, such as
the forced and requested runs at the end of
[Recording Knowledge](recording-knowledge.md), added nothing to the history.

The summary's history shows claims:

```console
$ evidence log summary
sha256:9c103c63f921 pin  2026-11-28T07:20:52.42044Z    ~claims.leader.select.heading subject pin:leader pin:total  sha256:719eae45e593
sha256:719eae45e593 pin  2026-11-28T07:20:49.709494Z    ~claims.leader.evidence ~claims.leader.note subject pin:leader pin:total  sha256:89f859f54408
sha256:89f859f54408 pin  2026-11-28T07:20:40.903529Z    +claims.leader.evidence +claims.leader.id +claims.leader.note +claims.leader.select.heading +claims.total.evidence +claims.total.id +claims.total.select.heading +id +version subject pin:leader pin:total
```

`pin:leader` and `pin:total` show that those claims were pinned in that version. The field
changes trace the story from the previous section: first the whole file, then the updated
reference and note for `leader`, and finally its renamed heading.

You'll meet the other record kinds later in the book:

| Kind | Written when |
|---|---|
| `define` | An evidence file is added, changed, or removed |
| `run` | `evidence update` adopts a new result of a production |
| `pin` | You pin an editable subject or its claims |
| `merge` | Two lines of work are combined automatically ([Branching](../branching/index.md)) |
| `conflict` | Two lines of work could not be combined ([Resolving Conflicts](../branching/resolving-conflicts.md)) |
| `resolve` | You resolve a conflict |
| `revert` | You go back to an earlier version ([Undoing Things](undoing.md)) |

`evidence log` shows the history on your current branch. Pass `--branch NAME` to view
another branch, or `--all` to view every branch—both come up in
[Branching](../branching/index.md).

### Full Identifiers

Commands that accept a version take any unambiguous prefix of its identifier, such as the
twelve hex digits in the output. To see full identifiers and everything else in a record,
use `--json`. Here's the newest version of `scores`, trimmed:

```console
$ evidence log scores --json
{
  "log": [
    {
      "changes": [
        "subject"
      ],
      "record": {
        "at": "2026-11-28T07:20:42.57927Z",
        "branch": "main",
        "definition": "version = 1\nid = \"scores\"\ntitle = \"Team scores\"\n\n[storage]\nencryption = false\n",
        "dependencies": [],
        "id": "scores",
        "kind": "pin",
        …
        "parents": [
          "sha256:26b8937a4cbb067e51b9754aeaf4921a1522d1ef78a0812cd69bf959547f4791"
        ],
        "path": "data/scores.csv.evid",
        "version": 1
      },
      "version": "sha256:3dc24f6109602f9534c7b3522a8c67787c618cd5d268088c2b76b2ebf916b651"
    },
    …
  ],
  "version": 1
}
```

The record holds the full text of the evidence file (`definition`), the IDs it depends on,
and its parents. That's what lets Evidence restore, compare, and share any version.

## Comparing Versions

`evidence diff` compares versions of one piece of knowledge. It has three forms:

| Command | Compares |
|---|---|
| `evidence diff ID` | The current version with your files as they are now |
| `evidence diff ID@VERSION` | That version with the current version |
| `evidence diff ID@A ID@B` | Two versions |

The first form is the one to reach for before pinning—it shows edits you haven't recorded
yet. Suppose you change Dave's score without pinning it:

```console
$ evidence diff scores
--- a/data/scores.csv.evid
+++ b/data/scores.csv.evid
@@ -4,1 +4,1 @@
-dave,4
+dave,6
```

When there are no unrecorded changes, `evidence diff scores` prints nothing.

To see what changed since an older version, pass its identifier:

```console
$ evidence diff scores@26b8937a4cbb
--- a/data/scores.csv.evid
+++ b/data/scores.csv.evid
@@ -2,1 +2,1 @@
-bob,5
+bob,12
```

To compare two historical versions with each other, pass both. Here's the version where
Carol's 7 was pinned compared with the one where Alice's 9 was pinned:

```console
$ evidence diff scores@ab2f8758bc56 scores@58c5d59c9905
--- a/data/scores.csv.evid
+++ b/data/scores.csv.evid
@@ -1,1 +1,1 @@
-alice,3
+alice,9
```

Produced knowledge works the same way. Here's the total of 15 compared with the current one:

```console
$ evidence diff total@878a7d965c5c
--- a/reports/total.txt.evid
+++ b/reports/total.txt.evid
@@ -1,1 +1,1 @@
-15
+32
```

### Definitions, Subjects, and Pins

A version is more than its subject, and `evidence diff` shows every part of it. Compare the
first two versions of the summary:

```console
$ evidence diff summary@89f859f54408 summary@719eae45e593
~claims.leader.evidence
    - ["top", { ref = "scores", select = { lines = 1 } }]
    + ["top", { ref = "scores", select = { lines = 2 } }]
~claims.leader.note
    - "Line 1 of the scores is Alice's row."
    + "Line 2 of the scores is Bob's row."
--- a/reports/summary.md.evid
+++ b/reports/summary.md.evid
@@ -7,1 +7,1 @@
-The team scored 25 points.
+The team scored 32 points.
@@ -11,1 +11,1 @@
-Alice scored the most points, 9.
+Bob scored the most points, 12.
total selection changed
leader selection changed
pin:leader
pin:total
```

The output has four parts:

- **The definition.** Each changed field of the evidence file, with its old (`-`) and new
  (`+`) values.
- **The subject**, shown as a line diff.
- **Selections.** For each claim, whether the text it covers changed.
- **Pins.** The claims whose pins differ.

You can also request a single part: `--definition` shows only the fields, `--subject` shows
the subject and selections, and `--stat` lists only the names of what changed:

```console
$ evidence diff summary@89f859f54408 --stat
~claims.leader.evidence
~claims.leader.note
~claims.leader.select.heading
subject
pin:leader
pin:total
```

Now that you know how to inspect history, you'll learn how to use it to undo changes.
