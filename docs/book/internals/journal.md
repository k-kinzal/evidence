# The Journal

Adopting a version almost never means writing a single file. When `evidence update`
accepts a new result for `total`, three files must change together: the subject
(`reports/total.txt`), this working copy's private execution state (which records what the
run was computed from), and the lockfile (which tells Git checkouts which snapshot is
accepted). If only some of them changed, the project would contradict itself—a lockfile
naming a snapshot the subject doesn't hold, or a subject its own state can't explain.

The *journal* prevents that. It uses the same idea as a database write-ahead log—or Git
writing a new index to `index.lock` and renaming it into place—extended across multiple
files at once.

## The Model: Stage, Commit, Apply

An adoption runs in three steps.

1. **Stage.** Evidence creates a directory under `.evidence/journal/` named after the
   operation (such as `run-FQk4RJ`) and writes the new version of each file into it,
   numbered `0`, `1`, `2`, and so on. Nothing outside the journal changes yet.
2. **Commit.** It writes `manifest.json` mapping each staged entry to its target path,
   followed by an empty `COMMITTED` marker. Writing that marker is the moment of decision.
3. **Apply.** It moves each staged entry over its target path in order, then removes the
   journal directory.

```mermaid
stateDiagram-v2
  [*] --> Staged: write entries 0, 1, 2
  Staged --> Committed: write manifest.json, then COMMITTED
  Committed --> Applied: move entries into place (the next command finishes this if interrupted)
  Applied --> [*]: remove the journal directory
  Staged --> Discarded: interrupted before the marker
  Discarded --> [*]: the next command removes the directory
```

*Figure: The life of a journal entry. Before the marker, an interrupted adoption is
discarded; after it, the adoption is completed.*

The manifest for an adoption of `total` looks like this:

```json
{"entries":[["0","/path/to/ana/reports/total.txt"],["1","/path/to/ana/.evidence/private/state/838a0297663a68beaddf632fd30d51b136dc80406cbcb274d21681d644b8d882"],["2","/path/to/ana/.evidence/evidence.lock"]]}
```

Every command that acquires the project lock for writing starts by recovering the journal:
directories with a `COMMITTED` marker are applied, and directories without one are
discarded. Read-only commands like `evidence status` don't touch the journal; they only
report what's pending.

## Interrupted After the Commit

Suppose `evidence update` is killed after committing a new `total` and moving the first
entry—the subject—into place, but before moving the remaining two files. The table now
sums to 14, and the subject already reflects that:

```console
$ cat reports/total.txt
14
$ find .evidence/journal
.evidence/journal
.evidence/journal/run-FQk4RJ
.evidence/journal/run-FQk4RJ/COMMITTED
.evidence/journal/run-FQk4RJ/1
.evidence/journal/run-FQk4RJ/manifest.json
.evidence/journal/run-FQk4RJ/2
```

Entry `0` is gone because it's already in place, while `1` and `2` (the private state and
the lockfile) are still waiting. `evidence status` reports both what it sees on disk and
the pending adoption:

```console
$ evidence status
modified total  reports/total.txt
  sum: input `scores` changed (sha256:5b3c0b9a8466 -> sha256:aff16bfa9e75)
  sum: subject differs from the adopted version sha256:aa67a169b0bb; `evidence update` replaces it
1 interrupted adoption(s) will be completed by the next update.
```

The first lines reflect the half-applied state: the subject holds the new result, while
the recorded state still points to the old one. The last line lets you know the next
update will finish applying it. In `evidence status --json`, the same count appears as
`"pending_adoptions": 1`.

The next update finishes the job before doing anything else:

```console
$ evidence update
Everything is up to date.
$ cat reports/total.txt
14
$ ls .evidence/journal
```

The production didn't run again. `evidence update` finished the already-committed
adoption and then found nothing left to do.

## Interrupted Before the Commit

Now suppose an update is killed after staging everything and writing the manifest, but
before writing the `COMMITTED` marker:

```console
$ cat reports/total.txt
14
$ find .evidence/journal
.evidence/journal
.evidence/journal/run-VK0Yeh
.evidence/journal/run-VK0Yeh/0
.evidence/journal/run-VK0Yeh/1
.evidence/journal/run-VK0Yeh/manifest.json
.evidence/journal/run-VK0Yeh/2
```

All three entries are staged, nothing has been moved, and without the marker nothing will
be applied. `evidence status` doesn't mention the journal—it just sees an ordinary stale
subject:

```console
$ evidence status
stale    total  reports/total.txt
  sum: input `scores` changed (sha256:aff16bfa9e75 -> sha256:6ed01019d38a)
```

The next update discards the uncommitted entries and runs the production from scratch:

```console
$ evidence update
changed   total/sum  subject changed sha256:238903180cc1  input `scores` changed (sha256:aff16bfa9e75 -> sha256:6ed01019d38a)
$ cat reports/total.txt
15
$ ls .evidence/journal
```

## What This Guarantees, and What It Does Not

No matter when an adoption is interrupted, once the next write command runs, the files it
covers end up either all old or all new. You never need to clean up `.evidence/journal/`
yourself—and shouldn't—because deleting a committed entry by hand would leave behind the
exact half-applied state the journal exists to prevent.

The journal covers the files Evidence writes when adopting a version: the subject, its
state, and the lockfile. `.evidence/journal/` is Git-ignored because it only holds work
in progress on this machine.
