# evidence gc

## Name

evidence-gc - Verify the local stores and remove unreferenced snapshots

## Synopsis

```text
evidence gc
```

## Description

Checks the integrity of this project's stores and reclaims space in the local object
store. In order, `gc`:

1. Acquires the project lock and completes any interrupted update from the journal.
2. Verifies stored objects against their content addresses in both the local object store
   (`store.path`, defaulting to `.evidence/objects`) and the shared object store
   (`.evidence/objects/{public,confidential}/v1`), and counts records. An object whose content does
   not match its address is corrupt.
3. If no object is corrupt and the project is not a bare peer, removes snapshots from the
   local object store that are no longer referenced. A snapshot is kept if it is
   referenced by current knowledge (its subject, its pinned versions, the previous subject
   its command reads, or the input snapshot its definition was rendered from), by the local history of
   this worktree, by an assessment record, or by a recorded version whose subject is held
   only locally. Records and shared objects are never removed.
4. Writes the list of corrupt objects to `.evidence/distributed/local/gc.json`, replacing
   any previous list.

[evidence status](evidence-status.md) reads that list and reports each entry as
`corrupt-object`. Those entries remain reported until a subsequent `gc` run finds the
stores clean. `gc` reports corrupt objects; it does not repair them.

Nothing is removed while any object is corrupt, so a damaged store is never pruned
further. A bare peer is verified but never pruned.

## Options

`gc` has no options of its own. See [Global Options](setup.md#global-options).

## Configuration

`gc.auto`
: When `true`, [evidence update](evidence-update.md) runs the same check after recording
  runs, provided the project holds at least 1024 records and the last check was more than
  a day ago (based on the modification time of `gc.json`). Defaults to `false`.

`store.path`
: The local object store that is verified and pruned.

## Output

```text
Checked N record(s) and object(s). Removed M unreferenced snapshot(s).
Corrupt object ID
```

`N` is the number of records plus the number of objects verified. `M` is the number of
snapshots removed; it is `0` when a corrupt object is found or in a bare peer. Each
corrupt object is listed on its own line as its full `sha256:` address.

With `--json`, the result key is `gc`, containing `checked`, `removed`, and `corrupt`
(the corrupt object addresses).

## Exit Status

`0` if no object is corrupt. `1` if any corrupt object is found. `2` if the command could
not run, for example because another `evidence` process holds the lock.

## Examples

Reclaim space after subjects are replaced. A second run finds nothing more to remove.

```console
$ evidence gc
Checked 74 record(s) and object(s). Removed 2 unreferenced snapshot(s).
$ evidence gc
Checked 72 record(s) and object(s). Removed 0 unreferenced snapshot(s).
```

A bare peer is verified without pruning.

```console
$ evidence gc
Checked 25 record(s) and object(s). Removed 0 unreferenced snapshot(s).
```

When a chunk in the shared object store is overwritten, `gc` reports both the chunk and
the manifest that includes it, removes nothing, and exits with status `1`. `status` then
reports the corrupt objects.

```console
$ evidence gc
Checked 13 record(s) and object(s). Removed 0 unreferenced snapshot(s).
Corrupt object sha256:518bf7e1cce95ae274983c1397020abc9f2583a39e677f220a3720f8ade9cdf2
Corrupt object sha256:9fc7390bc0a9ea095c1e3bfbe5e9ba86b896eed1e30b70165abbbbc3f3cd1aa3
$ echo $?
1
$ evidence status
corrupt-object  sha256:518bf7e1cce95ae274983c1397020abc9f2583a39e677f220a3720f8ade9cdf2  object verification failed
corrupt-object  sha256:9fc7390bc0a9ea095c1e3bfbe5e9ba86b896eed1e30b70165abbbbc3f3cd1aa3  object verification failed
```

Run the same check with JSON output.

```console
$ evidence --json gc
{
  "gc": {
    "checked": 13,
    "corrupt": [
      "sha256:518bf7e1cce95ae274983c1397020abc9f2583a39e677f220a3720f8ade9cdf2",
      "sha256:9fc7390bc0a9ea095c1e3bfbe5e9ba86b896eed1e30b70165abbbbc3f3cd1aa3"
    ],
    "removed": 0
  },
  "version": 1
}
```

## See Also

[evidence status](evidence-status.md), [evidence config](evidence-config.md),
[Objects](../book/internals/objects.md), [The Journal](../book/internals/journal.md),
[Storage Policy](../book/customizing/storage-policy.md),
[Configuration File](guides/config-file.md)
