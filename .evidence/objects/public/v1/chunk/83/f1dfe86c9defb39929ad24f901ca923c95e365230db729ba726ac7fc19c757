# evidence clone

## Name

evidence-clone - Create and update a working copy from a peer

## Synopsis

```text
evidence clone <REMOTE> [DESTINATION]
```

## Description

Creates a new project tracking the peer `REMOTE` and brings it up to date. `clone`
performs these steps in order:

1. Resolves `REMOTE`. A `tls://HOST[:PORT]` or loopback `tcp://` URL is used as given. A filesystem path is
   treated as a path to a project or bare peer; it is resolved to an absolute path
   against the current directory (or `-C DIR`) and must exist.
2. Chooses the destination. When `DESTINATION` is omitted, the new directory is named
   after the last path component of `REMOTE`, or `evidence` if that component is empty or
   contains `:` (as with `tcp://127.0.0.1:7467`). A relative `DESTINATION` is resolved
   against the current directory. The destination must not exist or must be empty.
3. Initializes the destination as a project, equivalent to
   [evidence init](evidence-init.md).
4. Writes `remote.origin.url = "REMOTE"` to the new project's local configuration file,
   `.evidence/config.local.toml`.
5. Runs [evidence update](evidence-update.md) in the new project with no targets or
   options. This fetches every record on the `main` branch from `origin` along with its
   ancestors, writes the current versions' evidence files into the worktree, restores
   every subject whose snapshot the peer provides, and runs any productions that are due.

The new project starts on `main`. Other branches on the peer are not fetched; fetch them
later with `evidence update --branch NAME`.

A clone receives only what the peer shares. A subject recorded as local-only by its author
(for example, a subject with `visibility = "local"`) leaves its dependents waiting for content.
A confidential definition also requires its project key. `update` reports these with
`missing-object`, `waiting`, and `note` lines and exits with `1`, and
[evidence status](evidence-status.md) reports the affected knowledge as `missing` or `broken`.

## Options

`REMOTE`
: Peer to clone from: a path to a project or bare peer, or `tls://HOST[:PORT]` for a peer
  served by [evidence daemon](evidence-daemon.md). The port defaults to `7467`. Other URL
  schemes are rejected with `unsupported peer URL`.

`DESTINATION`
: Directory for the new project. Defaults to a subdirectory of the current directory named
  after `REMOTE`, as described above.

See [Global Options](setup.md#global-options).

## Configuration

`remote.origin.url`
: Written by `clone` to `.evidence/config.local.toml` in the new project, set to the
  resolved `REMOTE` path or peer URL. Subsequent `update` and `push` commands in the
  clone use it.

`user.name`, `execution.jobs`, `execution.timeout`, `store.encryption`, `store.path`
: Read by the initial update from the global layer and the environment only, because the
  new project does not yet have a project configuration file. Defaults: unset, the number
  of CPUs, no timeout, `true`, and `.evidence/objects`.

## Output

The first line prints `Cloned evidence project in ROOT`. The remaining lines are the
output of [evidence update](evidence-update.md#output): `Received N record(s).`, a
`restored ID` line for each subject restored from a shared snapshot, distributed issues,
notes, and production runs.

With `--json`, only the update report is printed, under the key `update`.

## Exit Status

`0` if the update completed without failures. `1` if the update reported a failure, such
as a missing object or a failed production. `2` if the destination is not empty, `REMOTE`
does not exist or is not a project, or the peer cannot be reached.

## Examples

Clone a bare peer into `bob`. One record is received, and the subject `notes` is restored
from its shared snapshot.

```console
$ evidence clone peer bob
Cloned evidence project in /path/to/bob
Received 1 record(s).
restored  notes
$ ls bob
notes.txt
notes.txt.evid
$ cat bob/.evidence/config.local.toml
[remote]

[remote.origin]
url = "/path/to/peer"
```

Clone a project that has a worktree. Any project can serve as a peer.

```console
$ evidence clone ../alice fromwt
Cloned evidence project in /path/to/fromwt
Received 7 record(s).
restored  notes
```

Clone from a daemon. Without an explicit destination, the directory would be named
`evidence`.

```console
$ evidence clone tcp://127.0.0.1:52831 carol
Cloned evidence project in /path/to/carol
Received 6 record(s).
restored  notes
```

Clone a project whose subjects are private. The evidence files arrive, but the subjects
do not, and the command exits with `1`.

```console
$ evidence clone ../meeting mclone
Cloned evidence project in /path/to/mclone
Received 6 record(s).
missing-object  decisions  the accepted version is unavailable from the configured peers
waiting  summary  waiting for an input to become available
note      decisions needs the exact input versions for its accepted snapshot
note      summary needs the exact input versions for its accepted snapshot
$ ls mclone
decisions.txt.evid
notes.md.evid
summary.md.evid
```

A non-empty destination is refused before anything is written.

```console
$ evidence clone peer bob
error: clone destination /path/to/bob is not empty
```

## See Also

[evidence push](evidence-push.md), [evidence update](evidence-update.md),
[evidence init](evidence-init.md), [evidence daemon](evidence-daemon.md),
[Getting an Evidence Project](../book/basics/getting-a-project.md),
[Working with Peers](../book/basics/working-with-peers.md),
[The Protocols](../book/server/protocols.md),
[Snapshot Encryption](../book/internals/encryption.md)
