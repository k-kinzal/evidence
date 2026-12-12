# evidence push

## Name

evidence-push - Send recorded versions and shared objects to a configured peer

## Synopsis

```text
evidence push [REMOTE]
```

## Description

Sends records and the objects they reference to the peer configured as
`remote.REMOTE.url`. Pushing is strictly additive: because records are immutable and
identified by their content, the peer stores any records it does not already hold and
ignores the rest. Nothing on the peer is replaced or removed, and if the peer has a
worktree, it is left unchanged until `evidence update` is run there.

What is sent:

- From a worktree, every record on the current branch along with all of its ancestors.
- From a bare peer, every record it holds across all branches.

Records are sent parents first. For each record that references a shared snapshot (either
a plaintext snapshot or a replay manifest and its encrypted chunks), the objects are read
from the local stores—or fetched from other configured peers if missing locally—and sent
alongside the record.

`push` sends only what is already recorded and records nothing itself. Before pushing,
run `evidence update` to record changed evidence files and accepted runs, and
`evidence update --pin ID` to record an editable subject. `push` does not acquire a
project lock.

Some versions are recorded without a shareable subject: a private editable subject
without replay inputs, an acquisition without a reconstruction command, knowledge whose
replay requires such a subject, or a record whose objects are unavailable. Their records
are sent anyway so peers learn the versions exist, and each is listed as
`Local or unavailable  ID (REASON)`. A worktree that adopts such a version receives the
evidence file without the subject, and its dependents wait (see
[evidence clone](evidence-clone.md#examples)).

Pushing to a peer served by [evidence daemon](evidence-daemon.md) requires that the
daemon accept pushes from this address for the target branch (`extensions.daemon.receive` and
`extensions.daemon.write` in the daemon's project) and that the push stay within its size limits.
Otherwise, the push fails with an error from the peer, such as
`peer: this daemon is read-only`.

## Options

`REMOTE`
: The name of a configured peer, as in `remote.REMOTE.url` (not a URL or path). When
  omitted, the push targets the only configured peer. If no peer or more than one peer is
  configured, `REMOTE` is required.

See [Global Options](setup.md#global-options).

## Configuration

`remote.NAME.url`
: The peer to push to, and the peers queried for objects missing locally. A relative path
  is resolved against the project root. See [evidence config](evidence-config.md).

## Output

```text
Sent N record(s) and M object part(s).
Local or unavailable  ID (REASON)
```

`N` counts the records the peer did not already have. `M` counts the object parts (chunks
and manifests) the peer stored. `Sent 0 record(s)` means the peer already held every
record.

With `--json`, the result key is `push`, containing `records`, `objects`, and `unshared`
(the `ID (REASON)` strings).

## Exit Status

`0` on success, including when some versions could not be shared. `2` if no peer is
selected, `REMOTE` is not configured, a peer cannot be reached, or the peer refuses the
push.

## Examples

Configure a bare peer and push a pinned subject to it. One record and the two parts of
its plaintext snapshot are sent; a second push has nothing left to send.

```console
$ evidence config set --local remote.origin.url ../peer
Set remote.origin.url in /path/to/alice/.evidence/config.local.toml
$ evidence push
Sent 1 record(s) and 2 object part(s).
$ evidence push origin
Sent 0 record(s) and 0 object part(s).
```

A private subject is recorded but not shared. Its records arrive at the peer without the
subject.

```console
$ evidence push
Sent 2 record(s) and 0 object part(s).
Local or unavailable  notes (the private editable subject has no replay inputs)
$ evidence --json push origin
{
  "push": {
    "objects": 0,
    "records": 0,
    "unshared": [
      "notes (the private editable subject has no replay inputs)"
    ]
  },
  "version": 1
}
```

Only the current branch is pushed. Versions recorded on `proposal` reach the peer only
when `proposal` is the current branch.

```console
$ evidence push
Sent 0 record(s) and 0 object part(s).
$ evidence switch proposal
Switched to proposal.
$ evidence push
Sent 1 record(s) and 2 object part(s).
```

When no peer is configured, or when multiple peers are configured and no name is given,
the push does not start.

```console
$ evidence push
error: choose a remote configured as remote.NAME.url
$ evidence push a
Sent 8 record(s) and 2 object part(s).
```

Pushing to a read-only daemon fails until the daemon's project is configured to accept
pushes to `main` from `127.0.0.1` and restarted.

```console
$ evidence push
error: peer: this daemon is read-only
$ evidence push
Sent 1 record(s) and 2 object part(s).
```

## See Also

[evidence clone](evidence-clone.md), [evidence update](evidence-update.md),
[evidence daemon](evidence-daemon.md), [evidence config](evidence-config.md),
[Working with Peers](../book/basics/working-with-peers.md),
[Distributed Workflows](../book/distributed/workflows.md),
[Snapshot Encryption](../book/internals/encryption.md)
