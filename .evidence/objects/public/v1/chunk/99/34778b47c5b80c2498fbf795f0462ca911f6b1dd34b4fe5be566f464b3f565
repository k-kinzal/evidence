# evidence merge

## Name

evidence-merge - Integrate a branch into the current one

## Synopsis

```text
evidence merge <BRANCH>
```

## Description

Brings the versions recorded on `BRANCH` into the current branch. For every evidence ID
on `BRANCH` whose current version is not already in the current branch's history, `merge`
records a new version on the current branch whose parents are the current versions on
both branches. Versions are never rewritten; the history of each side remains reachable
through the parents.

In order, `merge`:

1. Acquires the project lock and completes any interrupted adoption.
2. For each evidence ID on `BRANCH`:
   - Stops with `record or preserve local edits in FILE` if the ID's evidence file or
     editable subject has unrecorded edits. Versions recorded for earlier IDs remain in
     the history.
   - Skips the ID if every current version on `BRANCH` is already an ancestor of the
     current version on the current branch.
   - Otherwise looks for the objects of both sides and their common ancestor. Locally
     available objects take priority, and missing objects can be fetched from reachable peers.
3. Writes the resulting versions into the worktree and restores subjects, as
   [evidence update](evidence-update.md) does when adopting versions, and reports any
   issues.

A merge always records a `merge` version, even if the current branch has not changed
since `BRANCH` was created; there is no fast-forward.

### How Versions Are Combined

Each part of a version is merged three-way against the common ancestor of the two sides.
If only one side changed a part, or both sides made the same change, that change is taken.

- **Evidence file**: Merged key by key as TOML. Different changes to the same key produce
  a conflict named for that key. A merged file that fails to parse produces a conflict
  on `definition`.
- **Subject**: A plaintext text subject is merged line by line; changes to different lines
  combine, while changes to the same lines produce a conflict on `subject`. When both
  sides ran the same production definition, the merge may reuse an equivalent replay
  result or the only result that matches the accepted inputs. Two readable results with
  different content produce a conflict.
- **Acquisition locator**: Different acquisition locators recorded on both sides produce a
  conflict on `locator`.
- **Pins**: Plaintext pins are combined per claim. A claim with different pins on both
  sides produces a conflict.
- **Path, deletion, availability, and derivation**: Any disagreement between the sides
  produces a conflict.

If any part conflicts, a `conflict` version is recorded instead of a `merge` version. It
lists the conflicting parts and keeps the common ancestor's snapshot, while the worktree
retains its current files. The conflict is reported and must be settled with
[evidence resolve](evidence-resolve.md). Until it is resolved, no branch can be created
from the current branch, and a worktree cannot switch to it.

`merge` does not fetch records. To merge a branch that exists on a peer, fetch it first
with `evidence update --branch BRANCH`. Merging does not run productions; run
`evidence update` afterward.

## Options

`BRANCH`
: The branch to merge into the current branch. It cannot be the current branch.

See [Global Options](setup.md#global-options).

`branch.NAME.remote`
: Which received versions count as current on each branch.

## Output

One line per issue in the form `CODE  ID  MESSAGE`, for example
`conflict  notes  unresolved subject`. A merge without issues prints nothing. With
`--json`, the result key is `merge`, containing an array of issues with `id`, `code`, and
`message`.

## Exit Status

`0` if the merge left no issues. `1` if it recorded a conflict or left another issue. `2`
if the merge could not run: an unknown branch, the current branch, local edits, an
unreachable peer, or a bare peer.

## Examples

Both branches changed the same plan: `dates` changed the date, while `main` changed the
owner and added a `[meta] title`. Because the changes touch different lines and keys, they
combine cleanly.

```console
$ evidence merge dates
$ cat plan.txt
Goal: ship.
Date: June.
Owner: Grace.
$ cat plan.txt.evid
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "plan"
visibility = "public"

[meta]
title = "Plan"
$ evidence log plan
sha256:d77151edd749 merge      +meta.title subject  sha256:ddf8954128c1 sha256:e2a7d7427dfc
sha256:e2a7d7427dfc pin  2026-11-28T07:35:17.43539Z  Ada  +meta.title subject  sha256:e86d9a6216c6
sha256:ddf8954128c1 pin  2026-11-28T07:35:16.69329Z  Ada  subject  sha256:e86d9a6216c6
sha256:e86d9a6216c6 pin  2026-11-28T07:35:15.669221Z  Ada  +$schema +id +visibility subject
```

Merging the same branch again finds nothing new and records nothing.

```console
$ evidence merge dates
$ evidence log plan | head -1
sha256:d77151edd749 merge      +title subject  sha256:ddf8954128c1 sha256:e2a7d7427dfc
```

When `main` has not changed since the branch started, the merge still records a `merge`
version, and the worktree receives the branch's subject.

```console
$ cat notes.txt
Ship in May.
$ evidence merge proposal
$ cat notes.txt
Ship in June.
$ evidence log notes | head -1
sha256:edb5cdfdc4e1 merge      subject  sha256:4966f885447d sha256:6d85abf6177d
```

When both branches change the same line, a conflict is recorded and the worktree keeps the
current branch's text.

```console
$ evidence merge b2
conflict  notes  unresolved subject
$ cat notes.txt
Ship in August.
$ evidence status
conflict  notes  unresolved concurrent versions
```

Next, inspect both sides with `evidence diff notes` and settle the conflict with
[evidence resolve](evidence-resolve.md).

## See Also

[evidence resolve](evidence-resolve.md), [evidence branch](evidence-branch.md),
[evidence switch](evidence-switch.md), [evidence diff](evidence-diff.md),
[Basic Branching and Merging](../book/branching/basic-branching-and-merging.md),
[Resolving Conflicts](../book/branching/resolving-conflicts.md)
