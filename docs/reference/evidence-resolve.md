# evidence resolve

## Name

evidence-resolve - Write conflict markers or take a recorded side

## Synopsis

```text
evidence resolve <ID>
evidence resolve --take <SIDE> <ID>
```

## Description

Settles concurrent versions of an evidence ID on the current branch. Concurrent versions
arise when two peers record different versions of the same ID and
[evidence update](evidence-update.md) receives both, or when
[evidence merge](evidence-merge.md) combines branches that changed the same part. When
they cannot be combined automatically, a `conflict` version is recorded: its parents are
the conflicting sides, its base is their common ancestor, and it lists the conflicting
parts (`subject`, `definition`, `locator`, and so on).
[evidence status](evidence-status.md) reports the ID as `conflict`, and
`evidence diff ID` shows what each side changed.

`resolve` first acquires the project lock and completes any interrupted adoption. It uses
local records and asks reachable peers when required objects are missing. If the ID has several current versions without a `conflict`
version yet, they are combined first, recording a `conflict` version (or a `merge`
version if they turn out to be compatible, in which case nothing remains to resolve).

There are two ways to settle a conflict:

**Take a side.** With `--take SIDE`, `resolve` records a new `resolve` version with the
content of the chosen side, sets the `conflict` version as its parent along with the
current timestamp and `user.name`, and writes the evidence file and subject into the
worktree. History preserves both sides.

**Merge by hand.** Without `--take`, `resolve` writes conflict markers into the worktree
for manual editing. Nothing is recorded yet.

- If any part other than the subject conflicts, each side's definition is written as
  TOML comments between `# <<<<<<< evidence VERSION` and `# >>>>>>>`, followed by the
  combined definition.
- If the subject conflicts, the subject file is replaced by each side's text between
  `<<<<<<< evidence VERSION` and `>>>>>>>`.

Edit the files into their final form, remove the markers, and run
`evidence update --pin ID`, which records the result as a `resolve` version. Pinning is
refused while markers remain. Subject markers can only be written for plaintext text
subjects; for binary, directory, encrypted, or locked snapshots, use `--take`. Writing
markers is refused if the evidence file or subject has unrecorded edits. For knowledge
rendered by a template, markers are written only when the subject alone conflicts; any
other conflict is settled in the template or with `--take`.

## Options

`ID`
: The evidence ID with concurrent versions.

`--take <SIDE>`
: Record one side as the resolution. `SIDE` may be:

  - `ours`: The side currently applied in this worktree.
  - `theirs`: The other side.
  - A version of one of the sides, as shown by `evidence log ID` or `evidence diff ID`:
    any unique hexadecimal prefix, with or without `sha256:`.

  A version that is not one of the conflict's sides is rejected with `unknown side`.

See [Global Options](setup.md#global-options).

## Configuration

`user.name`
: The author of the `resolve` version.

`remote.NAME.url`
: Peers contacted for the objects of the sides.

## Output

With `--take`: `Resolved ID at VERSION.` Without it: `Wrote conflict markers for ID.`

With `--json`, the result key is `resolve`, containing `id` and `version` (the new
version, or `null` when markers were written).

## Exit Status

`0` on success. `2` if the ID has no conflict (`no recorded conflict for ID; run update
first`), `SIDE` is not a side of the conflict, markers cannot be written for the
conflict, the worktree has unrecorded edits, or the project is a bare peer.

A hexadecimal prefix with no matching version reports ``no evidence matches `ID@PREFIX```. A unique matching version
outside the conflict reports `unknown side`. An ambiguous prefix reports `ambiguous version`.

## Examples

Take the other peer's version. The worktree previously held `Ship in August.` and now
holds the other side's text.

```console
$ evidence status
conflict  notes  unresolved concurrent versions
$ evidence resolve notes --take theirs
Resolved notes at sha256:2aea8e5dac7d.
$ cat notes.txt
Ship in July.
$ evidence status
Everything is up to date.
```

Inspect both sides, then take one by version.

```console
$ evidence diff notes
side sha256:17694c08cf2d
side sha256:8e131fb6d685
side sha256:17694c08cf2d
--- a/notes.txt
+++ b/notes.txt
@@ -1,1 +1,1 @@
-Ship in May.
+Ship in July.

side sha256:8e131fb6d685
--- a/notes.txt
+++ b/notes.txt
@@ -1,1 +1,1 @@
-Ship in May.
+Ship in August.
$ evidence resolve notes --take 17694c08cf2d
Resolved notes at sha256:5a70b47670b2.
$ evidence log notes | head -2
sha256:5a70b47670b2 resolve  2026-11-28T06:53:58.022307Z  Ada  subject  sha256:bc48c35099e4
sha256:bc48c35099e4 conflict      subject  sha256:17694c08cf2d sha256:8e131fb6d685
```

Merge the text by hand. Pinning fails until all conflict markers are removed.

```console
$ evidence resolve notes
Wrote conflict markers for notes.
$ cat notes.txt
<<<<<<< evidence sha256:5a6cb3c3de3c
Ship in August.

>>>>>>>
<<<<<<< evidence sha256:b061c0216ca5
Ship in July.

>>>>>>>
$ evidence update --pin notes
error: notes still contains conflict markers
$ printf 'Ship in September.\n' > notes.txt
$ evidence update --pin notes
Pinned notes  0 claim(s)
$ evidence log notes | head -2
sha256:2fa331efdb97 resolve  2026-11-28T06:46:38.690666Z  Ada  subject  sha256:78eabf63b96a
sha256:78eabf63b96a conflict      subject  sha256:5a6cb3c3de3c sha256:b061c0216ca5
```

Once resolved, no conflict remains to resolve.

```console
$ evidence resolve notes --take ours
error: no recorded conflict for `notes`; run update first
```

## See Also

[evidence merge](evidence-merge.md), [evidence diff](evidence-diff.md),
[evidence status](evidence-status.md), [evidence update](evidence-update.md),
[Resolving Conflicts](../book/branching/resolving-conflicts.md),
[Records](../book/internals/records.md)
