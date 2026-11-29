# evidence diff

## Name

evidence-diff - Compare recorded versions or a version and the worktree

## Synopsis

```text
evidence diff [--definition | --subject] [--stat] <TARGET> [<OTHER>]
```

## Description

Compares two versions of an evidence ID: its evidence file, its subject, the claims
affected by the subject change, and its pins. `TARGET` and `OTHER` have the form:

```text
ID[:PATH][@VERSION]
```

`VERSION` is a version identifier shown by [evidence log](evidence-log.md): any unique
prefix of its hexadecimal address, with or without `sha256:`, matched case-insensitively.
`PATH` names a file inside a directory subject and restricts the subject comparison to
that file. Omitting `@VERSION` refers to the ID's current version on the current branch;
if the ID has concurrent versions, `@VERSION` must be specified.

The two arguments select what is compared:

`evidence diff ID`
: Compares the current version against the worktree: the evidence file and subject as they
  currently exist on disk. This shows unrecorded edits. If the evidence file was deleted,
  the definition is compared against nothing.

`evidence diff ID@VERSION`
: Compares `VERSION` against the current version.

`evidence diff ID@VERSION ID@OTHER`
: Compares `VERSION` against `OTHER`. Both arguments must name the same ID and the same
  `PATH`. Omitting `@` in `OTHER` refers to the current version.

When the current version is an unresolved `conflict`, `evidence diff ID` instead compares
the common ancestor against each side of the conflict in turn, showing what each side
changed before you run [evidence resolve](evidence-resolve.md).

`diff` reads only local records and objects; it does not contact peers.

## Options

`TARGET`
: `ID[:PATH][@VERSION]`, the old side of the comparison.

`OTHER`
: `ID[:PATH][@VERSION]`, the new side. Must have the same ID and path as `TARGET`.

`--definition`
: Show only the TOML key changes. With `--stat`, list only the changed keys. Cannot be combined with `--subject`.

`--subject`
: Show only changes to the subject. With `--stat`, print `subject` if it changed.

`--stat`
: Print only the names of the changed parts, one per line, instead of their contents.

See [Global Options](setup.md#global-options).

## Configuration

None. `diff` does not contact peers, so `remote.NAME.url` is not read.

## Output

The text output has up to four parts, in this order:

1. **Definition.** One line per changed TOML key in the evidence file: `+KEY` (added),
   `-KEY` (removed), or `~KEY` (changed), followed by the indented values with `+` and `-`
   before the new and old values.
2. **Subject.** For a text subject, a unified diff without context lines: two header
   lines starting with `---` and `+++`, followed by one `@@` hunk per changed run of
   lines. When the diff cannot be computed, `Text subject changed (N to M lines).` is
   printed instead. For a directory subject, one line per changed file: `+ FILE`,
   `- FILE`, or `~ FILE`. An unreadable version, a changed binary subject, or a change
   between subject kinds is described in a one-line message.
3. **Claims.** Claims in the new version whose selected ranges were touched by the subject
   change.
4. **Pins and acquisitions.** `pin:CLAIM`, `pins (encrypted)`, or `acquisition`.

For a conflict, each side is introduced by `side VERSION`: first one `side VERSION` line
per side with that side's definition changes, then each side's subject diff preceded by
its own `side VERSION` line.

With `--stat`, only the names are printed: `+KEY`, `-KEY`, `~KEY`, `subject`, `pin:CLAIM`,
`pins (encrypted)`, and `acquisition`. No output means there are no differences.

With `--json`, the result key is `diff`, containing `changes` (the `--stat` names),
`definition` (the definition lines), `subject` (the subject diff as a single string, or
`null`), and `claims`. `--definition`, `--subject`, and `--stat` filter these fields in
the same way.

## Exit Status

`0` whether or not differences are found. `2` for an unknown ID or version, an invalid or
ambiguous version prefix, two arguments with different IDs or paths, or an ID with
concurrent versions when no version is specified.

## Examples

Show unrecorded edits to a subject and its evidence file. Here, a `title` was added to
the evidence file and the subject was updated.

```console
$ evidence diff notes
+title
    + "Release notes"
--- a/notes.txt.evid
+++ b/notes.txt.evid
@@ -1,1 +1,2 @@
-Ship in July.
+Ship in June.
+Announce in May.
$ evidence diff --stat notes
+title
subject
$ evidence diff --definition notes
+title
    + "Release notes"
```

Compare two recorded versions from the log.

```console
$ evidence diff notes@6dd9ec341de2 notes@f06b436e5323
--- a/notes.txt.evid
+++ b/notes.txt.evid
@@ -1,1 +1,1 @@
-Ship in June.
+Ship in May.
```

Compare the definition of a production's first version with its current version. Only
the subject changed between them; the definition did not.

```console
$ evidence diff --stat decisions@714841c76e67
subject
$ evidence diff --definition decisions@714841c76e67
```

Inspect both sides of a conflict before resolving it. Each side changed the subject.

```console
$ evidence diff notes
side sha256:17694c08cf2d
side sha256:8e131fb6d685
side sha256:17694c08cf2d
--- a/notes.txt.evid
+++ b/notes.txt.evid
@@ -1,1 +1,1 @@
-Ship in May.
+Ship in July.

side sha256:8e131fb6d685
--- a/notes.txt.evid
+++ b/notes.txt.evid
@@ -1,1 +1,1 @@
-Ship in May.
+Ship in August.
```

The JSON output for a similar comparison, suitable for scripts.

```console
$ evidence --json diff notes
{
  "diff": {
    "changes": [
      "subject"
    ],
    "claims": [],
    "definition": [],
    "subject": "--- a/notes.txt.evid\n+++ b/notes.txt.evid\n@@ -1,1 +1,2 @@\n-Ship in July.\n+Ship in June.\n+Announce in May.\n"
  },
  "version": 1
}
```

Arguments must name the same ID, and versions must be hexadecimal.

```console
$ evidence diff notes@6dd9ec341de2 other
error: compare two versions of the same evidence ID and path
$ evidence diff notes@zz
error: invalid version `zz`
```

## See Also

[evidence log](evidence-log.md), [evidence revert](evidence-revert.md),
[evidence resolve](evidence-resolve.md), [evidence status](evidence-status.md),
[Viewing the History](../book/basics/viewing-history.md),
[Resolving Conflicts](../book/branching/resolving-conflicts.md),
[Snapshot Encryption](../book/internals/encryption.md)
