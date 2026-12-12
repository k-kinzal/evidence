# evidence log

## Name

evidence-log - Show the version history of an evidence ID

## Synopsis

```text
evidence log [--branch <BRANCH> | --all] <ID>
```

## Description

Lists the recorded versions of an evidence ID, newest first. Each evidence ID maintains
its own history in the ledger: every version is an immutable record identified by the
SHA-256 hash of its content and referencing its parent versions. A version is recorded
when the evidence file changes (`define`), a production's result is accepted (`run`), a
subject or its claims are pinned (`pin`), versions are combined (`merge`), concurrent
versions require a decision (`conflict`), a conflict is settled (`resolve`), or an earlier
version is restored (`revert`).

By default, `log` displays the versions reachable from the ID's current versions on the
current branch by following parent links. For a branch created in this worktree, this
includes the version the branch started from and its ancestors. Versions recorded
exclusively on other branches and unreachable versions received from peers are omitted.
`log` reads only local records and never contacts peers; fetch first with
`evidence update` (or `evidence update --branch BRANCH`) to include versions recorded by
peers.

A conflict superseded by another head that covers all its parents remains visible
with `--all`.

Versions are ordered topologically so that every version appears before its parents.

## Options

`ID`
: Evidence ID. File paths are not accepted.

`--branch <BRANCH>`
: Show history for `BRANCH` instead of the current branch. `BRANCH` may be a locally
  created branch, `main`, or a branch known from fetched records. Fails if no branch
  matches that name or if multiple fetched branches share it.

`--all`
: Show every locally stored version of `ID` across all branches, whether reachable or not.
  Cannot be combined with `--branch`.

See [Global Options](setup.md#global-options).

## Configuration

`branch.NAME.remote`
: When set for the displayed branch, only versions recorded locally or received from that
  peer count as the branch's current versions, which determines where the default history
  begins. Unset by default. Ignored with `--all`.

`user.name`
: Not read by `log`. The `AUTHOR` column displays the `user.name` value that was in effect
  when each version was recorded.

## Output

One line per version:

```text
VERSION KIND  AT  AUTHOR  CHANGES  PARENTS
```

`VERSION`
: First 12 hex digits of the record's content address, prefixed with `sha256:`. Pass it as
  `ID@VERSION` to [evidence diff](evidence-diff.md),
  [evidence revert](evidence-revert.md), and `evidence resolve --take`. Those commands
  accept any unique prefix of the full address, with or without `sha256:`.

`KIND`
: Record kind: `define`, `run`, `pin`, `merge`, `conflict`, `resolve`, or `revert`.

`AT`
: Timestamp when the version was recorded, in UTC, as reported by the recording peer.

`AUTHOR`
: `user.name` of the author who recorded the version, or empty if unset.

`CHANGES`
: Summary of what this version changed relative to its base (for a merge, the common
  ancestor) or first parent. Evidence file keys appear as `+KEY` (added), `-KEY`
  (removed), or `~KEY` (changed), with nested keys dotted (such as
  `+commands.extract.run`). `subject` indicates that the shared or replayable subject
  snapshot changed; `pin:CLAIM` indicates that a claim's plaintext pin changed;
  `pins (encrypted)` indicates that encrypted pins changed; and `locator` indicates
  that an acquisition's locator changed. For a `conflict`, lists the conflicting parts
  (such as `subject`). Versions with local-only subjects omit `subject` changes.

`PARENTS`
: Short addresses of the parent versions. The initial version of an ID has none; a `merge`
  or `conflict` has two or more.

With `--json`, the result key is `log`, containing an array in the same order. Each entry
has `version` (the full address), `changes`, and `record`. The `record` object contains
`id`, `kind`, `branch` (branch name), `line` (the branch's immutable identifier),
`parents`, `path` (the evidence file, or the template that rendered the definition),
`definition`, `dependencies`, and `version` (record format version). A confidential
definition has an `envelope`. Its text is available to a reader with the project key.

When present, `adoption` describes the selected subject, including its snapshot and pins.
`derived` groups public object links by extension namespace. For example,
`derived.assess` maps assessment run IDs to shared manifest IDs. A definition rendered by a
template has a `derivation` (the template and its revision, the input and its snapshot, and
the item's key). Other optional fields include `at`, `author`, `deleted`, `local_only` (why
the subject cannot be shared), `needs_run`, `base` (common ancestor), and `conflicts`.

## Exit Status

`0` on success. `2` if the ID has no version on the branch or the branch does not exist.

## Examples

History of produced knowledge: the definition was recorded, followed by two accepted runs.

```console
$ evidence log decisions
sha256:90405dbc5a6d run  2026-11-28T06:44:25.521297Z    subject  sha256:69e0057575f0
sha256:69e0057575f0 run  2026-11-28T06:44:12.906357Z    subject  sha256:714841c76e67
sha256:714841c76e67 define  2026-11-28T06:44:12.906357Z    +$schema +commands.extract.run +evidence.by +evidence.from +id
```

Because `user.name` was unset, the author column is empty.

History with a merged branch followed by two reverts. The merge has two parents.

```console
$ evidence log notes
sha256:e53134d334d3 revert  2026-11-28T06:46:21.051937Z  Ada  subject  sha256:d7ba8286b8ec
sha256:d7ba8286b8ec revert  2026-11-28T06:46:20.678756Z  Ada  subject  sha256:1a971be7acea
sha256:1a971be7acea merge      subject  sha256:6dd9ec341de2 sha256:f06b436e5323
sha256:6dd9ec341de2 pin  2026-11-28T06:46:09.318321Z  Ada  subject  sha256:f06b436e5323
sha256:f06b436e5323 pin  2026-11-28T06:45:43.396367Z  Ada  +$schema +id +visibility subject
```

A conflict between two peers' versions, later resolved by a pin.

```console
$ evidence log notes
sha256:2fa331efdb97 resolve  2026-11-28T06:46:38.690666Z  Ada  subject  sha256:78eabf63b96a
sha256:78eabf63b96a conflict      subject  sha256:5a6cb3c3de3c sha256:b061c0216ca5
sha256:b061c0216ca5 pin  2026-11-28T06:46:30.418927Z  Ada  subject  sha256:e53134d334d3
sha256:5a6cb3c3de3c pin  2026-11-28T06:46:30.693753Z  Ada  subject  sha256:e53134d334d3
```

A version recorded on the `draft` branch does not appear in `main`'s history, but
`--branch` and `--all` display it.

```console
$ evidence log notes | head -1
sha256:5a70b47670b2 resolve  2026-11-28T06:53:58.022307Z  Ada  subject  sha256:bc48c35099e4
$ evidence log --branch draft notes | head -1
sha256:4d2a782865de pin  2026-11-28T07:28:54.824452Z  Ada  subject  sha256:5a70b47670b2
$ evidence log --all notes | head -1
sha256:4d2a782865de pin  2026-11-28T07:28:54.824452Z  Ada  subject  sha256:5a70b47670b2
```

Full record of the newest version in JSON format. `adoption.content` holds the shared snapshot
that peers and fresh checkouts restore.

```console
$ evidence --json log notes
{
  "log": [
    {
      "changes": [
        "subject"
      ],
      "record": {
        "adoption": {
          "content": {
            "kind": "public",
            "snapshot": {
              "definition": "sha256:10b70665f07b68dfd7b54f98490792cd35c52b091caa52502ea4a049ef4947db",
              "object": "sha256:af5bbac2cf2fc952fbc5915445443dfb3273394b0e16beb3a95b11283626e574"
            }
          }
        },
        "at": "2026-11-28T06:53:58.022307Z",
        "author": "Ada",
        "branch": "main",
        "definition": "\"$schema\" = \"https://evidence-cli.github.io/schemas/v1/evid.schema.json\"\nid = \"notes\"\nvisibility = \"public\"\n",
        "dependencies": [],
        "id": "notes",
        "kind": "resolve",
        "line": "main",
        "parents": [
          "sha256:bc48c35099e479f069c91c59c3df1846fd5816d54244b78a36ede1f18d25f46f"
        ],
        "path": "notes.txt.evid",
        "version": 1
      },
      "version": "sha256:5a70b47670b29927401d623a977261542baff911d110cd19d8ec73a56621c368"
    },
...
```

## See Also

[evidence diff](evidence-diff.md), [evidence revert](evidence-revert.md),
[evidence branch](evidence-branch.md),
[Viewing the History](../book/basics/viewing-history.md),
[Records](../book/internals/records.md), [The Ledger](../book/internals/ledger.md)
