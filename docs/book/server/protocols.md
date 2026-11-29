# The Protocols

Evidence reaches a peer in one of two ways: through the filesystem or over TCP to an
`evidence-daemon`. Both carry the exact same records and objects, and a project can mix
them freely with one remote of each kind. They differ in how you reach the peer and who
controls what gets written.

## The Model: What Travels, and Who Checks It

Regardless of transport, every exchange works the same way.

When you fetch, your project asks for the records of a branch (or of the IDs you named and
everything they depend on) and saves the ones it lacks. The objects those records
reference are fetched when a subject needs them. When you push, your project offers
records one at a time, parents first, and the peer saves each record along with any
objects it lacks.

Records are verified whenever they're read. Any record whose bytes don't hash to its ID is
rejected, as is any record whose parent is missing or belongs to another evidence ID.
Objects are verified against their IDs in the same way. Because the content proves itself,
the transport doesn't need to be trusted for integrity.

```mermaid
sequenceDiagram
  participant You as your project
  participant Peer as peer
  You->>Peer: records of branch main?
  Peer-->>You: record IDs
  You->>Peer: records you lack
  Peer-->>You: records (checked against their IDs)
  You->>Peer: objects named by those records
  Peer-->>You: manifests and chunks (checked against their IDs)
```

*Figure: A fetch. A push runs the same exchange in reverse, with the peer verifying each
record and object.*

## Local Paths

The simplest peer is another directory on the same machine, or on a shared filesystem
every participant mounts (such as NFS or a synced drive). Pass its path as the URL:

```console
$ evidence clone srv/scores rel
Cloned evidence project in /path/to/rel
Received 2 record(s).
restored  scores
restored  summary
$ evidence clone /path/to/srv/scores abs
Cloned evidence project in /path/to/abs
Received 2 record(s).
restored  scores
restored  summary
```

In a remote setting, relative paths are resolved against the project root:

```toml
[remote.origin]
url = "../srv/scores"
```

`evidence clone` stores the absolute path so the clone keeps working regardless of where
you run commands from.

The path must point to an Evidence project—a directory containing `.evidence/`. If it
doesn't, Evidence reports an error:

```console
$ evidence clone ana/data nope
error: not inside an evidence project (no `.evidence` directory in /path/to/ana/data or its parents); run `evidence init`
```

**The pros.** There's nothing to run or install, and access control uses whatever the
filesystem already provides: anyone who can write to the directory can push, and anyone
who can read it can clone. A local path is also the fastest way to pull a colleague's work
directly from their working copy without going through a shared peer.

**The cons.** Everyone needs the filesystem mounted, which is awkward outside the office.
Every participant also has full write access to the peer's files: while Evidence catches
damaged or altered records on read, nothing stops a careless user from deleting files in
the peer.

A local path can point to a working copy as well as a bare peer. Pushing into a working
copy succeeds—the records land in its store, and its next `evidence update` applies them
just as if it had fetched them itself:

```console
$ evidence push ana
Sent 1 record(s) and 2 object part(s).
```

```console
$ evidence update --offline
restored  scores
```

That can be handy between two people who expect it, but it changes someone else's files
the next time they update, which may come as a surprise. For anything shared by more than
two people, use a bare peer.

## TCP

To reach a peer over the network, run `evidence-daemon` for it and connect with a `tcp://`
URL:

```console
$ evidence clone tcp://127.0.0.1:47581 carol
Cloned evidence project in /path/to/carol
Received 2 record(s).
restored  scores
restored  summary
$ evidence -C carol config get remote.origin.url
tcp://127.0.0.1:47581
```

The URL format is `tcp://HOST[:PORT]`, with the port defaulting to `7467`. Fetches compare
fingerprints across ranges of record IDs, so a project that's already mostly up to date
transfers little more than the records it lacks.

**The pros.** Clients need only network access, and the daemon controls what it accepts.
By default it's read-only; when you enable pushes, you choose per branch which client
networks can write, and you can cap how many bytes a client may send. None of that is
possible with a shared directory.

**The cons.** You have to run and supervise a daemon process. More importantly, the
protocol provides no authentication or transport encryption: the daemon identifies clients
only by IP address, and records and plaintext snapshots cross the network unencrypted.
Encrypted material such as replay objects stays encrypted, but the structure of your
project is visible to anyone on the network path. Run the daemon on a trusted network, or
reach it over a tunnel or VPN that provides authentication and encryption.

## Other URLs

Evidence supports no other URL schemes. Any other URL containing `://` is rejected:

```console
$ evidence clone https://example.com/scores web
error: unsupported peer URL `https://example.com/scores`
```

## Choosing

For a small team on one machine or a single shared filesystem, a bare peer accessed by
path is all you need. When people work across different machines, serve that same bare
peer with the daemon. You can even combine both at once: a maintainer can push to the bare
peer through the filesystem while everyone else connects over TCP—which is the exact setup
[Maintaining a Project](../distributed/maintaining.md) builds.
