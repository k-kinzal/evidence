# evidence init

## Name

evidence-init - Create an Evidence project or a bare peer

## Synopsis

```text
evidence init [--bare] [PATH]
```

## Description

Creates the `.evidence/` directory in the project root, marking it as an Evidence
project. The project root is `PATH` resolved against the current directory (or `-C DIR`),
or the current directory itself when `PATH` is omitted. Missing `PATH` and parent
directories are created automatically.

`init` creates only the empty `.evidence/` directory. Later commands create the
configuration files, object store, ledger, `.evidence/.gitignore`, and
`.evidence/.gitattributes` when first needed (see
[Project Files](setup.md#project-files)). No evidence files are created and no records are
written; the first [evidence update](evidence-update.md) discovers evidence files and
records their definitions as the initial versions on the `main` branch.

`init` fails if `PATH` already contains `.evidence/`. It does not inspect parent
directories, so a subdirectory inside an existing project can be initialized as a separate
project root. Commands run inside that subdirectory then operate on the inner project,
because project discovery stops at the nearest `.evidence/`.

With `--bare`, the new project is created as a bare peer: a store of records and objects
with no worktree. `init --bare` additionally writes the marker file `.evidence/bare` and
the empty record directory `.evidence/distributed/records/`. A bare peer serves as a
target for other projects to [push](evidence-push.md) to and [clone](evidence-clone.md)
from. Because it has no working subjects, it refuses commands that modify a worktree
(`update --pin`, `branch NAME`, `branch --delete`, `switch`, `merge`, `resolve`, and
`revert`) with `this operation requires a worktree` or
`a bare peer has no working subjects to pin`. In a bare peer, `update` only fetches
records and objects from its configured peers.

## Options

`--bare`
: Create a bare peer instead of a project with a worktree, writing `.evidence/bare` and
  `.evidence/distributed/records/`. Off by default. This choice is permanent; no command
  converts between a bare peer and a worktree project. Combine with `PATH` to create the
  peer in a new directory, as in `evidence init --bare peer`.

`PATH`
: Project root directory. Defaults to the current directory. Relative paths are resolved
  against the current directory or `-C DIR`.

See [Global Options](setup.md#global-options).

## Configuration

None. `init` neither reads nor writes configuration files; the new project starts with
built-in defaults plus any settings from the global layer and the environment. See
[evidence config](evidence-config.md).

## Output

On success, `init` prints the absolute path of the project root:

```text
Initialized evidence project in ROOT
```

With `--json`, the result key is `init`, containing the project root and whether it is
bare:

```console
$ evidence --json init j1
{
  "init": {
    "bare": false,
    "root": "/path/to/j1"
  },
  "version": 1
}
```

## Exit Status

`0` on success. `2` if `PATH` is already a project root or cannot be created.

## Examples

Create a project in a new directory, then run subsequent commands from inside it.

```console
$ evidence init meeting
Initialized evidence project in /path/to/meeting
$ ls -a meeting/.evidence
.
..
```

`.evidence/` remains empty until a command writes to it.

Create a project in nested directories that do not exist yet.

```console
$ evidence init newproj/deep
Initialized evidence project in /path/to/newproj/deep
```

Running `init` again in the same directory fails and changes nothing.

```console
$ evidence init newproj/deep
error: /path/to/newproj/deep is already an evidence project
```

Create a bare peer for a team to push to.

```console
$ evidence init --bare peer
Initialized evidence project in /path/to/peer
$ ls -a peer/.evidence
.
..
bare
distributed
```

The `bare` marker causes worktree commands to refuse to run there:

```console
$ evidence -C peer switch main
error: this operation requires a worktree
```

## See Also

[evidence clone](evidence-clone.md), [evidence config](evidence-config.md),
[evidence update](evidence-update.md),
[Getting an Evidence Project](../book/basics/getting-a-project.md),
[Bare Peers](../book/server/bare-peers.md)
