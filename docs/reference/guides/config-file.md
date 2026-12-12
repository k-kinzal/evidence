# Configuration File

## Name

config.toml - configuration of the `evidence` command

## Synopsis

```text
$EVIDENCE_CONFIG_DIR/config.toml             global layer, when EVIDENCE_CONFIG_DIR is set
$XDG_CONFIG_HOME/evidence/config.toml        global layer, when XDG_CONFIG_HOME is set
~/.config/evidence/config.toml               global layer, otherwise
<project>/.evidence/config.toml              project layer
<project>/.evidence/config.local.toml        local layer
EVIDENCE_<SECTION>__<KEY>=<value>            environment
```

## Description

`evidence` reads its configuration from TOML files in three layers and from environment
variables. Each layer accepts the same keys; a key set in a later layer overrides the same
key in an earlier one. The JSON Schema for these files is `schemas/config.schema.json` in
the Evidence repository (`$id`: `https://evidence-cli.github.io/schemas/config.schema.json`),
generated from the Rust types `evidence` reads. Every key in the schema is described under
[Variables](#variables).

The configuration controls how *this* machine and worktree run Evidence: how many jobs run
in parallel, which peers are configured, which user identity is recorded, and whether new
snapshots are encrypted. What a subject is and how it is produced belong in its
[evidence file](evid-format.md), not here. See
[Evidence Configuration](../../book/customizing/configuration.md) for a tour.

### Layers

| Layer | File | Use it for |
|---|---|---|
| global | `$EVIDENCE_CONFIG_DIR/config.toml` if `EVIDENCE_CONFIG_DIR` is set; otherwise `$XDG_CONFIG_HOME/evidence/config.toml`; otherwise `~/.config/evidence/config.toml` | Settings for one user across projects, such as `user.name`. |
| project | `.evidence/config.toml` in the project root | Settings shared by everyone working on the project. Commit this file with the project. |
| local | `.evidence/config.local.toml` in the project root | Settings for one worktree, such as peers. `.evidence/.gitignore` lists it, so Git does not commit it. |

Values are merged in this order: built-in defaults, global, project, local, and
environment. Tables are merged key by key, so a local file that sets only
`execution.timeout` keeps `execution.jobs` from the project file. Outside a project, only
the defaults, the global file, and the environment apply. A bare peer reads the same
layers from its own `.evidence/` directory; this is where the
[`extensions.daemon.*`](#extensionsdaemonreceive) keys of a served peer belong.

`evidence clone` writes the peer it cloned from as `remote.origin.url` in the new
worktree's local layer.

### Environment Variables

A variable whose name is `EVIDENCE_` followed by a dotted key, with `__` separating the
parts, sets that key and overrides every file. For example, `EVIDENCE_EXECUTION__JOBS=8`
sets `execution.jobs` to `8`. Only keys in the sections listed under
[Variables](#variables) are read this way, so variables such as `EVIDENCE_LOG` (logging)
and `EVIDENCE_CONFIG_DIR` are not configuration keys. Values are parsed as TOML when
possible.

### Reading and Writing Values

```sh
evidence config list                        # every key a layer sets
evidence config list --show-origin          # with the layer and file of each value
evidence config get execution.jobs          # one value
evidence config set execution.jobs 4        # write to .evidence/config.toml
evidence config set --local remote.team.url /mnt/shared/evidence-peer
evidence config set --global user.name "Ada Lovelace"
evidence config path                        # the file of each layer
```

`config set` writes to the project file by default, to `.evidence/config.local.toml` with
`--local`, and to the global file with `--global`. Outside a project, only `--global`
works. The value is parsed as TOML when possible (`4`, `true`, `["drafts/"]`, `"10m"`) and
treated as a string otherwise. Existing formatting and comments in the file are preserved.
A value of the wrong type or an unknown key is rejected before anything is written:

```console
$ evidence config set execution.jobs '"four"'
error: configuration: TOML parse error at line 3, column 8
  |
3 | jobs = "four"
  |        ^^^^^^
invalid type: string "four", expected usize
```

`config get KEY` prints the value and exits with `0`; it prints nothing and exits with `1`
when no layer sets the key. `config list` prints only keys that are explicitly set; a key
using its built-in default, such as `extensions.assess.coverage.broad_share`, is not listed until a layer
sets it. With `--json`, `config list` prints `{"config": [{"key": …, "value": …, "origin": …}, …]}`.

`config path` prints each layer's file and whether it exists:

```console
$ evidence config path
global   /home/ada/.config/evidence/config.toml  (not present)
project  /work/triage/.evidence/config.toml
local    /work/triage/.evidence/config.local.toml
```

See [evidence config](../evidence-config.md).

### Showing Origins

`config list --show-origin` appends the source of each value: its layer and file.

```console
$ evidence config list --show-origin
discovery.ignore = ["drafts/","*.tmp"]  # project (/work/triage/.evidence/config.toml)
execution.jobs = 4  # project (/work/triage/.evidence/config.toml)
execution.timeout = "10m"  # local (/work/triage/.evidence/config.local.toml)
remote.team.url = "/mnt/shared/evidence-peer"  # local (/work/triage/.evidence/config.local.toml)
user.name = "Ada Lovelace"  # global (/home/ada/.config/evidence/config.toml)
```

Use it when a value is not what you expect; the origin identifies the file to edit.

### Validation

Every layer is checked against the schema. Unknown keys, values of the wrong type, and
values outside the schema's ranges are reported by `evidence status` as `config`
diagnostics:

```console
$ evidence status
error[config] .evidence/config.local.toml /execution: Additional properties are not allowed ('jobz' was unexpected)
```

Unknown keys, values of the wrong type, values outside the permitted ranges, and
invalid durations can prevent a command from loading configuration. A command that
cannot load it exits with status `2` and reports a configuration error. Use
`evidence config path` to locate the layers even when configuration is invalid.
Use `evidence config set --local KEY VALUE` to repair a value in the local layer.
For other layers, choose `--global` or the default project layer. The resulting
file must pass validation before it replaces the original. Edit the file found
with `config path` to remove an unknown key or repair invalid TOML syntax.

## Variables

### user.name

String, no default. Your name, recorded as the self-reported author of the
[records](glossary.md#record) you create and shown by `evidence log`. Like every record
timestamp and author, it is self-reported: it indicates who claims to have created the
record, not verified identity. Set it in the global layer:

```console
$ evidence config set --global user.name "Ada Lovelace"
$ evidence update --pin pub
$ evidence log pub
sha256:067118c59a88 pin  2026-11-28T07:01:53.94486Z  Ada Lovelace  subject  sha256:b39c29d57bdd
```

Read by every command that creates records: `evidence update` (including `--pin`), `evidence branch` when it creates a branch, `evidence resolve`, and `evidence revert`.

### execution.jobs

Integer, defaults to the number of CPUs. The maximum number of pieces of knowledge `evidence update` runs
in parallel; they still run in dependency order. `evidence update --jobs N` overrides it
for a single run, and `0` is treated as `1`.

Read by `evidence update` and by `evidence clone`, which runs an update in the new worktree.

### execution.timeout

[Duration](evid-format.md#durations), no default. The time limit for a single command:
a command's `run`, a `reproduce.locate` command, `reproduce.run`, or a `verify` check.
A command's or `verify`'s own `timeout` overrides it. A command that exceeds the limit is
terminated and the run is recorded as failed (`` `python3` did not finish within 1s ``).
Without this setting and without a `timeout` in the evidence file, commands have no time
limit.

Read by `evidence update` and `evidence clone`.

### store.path

String, defaults to `.evidence/objects`. The directory for the snapshot object store. A
relative path is resolved against the project root. The directory receives its own
`.gitignore` for the parts local to the worktree.

Read by every command that reads or writes snapshots: `update`, `status`, `log`, `diff`, `revert`, `merge`, `resolve`, `push`, `clone`, `gc`, and extensions such as `evidence assess`.

### store.encryption

Boolean, defaults to `true`. Controls whether newly written snapshots and managed metadata
are encrypted. When `true`, each subject's storage follows its
[`visibility`](evid-format.md#visibility) policy and its dependencies: confidential and
unknown-origin content is encrypted, and plaintext is used only when every dependency
allows it. When `false`, every new snapshot is stored unencrypted in the local object
store, including state and history, and requesting `visibility = "confidential"` or
depending on a confidential or unknown source fails before adoption. This setting applies
only to new writes. Disable it only for projects without confidential content. See
[Storage Policy](../../book/customizing/storage-policy.md) and
[Snapshot Encryption](../../book/internals/encryption.md).

Read by every command that writes snapshots, state, or history: `update`, `revert`, `merge`, `resolve`, `clone`, and `evidence assess verify --record` when freezing snapshots.

### discovery.ignore

Array of strings, defaults to `[]`. Additional gitignore-style patterns of paths to skip
when discovering evidence files, relative to the project root. These patterns are combined
with `.evidenceignore` files; hidden files and directories are always skipped. An invalid
pattern produces an error naming it (`` discovery.ignore `…`: … ``).

```console
$ evidence config set discovery.ignore '["drafts/"]'
```

With this setting, `drafts/a.md.evid` is excluded from the project. See
[Where Evidence Files Live](evid-format.md#where-evidence-files-live).

Read by every command that loads the project's evidence files, including `update`, `status`, `graph`, `evidence assess`, and `evidence wiki`.

### extensions.assess.coverage.broad_share

Number from `0.0` to `1.0`, defaults to `0.5`. A claim range or reference selection that
covers more than this share of a file's non-blank lines is *broad*. A single claim backing
a whole document, or a single reference citing a whole document, increases coverage
without showing which part supports what; broad ranges are therefore reported separately
and excluded from *narrow* coverage.

Read by `evidence assess coverage` and `evidence assess verify`, which report broad ranges and narrow coverage. Other policy keys under `extensions.assess.coverage` (`enabled`, `min`, `narrow_min`, `disallow_broad`) and `extensions.assess.decision` (`enabled`, `provider`, `model`, `endpoint`, `questions_per_request`, `allow_partial`) configure [`evidence assess verify`](../evidence-assess.md#configuration).

### extensions.assess.coverage.broad_min_lines

Integer, defaults to `40`. Files with fewer non-blank lines are never considered broad,
because selecting all of a short file is still precise. With the default, a claim covering
8 of 10 lines is not broad; with `extensions.assess.coverage.broad_min_lines = 5`, it is:

```console
$ evidence assess coverage --broad
broad: a range over 50% of the counted lines of a file of at least 5 lines
  broad r#all  r#1-8  8/10 lines (80%)
  broad r#all  src#1-10  10/10 lines (100%)
2 broad range(s)
```

See [Coverage](../../book/tools/coverage.md) and [evidence assess](../evidence-assess.md).

Read by `evidence assess coverage` and `evidence assess verify`.

### remote.\<name\>.url

String, required for each remote. The location of the peer named `<name>`: a path relative
to the project root, an absolute path, or `tls://HOST[:PORT]` for a peer served by
[`evidence daemon`](../evidence-daemon.md) (default port `7467`). `evidence push NAME`
sends to it, `evidence update` fetches from all configured peers unless `--offline` is
given, and `evidence push` without a name uses the sole remote when exactly one is
configured. Peers usually belong in the local layer, since another worktree may reach the
same peer at a different path:

```sh
evidence config set --local remote.team.url /mnt/shared/evidence-peer
evidence config set --local remote.server.url tls://192.168.10.4:7467
```

See [Working with Peers](../../book/basics/working-with-peers.md) and
[The Protocols](../../book/server/protocols.md).

Read by every command that contacts peers: `evidence update` (unless `--offline`), `evidence update --pin`, `evidence switch`, `evidence merge`, `evidence resolve`, `evidence revert`, and `evidence push`. `evidence clone` writes it.

### branch.\<name\>.remote

String, no default. The upstream of branch `<name>`: the name of a configured remote.
When set, records of that branch received from other peers advance the branch only if they
were observed through this remote; records created in this worktree always count. Use it
when one peer, such as a team's bare peer, is authoritative for the branch:

```toml
[branch.main]
remote = "team"
```

See [Branch Management](../../book/branching/branch-management.md).

Read whenever Evidence resolves the current versions of a branch, including `evidence update`, `evidence status`, `evidence log`, `evidence branch`, `evidence switch`, `evidence merge`, `evidence resolve`, `evidence revert`, and `evidence push`.

### extensions.daemon.receive

Boolean, defaults to `false`. Controls whether `evidence daemon` accepts pushes. The daemon
reads `extensions.daemon.*` keys from the configuration of the directory it serves; without
`receive = true`, it is read-only and refuses every push:

```text
error: peer: this daemon is read-only
```

Read by `evidence daemon` when it starts.

### extensions.daemon.write.\<branch\>

Array of strings, no default. The IP addresses and CIDR ranges allowed to push to branch
`<branch>` when `extensions.daemon.receive` is `true`. The `"*"` entry is the fallback for unlisted
branches, and an empty array allows no one. A push to a branch not allowed by any rule is
refused:

```toml
[extensions.daemon]
receive = true

[extensions.daemon.write]
main = ["127.0.0.1", "192.168.10.0/24"]
"*" = []
```

```text
error: peer: push to branch feat from 127.0.0.1 is denied
```

An address that is not a valid IP address or CIDR range is an error when the daemon
starts. See [The Daemon](../../book/server/daemon.md).

Read by `evidence daemon` when it starts.

### extensions.daemon.push_bytes

Integer, defaults to `268435456` (256 MiB). The maximum number of bytes the daemon accepts
in a single push.

Read by `evidence daemon` when it starts.

### extensions.daemon.peer_bytes

Integer, defaults to `4294967296` (4 GiB). The maximum cumulative number of bytes the
daemon accepts from one IP address.

Read by `evidence daemon` when it starts.

### gc.auto

Boolean, defaults to `false`. Controls whether `evidence update` also verifies the object
store and collects eligible objects, as [`evidence gc`](../evidence-gc.md) does. It is
checked after every non-dry-run `evidence update` and runs only when the worktree holds at
least 1024 records and no collection (automatic or via `evidence gc`) has run in the last
24 hours.

Read by `evidence update`.

## Examples

A project file shared through Git, a local file with this worktree's peers, and a global
file with your identity:

```toml
# .evidence/config.toml
[execution]
jobs = 4
timeout = "10m"

[store]
encryption = true

[discovery]
ignore = ["drafts/", "*.tmp"]

[extensions.assess.coverage]
broad_share = 0.5
broad_min_lines = 40

[branch.main]
remote = "team"

[gc]
auto = false
```

```toml
# .evidence/config.local.toml
[remote.team]
url = "/mnt/shared/evidence-peer"

[remote.server]
url = "tcp://192.168.10.4:7467"
```

```toml
# ~/.config/evidence/config.toml
[user]
name = "Ada Lovelace"
```

A bare peer served over TCP that accepts pushes to `main` from one network:

```toml
# /srv/evidence/.evidence/config.toml
[extensions.daemon]
receive = true
push_bytes = 268435456
peer_bytes = 4294967296

[extensions.daemon.write]
main = ["192.168.10.0/24"]
"*" = []
```

## Files

Extensions may maintain their own configuration files. `evidence wiki init` creates
`.evidence-wiki/wiki.toml`, which `evidence-wiki` reads and which is not part of this schema;
see [evidence wiki](../evidence-wiki.md).

## See Also

[evidence config](../evidence-config.md), [Evidence File Format](evid-format.md),
[Glossary](glossary.md), [First-Time Setup](../../book/getting-started/first-time-setup.md)
