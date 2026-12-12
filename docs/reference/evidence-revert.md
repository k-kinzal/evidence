# evidence revert

## Name

evidence-revert - Restore an earlier version by recording a new version

## Synopsis

```text
evidence revert <ID>[@<VERSION>]
```

## Description

Restores the content of an earlier version of an evidence ID. History is never rewritten:
`revert` records a new `revert` version using the earlier version's evidence file and
subject snapshot, sets its parent to the current version, and attaches the current
timestamp and `user.name`. The new version is then written into the worktree. A definition
that a template renders has no evidence file, so only its subject is written. Other evidence
IDs are unaffected.

With `@VERSION`, the content of `VERSION` is restored. `VERSION` is any recorded version
of `ID` known to this project, specified as a unique hexadecimal prefix with or without
`sha256:`. It does not need to belong to the current branch's history; a version recorded
on another branch can be brought onto the current branch this way. Without `@VERSION`,
the version preceding the current one is restored: the common ancestor of the merged sides
if the current version is a merge, or its first parent otherwise.

In order, `revert`:

1. Acquires the project lock and completes any interrupted adoption.
2. Refuses with `record or preserve local edits in FILE` if the evidence file or editable
   subject has unrecorded edits.
3. Refuses if `ID` has concurrent versions on the current branch or has no previous
   version.
4. Verifies that the earlier version's snapshot can be restored. It uses locally available
   objects or exact replay inputs, and asks reachable peers when objects are missing.
   A `conflict` version or unavailable snapshot is refused.
5. Stages the definition, subject, state, and `revert` record in one adoption. The record
   becomes visible to peers after the worktree changes have been applied.

Reverting does not run productions and does not change the pins of other knowledge. Knowledge
that cites the reverted ID becomes `stale` if the cited content changed; see
[evidence status](evidence-status.md).

## Options

`ID[@VERSION]`
: The evidence ID and, optionally, the version whose content to restore. The text after
  the last `@` is parsed as the version.

See [Global Options](setup.md#global-options).

## Configuration

`user.name`
: The author of the `revert` version.

`remote.NAME.url`
: Peers contacted for the snapshot of the earlier version.

## Output

`Recorded VERSION for ID.`, where `VERSION` is the new `revert` version. With `--json`,
the result key is `revert`, containing `id` and `version` (the full address of the new
version).

## Exit Status

`0` on success. `2` if the ID or version does not exist, the worktree has unrecorded
edits, the ID has concurrent versions or no previous version, the version cannot be
restored, or the project is a bare peer.

## Examples

Undo a merge, then restore the version merged in from `proposal`. Both reverts record new
versions on top of the merge.

```console
$ cat notes.txt
Ship in June.
$ evidence revert notes
Recorded sha256:d7ba8286b8ec for notes.
$ cat notes.txt
Ship in May.
$ evidence revert notes@6dd9ec341de2
Recorded sha256:e53134d334d3 for notes.
$ cat notes.txt
Ship in June.
$ evidence log notes | head -3
sha256:e53134d334d3 revert  2026-11-28T06:46:21.051937Z  Ada  subject  sha256:d7ba8286b8ec
sha256:d7ba8286b8ec revert  2026-11-28T06:46:20.678756Z  Ada  subject  sha256:1a971be7acea
sha256:1a971be7acea merge      subject  sha256:6dd9ec341de2 sha256:f06b436e5323
```

Return to the first recorded version of a plan, discarding the merged changes.

```console
$ evidence log plan | tail -1
sha256:e86d9a6216c6 pin  2026-11-28T07:35:15.669221Z  Ada  +$schema +id +visibility subject
$ evidence revert plan@e86d9a6216c6
Recorded sha256:972b904d4ac3 for plan.
$ cat plan.txt
Goal: ship.
Date: May.
Owner: Ada.
```

Restore the content of a version recorded on another branch without merging that branch.

```console
$ evidence log --branch draft notes | head -1
sha256:4d2a782865de pin  2026-11-28T07:28:54.824452Z  Ada  subject  sha256:5a70b47670b2
$ evidence revert notes@4d2a782865de
Recorded sha256:825306e4f34a for notes.
$ cat notes.txt
Ship in December.
```

A conflict version has no content of its own and cannot be restored.

```console
$ evidence revert notes@bc48c35099e4
error: version sha256:bc48c35099e4 cannot be restored
```

Unrecorded edits must be pinned or moved aside first.

```console
$ echo x >> notes.txt
$ evidence revert notes
error: record or preserve local edits in notes.txt.evid
```

## See Also

[evidence log](evidence-log.md), [evidence diff](evidence-diff.md),
[evidence merge](evidence-merge.md),
[Undoing Things](../book/basics/undoing.md), [The Ledger](../book/internals/ledger.md)
