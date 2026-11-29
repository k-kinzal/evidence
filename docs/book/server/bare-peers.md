# Bare Peers

A *bare peer* is an Evidence project without a working copy. It stores records and the
objects other projects need to restore subjects, with no evidence files or subjects on
disk. That makes it the natural choice for a shared peer: because nobody edits files
there, incoming records can never collide with unrecorded work, and every push simply adds
to what the peer holds.

If you're familiar with Git, a bare peer is the equivalent of a bare repository. The
difference lies in what it stores: an Evidence bare peer holds per-ID version records
rather than commits, along with only the objects that can be shared—such as plaintext
snapshots and replay objects. Snapshots sealed with a project's own key never reach it.

## Creating a Bare Peer

Create a bare peer with `evidence init --bare`. Here, the peer lives in a directory the
whole team can reach:

```console
$ evidence init --bare srv/scores
Initialized evidence project in /path/to/srv/scores
$ find srv/scores -print
srv/scores
srv/scores/.evidence
srv/scores/.evidence/bare
srv/scores/.evidence/distributed
srv/scores/.evidence/distributed/records
```

The empty `.evidence/bare` file marks the project as bare, and `records/` is where pushed
records are stored.

Point your project at the bare peer and push:

```console
$ evidence config set --local remote.origin.url ../srv/scores
Set remote.origin.url in /path/to/ana/.evidence/config.local.toml
$ evidence push
Sent 2 record(s) and 4 object part(s).
```

Now check what's inside:

```console
$ find srv/scores/.evidence -type f
srv/scores/.evidence/bare
srv/scores/.evidence/distributed/records/bb/9236e0b4fe6fa90aece08f3592ffb27f517edd9ce334754e543171f765aef0
srv/scores/.evidence/distributed/records/1d/32ffb7521391703f2c697bd70ce3668de53a99ff2a4ef57ba397c6d4134223
srv/scores/.evidence/distributed/objects/plain/v1/chunk/50/9b51806bb59f51c2c1b3bec1802e4ef5f5fa50d5a96b787f21da7e4dfb8cb2
srv/scores/.evidence/distributed/objects/plain/v1/chunk/c9/8e780d0c96e6f5a4e6a8278b859a8a10b2f766a4b31e9135c909164e076cc4
srv/scores/.evidence/distributed/objects/plain/v1/manifest/9b/883cf0b5a6571f78717ee27b9277ef8104abdb3482c77ab62eb8b416a53f1e
srv/scores/.evidence/distributed/objects/plain/v1/manifest/ea/90fbf94b0956c85f174edfb2df8428342740259c5902b46733866ade84bd8d
```

Two records arrived—one for `scores` and one for `summary`—each stored in a file named
after its own hash. Alongside them are the objects holding the two subjects: a manifest
for each subject and the chunks it references. The first chunk's filename is the SHA-256
hash of `data/scores.csv` from your working copy; a small file fits in a single chunk
stored byte for byte. [Objects](../internals/objects.md) explains this layout in detail.

```mermaid
flowchart LR
  subgraph peer["srv/scores (bare)"]
    r1["record: scores pin"] -. lock .-> m1["manifest 9b88…"] --> c1["chunk 509b…"]
    r2["record: summary pin"] -. lock .-> m2["manifest ea90…"] --> c2["chunk c98e…"]
  end
```

*Figure: What a bare peer holds after the first push: records and the shared objects their
lock entries reference.*

## What a Bare Peer Does and Refuses

Read-only inspection works just as it does in any other project:

```console
$ evidence -C srv/scores log scores
sha256:1d32ffb75213 pin  2026-11-28T07:07:26.834103Z    +id +storage.encryption +title +version subject
$ evidence -C srv/scores status
Everything is up to date.
```

Anything that touches working files is refused, since there aren't any:

```console
$ evidence -C srv/scores update --pin scores
error: a bare peer has no working subjects to pin
$ evidence -C srv/scores switch main
error: this operation requires a worktree
```

The same applies to `merge`, `resolve`, and `revert`. Perform those operations in a
working copy and push the result.

## Putting a Bare Peer on a Shared Filesystem

Because a bare peer is just a directory, you can put it anywhere your team can reach: a
network share, a mounted volume, or a machine everyone logs in to. Access control follows
the directory's filesystem permissions: anyone who should push needs write access, and
anyone who should only clone needs read access.

```sh
evidence init --bare /mnt/shared/scores
evidence config set --local remote.origin.url /mnt/shared/scores
evidence push
```

Colleagues can then clone it by path. To make the same directory reachable over the
network, serve it with `evidence-daemon` as described in [The Daemon](daemon.md).

## Mirroring Another Peer

A bare peer can have remotes of its own. When it does, running `evidence update` inside
the bare peer fetches records from those remotes along with any objects the records need.
That turns it into a mirror—useful as a read-only copy in another office or as a backup:

```console
$ evidence init --bare mirror
Initialized evidence project in /path/to/mirror
$ cd mirror
$ evidence config set --local remote.origin.url ../srv/scores
Set remote.origin.url in /path/to/mirror/.evidence/config.local.toml
$ evidence update
Received 2 record(s).
$ evidence log scores
sha256:1d32ffb75213 pin  2026-11-28T07:07:26.834103Z    +id +storage.encryption +title +version subject
```

A bare peer's `evidence update` fetches the `main` branch by default; pass `--branch NAME`
to fetch another branch. Projects can clone from the mirror just as they would from the
original:

```console
$ evidence clone mirror frommirror
Cloned evidence project in /path/to/frommirror
Received 2 record(s).
restored  scores
restored  summary
```

Pushing works in the other direction, too. From a bare peer, `evidence push` sends every
record it holds across all branches, which is exactly what you want for a backup. Here, a
shared peer holding 13 records across two branches (`main` and `add-dave`) is copied into
an empty bare peer:

```console
$ evidence config set --local remote.backup.url ../backup
Set remote.backup.url in /path/to/shared/.evidence/config.local.toml
$ evidence push backup
Sent 13 record(s) and 20 object part(s).
$ evidence -C ../backup branch
  add-dave
* main
```

Run the mirror's `evidence update` from a scheduler such as cron to keep it current.

## Making It Reachable over the Network

A filesystem path only works on machines where the filesystem is mounted. To let people
clone and push from anywhere on your network, serve the bare peer with
[the daemon](daemon.md).
