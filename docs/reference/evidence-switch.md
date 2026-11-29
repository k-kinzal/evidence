# evidence switch

## Name

evidence-switch - Switch to a branch

## Synopsis

```text
evidence switch <BRANCH>
```

## Description

Makes `BRANCH` the current branch of this worktree and writes its current versions into
the worktree. Subsequent commands (`update`, `log`, `status`, `push`, and `merge`) then
operate on `BRANCH`.

In order, `switch`:

1. Acquires the project lock and completes any interrupted adoption.
2. Connects to every configured peer. If any peer cannot be reached, the switch fails.
3. Verifies that the worktree is clean: for every evidence ID applied in this worktree,
   the evidence file must match the applied version, and any editable subject must be
   unchanged since it was applied or pinned. Otherwise, the switch is refused with
   `record or preserve local edits in FILE`. Record the edits with
   [evidence update](evidence-update.md) (`--pin ID` for a subject), or move them aside.
4. Verifies that `BRANCH` has exactly one current version of every ID; otherwise, the
   switch is refused with `branch BRANCH has unresolved concurrent versions`.
5. Ensures that every snapshot the branch needs is available, fetching missing objects
   from peers. If an object cannot be obtained, the switch is refused with
   `run update to get objects for ID`.
6. Writes the current version of every ID on `BRANCH` into the worktree: its evidence file
   and, when the version has a snapshot, its subject.
7. Removes the evidence files of IDs that exist only on the previous branch, leaving their
   subject files in place.
8. Restores subjects from available snapshots.

Steps 3 through 5 run before anything is written, so a refused switch leaves the worktree
unchanged. Switching to the current branch does nothing.

`switch` does not fetch records. To switch to a branch that exists on a peer, fetch it
first with `evidence update --branch BRANCH`. Switching does not run productions either;
run `evidence update` afterward if any productions on the branch are due.

A subject left in place in step 7 is untracked on the new branch. Switching back to the
branch that tracks that pair is refused with
`record or preserve local edits before replacing FILE` until the subject file is moved
aside.

## Options

`BRANCH`
: The branch to switch to: `main`, a branch created locally, or a branch known from
  fetched records.

See [Global Options](setup.md#global-options).

## Configuration

`remote.NAME.url`
: The peers contacted for missing objects.

`branch.NAME.remote`
: Which received versions count as current on the target branch.

## Output

`Switched to BRANCH.` With `--json`, nothing is printed on success.

## Exit Status

`0` on success or when `BRANCH` is already the current branch. `2` if the branch does not
exist, the switch is refused, a peer cannot be reached, or the project is a bare peer.

## Examples

Work on a proposal, then return to `main`. The subject changes with the branch.

```console
$ evidence branch proposal
$ evidence switch proposal
Switched to proposal.
$ printf 'Ship in June.\n' > notes.txt
$ evidence update --pin notes
Pinned notes  0 claim(s)
$ evidence switch main
Switched to main.
$ cat notes.txt
Ship in May.
```

Unrecorded edits block the switch and leave the worktree unchanged.

```console
$ printf 'Ship in June.\n' > notes.txt
$ evidence switch main
error: record or preserve local edits in notes.txt.evid
```

Review a branch that another peer pushed by fetching it and then switching to it.

```console
$ evidence update --branch proposal
Received 1 record(s).
$ cat notes.txt
Ship in May.
$ evidence switch proposal
Switched to proposal.
$ cat notes.txt
Ship in June.
```

A pair that exists only on `draft` disappears from the worktree on `main`, but its subject
remains on disk and must be moved aside before switching back.

```console
$ evidence switch main
Switched to main.
$ ls
extra.txt
notes.txt
notes.txt.evid
$ evidence switch draft
error: record or preserve local edits before replacing extra.txt.evid
$ mv extra.txt ../extra.moved
$ evidence switch draft
Switched to draft.
$ ls
extra.txt
extra.txt.evid
notes.txt
notes.txt.evid
```

A bare peer has no worktree.

```console
$ evidence switch main
error: this operation requires a worktree
```

## See Also

[evidence branch](evidence-branch.md), [evidence merge](evidence-merge.md),
[evidence update](evidence-update.md),
[Basic Branching and Merging](../book/branching/basic-branching-and-merging.md),
[Branch Management](../book/branching/branch-management.md)
