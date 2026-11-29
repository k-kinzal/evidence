# evidence branch

## Name

evidence-branch - List branches, create one, or delete a local branch

## Synopsis

```text
evidence branch
evidence branch <NAME>
evidence branch (-d | --delete) <NAME>
```

## Description

A branch is a named line of records. Every version in the ledger belongs to exactly one
branch, and each branch maintains its own current version of every evidence ID. Every
project starts on `main`. Work recorded on a branch does not affect the current versions
of other branches until it is merged with [evidence merge](evidence-merge.md).

Internally, a branch is identified by an immutable line identifier rather than by its name
alone. `main` is the same line in every project. A branch created with
`evidence branch NAME` receives a new random identifier, so two peers that each create a
branch named `draft` create two distinct lines.

**Listing.** Without arguments, `branch` prints the branches known to this worktree in
sorted order, marking the current branch with `*`. Known branches include `main`, branches
created locally, and branches named by fetched records, excluding branches deleted locally.
Listing works in a bare peer.

**Creating.** `branch NAME` first records changed evidence files on the current branch,
just as [evidence update](evidence-update.md) does, and then creates `NAME` starting from
the current version of every evidence ID on the current branch. It does not switch to the
new branch; use [evidence switch](evidence-switch.md) to switch. Creation is refused when
`NAME` is invalid, when a branch of that name is already known, or when the current branch
has an ID with unresolved concurrent versions. A branch name follows the rules for
evidence IDs and may be at most 128 characters long.

**Deleting.** `branch --delete NAME` hides the branch in this worktree. Its records are
preserved, and peers are not affected. `main` and the current branch cannot be deleted. A
deleted name can be created again later, creating a new line.

To share a branch, record versions on it and push with [evidence push](evidence-push.md),
which sends the records of the current branch. Other peers can then fetch it with
`evidence update --branch NAME`.

## Options

`NAME`
: The branch to create, or with `--delete`, the branch to delete.

`-d`, `--delete`
: Delete the local branch `NAME`. Requires `NAME`.

See [Global Options](setup.md#global-options).

## Configuration

`user.name`
: The author recorded on `define` versions created for changed evidence files when
  branching. Unset by default, in which case those versions have no author.

`branch.NAME.remote`
: The configured peer whose records may advance branch `NAME`. Unset by default, meaning
  versions received from any peer count. This setting does not affect which branch names
  are listed. See [evidence update](evidence-update.md#configuration).

`remote.NAME.url`
: Not read. `branch` never contacts peers; branches from peers are listed once
  [evidence update](evidence-update.md) has fetched their records.

## Output

Listing prints one branch per line: `* NAME` for the current branch and `  NAME` for all
others. Creating and deleting print nothing.

With `--json`, listing prints the `branches` key, containing `current` (the current
branch) and `names` (all known branches, sorted). Creation and deletion return a
`branch` result containing `name` and the boolean `deleted`.

```console
$ evidence --json branch
{
  "branches": {
    "current": "main",
    "names": [
      "main",
      "proposal"
    ]
  },
  "version": 1
}
```

## Exit Status

`0` on success. `2` for an invalid or existing name, a branch that cannot be deleted, a
current branch with unresolved concurrent versions, or an attempt to create or delete a
branch in a bare peer.

## Examples

Create a branch, switch to it, and observe the marker move.

```console
$ evidence branch proposal
$ evidence branch
* main
  proposal
$ evidence switch proposal
Switched to proposal.
$ evidence branch
  main
* proposal
```

Branches received from a peer are listed after `evidence update --branch` has fetched
them.

```console
$ evidence branch
* main
$ evidence update --branch proposal
Received 1 record(s).
$ evidence branch
* main
  proposal
```

The current branch cannot be deleted until you switch away from it.

```console
$ evidence switch proposal
Switched to proposal.
$ evidence branch --delete proposal
error: cannot delete local branch `proposal`
$ evidence switch main
Switched to main.
$ evidence branch --delete proposal
$ evidence branch
* main
```

Branch names must be valid and unused.

```console
$ evidence branch "bad name"
error: invalid or existing branch `bad name`
```

A bare peer can list branches, but cannot create them.

```console
$ evidence branch
  b2
* main
  proposal
$ evidence branch tmp
error: this operation requires a worktree
```

## See Also

[evidence switch](evidence-switch.md), [evidence merge](evidence-merge.md),
[evidence update](evidence-update.md), [evidence log](evidence-log.md),
[Branches in a Nutshell](../book/branching/nutshell.md),
[Branch Management](../book/branching/branch-management.md)
