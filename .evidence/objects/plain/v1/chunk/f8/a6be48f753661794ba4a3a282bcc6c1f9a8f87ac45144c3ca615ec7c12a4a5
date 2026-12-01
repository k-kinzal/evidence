# The Daemon

`evidence-daemon` makes a project reachable over TCP so clients can clone from it, fetch
from it, and—if you allow it—push to it using a `tls://` URL or a loopback `tcp://` URL. It's a separate program, an
[extension](../customizing/extensions.md), installed alongside the CLI:

```sh
cargo install --path crates/evidence-daemon
```

Because it's an extension, you can invoke it as either `evidence daemon` or
`evidence-daemon`.

## The Model: A Gatekeeper, Not an Authority

The daemon serves a single project's records and objects and decides which pushed records
it will store—nothing more. It can't alter a record, because any modification breaks the
match with the record's ID. And storing a record on the server doesn't force any client to
adopt it; each client's own update makes that decision, as
[Maintaining a Project](../distributed/maintaining.md) shows.

In other words, the daemon's policy answers a single question: *whose records may this
peer collect?* By default, the answer is nobody's—the daemon is read-only until you
configure it otherwise.

```mermaid
flowchart LR
  c1["client 127.0.0.1"] -- "fetch" --> d["evidence-daemon"]
  c2["client 192.168.10.7"] -- "push main" --> d
  d -- "allowed by [extensions.daemon.write]?" --> s[("srv/scores (bare)")]
```

*Figure: Every client can fetch. A push is stored only if `[extensions.daemon.write]` permits that
branch from the client's address.*

## Starting the Daemon

Run the daemon in the directory you want to serve, typically the bare peer from
[Bare Peers](bare-peers.md):

```sh
evidence -C srv/scores daemon
```

By default, it listens on `127.0.0.1:7467` and runs in the foreground until interrupted.
Because `127.0.0.1` accepts connections only from the local machine, pass `--listen` to
serve your network:

```sh
evidence -C srv/scores daemon --listen 192.168.10.4:7467
```

In the examples below, the daemon listens on `127.0.0.1:47581`. It reads its configuration
once at startup, so restart it whenever you change any of the settings that follow.

The daemon can serve a working copy as well as a bare peer. Because records pushed to a
working copy are applied on its next update, serve a bare peer unless that behavior is
what you want.

## Cloning and Fetching

Clients interact with the daemon just like any other peer:

```console
$ evidence clone tcp://127.0.0.1:47581 carol
Cloned evidence project in /path/to/carol
Received 2 record(s).
restored  scores
restored  summary
```

The clone's `origin` is set to the TCP URL, so every `evidence update` fetches from the
daemon. If the daemon is unreachable, updates fail until it comes back online or until you
pass `--offline`.

## Read-Only by Default

Suppose Carol records a change and tries to push it:

```console
$ echo "erin,1" >> data/scores.csv
$ evidence update --pin scores
Pinned scores  0 claim(s)
$ evidence push
error: peer: this daemon is read-only
```

Nothing is stored, and Carol's record remains in her own project. She can push it later
once the daemon is configured to accept pushes.

## Allowing Pushes

Push access is configured in the served project under `[extensions.daemon]`. Place these settings in
that project's local configuration file, `.evidence/config.local.toml`, since they belong
to the server rather than the project's shared configuration:

```console
$ cd srv/scores
$ evidence config set --local extensions.daemon.receive true
Set extensions.daemon.receive in /path/to/srv/scores/.evidence/config.local.toml
$ evidence config set --local extensions.daemon.write.main '["127.0.0.1"]'
Set extensions.daemon.write.main in /path/to/srv/scores/.evidence/config.local.toml
$ evidence config set --local 'extensions.daemon.write.*' '[]'
Set extensions.daemon.write.* in /path/to/srv/scores/.evidence/config.local.toml
$ cat .evidence/config.local.toml
[extensions.daemon]
receive = true

[extensions.daemon.write]
main = ["127.0.0.1"]
"*" = []
```

These three settings control who can push and where:

- `receive = true` enables pushes. Without it, the rules below are ignored.
- `[extensions.daemon.write]` maps each branch name to the client addresses allowed to push records
  for that branch. Each entry is an IPv4 or IPv6 address or a CIDR network such as
  `192.168.10.0/24`.
- `"*"` sets the fallback rule for any branch without its own entry. An empty list allows
  no one.

On the command line, write the fallback key as `extensions.daemon.write.*`.

After restarting the daemon, Carol's push succeeds:

```console
$ evidence push
Sent 1 record(s) and 2 object part(s).
```

If Carol tries to push from another branch, the fallback rule takes effect and denies her:

```console
$ evidence branch idea
$ evidence switch idea
Switched to idea.
$ evidence update --pin scores
Pinned scores  0 claim(s)
$ evidence push
error: peer: push to branch idea from 127.0.0.1 is denied
```

A push is checked record by record and always includes the earlier versions the branch
descends from. If any of those earlier versions belong to a branch the client isn't
allowed to write—and the peer doesn't already have them—the push fails with an error
naming that branch. When contributors are only permitted to push topic branches, they
should create the branch before recording anything, as
[Contributing to a Project](../distributed/contributing.md) shows.

## Limiting What Clients Send

Two settings cap how many bytes the daemon accepts, counting both records and object parts
sent by a client:

| Key | Limit | Default |
|-----|-------|---------|
| `extensions.daemon.push_bytes` | per push | 256 MiB |
| `extensions.daemon.peer_bytes` | in total, per client IP address | 4 GiB |

The running total per address is stored in the served project under
`.evidence/distributed/local/daemon/`, with one file per address:

```console
$ cat srv/scores/.evidence/distributed/local/daemon/127.0.0.1
1240
```

Any push that exceeds either limit fails:

```console
$ evidence push
error: peer: daemon push size limit exceeded
```

`peer_bytes` tracks a lifetime total. To give an address a fresh allowance, either raise
the limit or remove its file while the daemon is stopped.

## What the Daemon Checks

For each pushed record, the daemon verifies that its bytes hash to its ID, that it is
well-formed, and that every parent is either already stored or arrived earlier in the same
push. It then requests any objects the record needs that it doesn't already have. An
existing record is never overwritten.

On a network listener each participant authenticates its peer with TLS 1.3. The branch
write rules apply after the handshake. See [The Protocols](protocols.md).

## Stopping the Daemon

The daemon runs until it receives an interrupt—press Ctrl-C in its terminal, or stop it
through your service manager. Any connections in progress are dropped, and a client whose
push was interrupted can simply push again: records that were already stored won't be
sent twice.
