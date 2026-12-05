# evidence daemon

> An extension, installed separately with `cargo install --path crates/evidence-daemon`.
> `evidence daemon ARGS` runs `evidence-daemon ARGS`; see [Extensions](extensions.md).

## Name

evidence-daemon - TCP peer for evidence record and snapshot synchronization

## Synopsis

```text
evidence daemon [(-C | --directory) <directory>] [--listen <address>]
```

## Description

Serves a single project over TCP until interrupted so that other worktrees can use it as
a peer. The served project is the one containing `directory`; it may be a bare peer
(created with `evidence init --bare`) or a worktree. Other projects connect to it using
the URL `tls://HOST[:PORT]`—configured as `remote.NAME.url` or passed to
[evidence clone](evidence-clone.md)—with port `7467` as the default.

The daemon serves only the ledger: the records in `.evidence/distributed/` and the
objects in the project's store. It does not read or modify the worktree, run productions,
or resolve conflicts. Connected peers can:

- *Fetch*: Request the records of a branch (optionally limited to specific evidence IDs
  and their dependencies) and download them along with any objects they reference. Peers
  compare record sets using fingerprints of record ID ranges so that only missing records
  are transferred. This is used by [evidence update](evidence-update.md) and
  `evidence clone`.
- *Push*: Offer records and their objects, as performed by
  [evidence push](evidence-push.md). Pushes are refused unless allowed by configuration
  (see [Configuration](#configuration)).

Network listeners require mutual TLS 1.3. Configure each participant with the PEM paths
in `EVIDENCE_TLS_CA`, `EVIDENCE_TLS_CERT` and `EVIDENCE_TLS_KEY`. Clients verify the
server name. A loopback listener without an identity accepts local `tcp://` connections.
Connected peers can fetch shared records and objects. Opening confidential content
requires the grant recorded by its author.

When a record is offered, the daemon checks that pushes are enabled and decodes and
validates its canonical bytes. It then looks up the record before checking the
client's branch write permission. If an unauthorized client offers an existing
record, the daemon acknowledges it without changes. For a permitted push, the
daemon validates the causal edges and requests the missing object parts, including
parts still missing for an existing record.

Connections share a verified record inventory. Incoming records extend the inventory,
and changes made by other writers invalidate the cached inventory.
Configuration is read once at startup; restart the daemon after modifying it. At most 32
connections are served concurrently. Additional connections receive a busy error. A connection idle
for 30 seconds is closed, and no single message may exceed 16 MiB.

The daemon logs at the `warn` level to standard error. Set `EVIDENCE_LOG` (for example,
`EVIDENCE_LOG=debug`) to adjust the filter; completed peer sessions are logged at
`debug`.

## Options

`-C <directory>`, `--directory <directory>`
: The worktree or bare peer to serve, or any directory inside it. Defaults to the current
  directory. `evidence -C DIR daemon` has the same effect, because the core runs the
  extension in `DIR`.

`--listen <address>`
: The address and port to listen on. Defaults to `127.0.0.1:7467`. Use a specific
  interface address, such as `192.168.10.4:7467`, to serve a network.

`-h`, `--help`; `-V`, `--version`
: Print help or the version.

## Configuration

These keys are read from the served project's configuration layers (see
[evidence config](evidence-config.md)). Place them in the local layer
(`.evidence/config.local.toml`), which is not shared through Git.

`extensions.daemon.receive`
: Set to `true` to accept pushes from the addresses listed in `extensions.daemon.write`. Defaults to
  `false`, in which case the daemon is read-only and refuses every push with
  `this daemon is read-only`.

`extensions.daemon.write.BRANCH`
: A list of IP addresses and CIDR ranges permitted to push records for branch `BRANCH`,
  such as `["127.0.0.1", "192.168.10.0/24", "fd00::/8"]`. The key `"*"` applies to every
  branch without its own entry. A branch with an explicit entry—even an empty list—does
  not fall back to `"*"`. An IPv4 rule matches only IPv4 clients and an IPv6 rule matches
  only IPv6 clients, so `"::1"` does not admit `127.0.0.1`; a prefix length of `0` matches
  every client of that address family. An invalid address or branch name prevents the
  daemon from starting.

`extensions.daemon.push_bytes`
: Maximum number of bytes accepted in pushes over a single connection. Defaults to
  256 MiB.

`extensions.daemon.peer_bytes`
: Maximum total bytes accepted from a single IP address. Totals are stored in
  `.evidence/distributed/local/daemon/` and persist across restarts. Defaults to 4 GiB.

For example, in `.evidence/config.local.toml` of the served project:

```toml
[extensions.daemon]
receive = true

[extensions.daemon.write]
main = ["127.0.0.1", "192.168.10.0/24"]
"*" = []
```

## Output

On success, the daemon prints nothing. Startup errors are printed to standard error.
Session errors are returned to the client, which reports them as `error: peer: MESSAGE`.

## Exit Status

The daemon runs until interrupted. It exits with a non-zero status if the directory does
not exist or is not inside a project, if the configuration is invalid, or if the listen
address cannot be bound.

## Examples

Serve a bare peer on the loopback interface and clone from it:

```console
$ evidence -C srv daemon --listen 127.0.0.1:52941
```

```console
$ evidence clone tcp://127.0.0.1:52941 reader
Cloned evidence project in /path/to/reader
Received 2 record(s).
restored  notes
```

The clone records `remote.origin.url = "tcp://127.0.0.1:52941"` in its local
configuration.

A worktree can be served in the same way:

```console
$ evidence daemon -C author --listen 127.0.0.1:52942
```

Pushing to a daemon that is not configured to accept pushes fails:

```console
$ evidence push
error: peer: this daemon is read-only
```

Allow pushes to the `release` branch only, then attempt to push `main`:

```toml
[extensions.daemon]
receive = true

[extensions.daemon.write]
release = ["127.0.0.1"]
```

```console
$ evidence push
error: peer: push to branch main from 127.0.0.1 is denied
```

Add a fallback rule for every other branch with a deliberately small `push_bytes = 100`:

```toml
[extensions.daemon]
receive = true
push_bytes = 100

[extensions.daemon.write]
release = ["127.0.0.1"]
"*" = ["127.0.0.0/8"]
```

```console
$ evidence push
error: peer: daemon push size limit exceeded
```

With `push_bytes = 1000000` and the daemon restarted, the same push succeeds, and a
second push has nothing left to send:

```console
$ evidence push
Sent 1 record(s) and 2 object part(s).
$ evidence push
Sent 0 record(s) and 0 object part(s).
```

An IPv6 rule does not admit an IPv4 client, even on the same machine:

```toml
[extensions.daemon]
receive = true

[extensions.daemon.write]
main = ["::1"]
```

```console
$ evidence push
error: peer: push to branch main from 127.0.0.1 is denied
```

## See Also

[The Daemon](../book/server/daemon.md), [The Protocols](../book/server/protocols.md),
[Bare Peers](../book/server/bare-peers.md), [The Ledger](../book/internals/ledger.md),
[evidence push](evidence-push.md), [evidence clone](evidence-clone.md),
[evidence update](evidence-update.md), [evidence config](evidence-config.md)
