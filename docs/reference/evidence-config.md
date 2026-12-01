# evidence config

## Name

evidence-config - Inspect or change configuration

## Synopsis

```text
evidence config list [--show-origin]
evidence config get <KEY>
evidence config set [--global | --local] <KEY> <VALUE>
evidence config path
```

## Description

Reads and writes configuration for the current project, or only the global configuration
when run outside a project.

Configuration is merged from built-in defaults, three TOML files, and the environment.
Each layer overrides the preceding ones:

| Order | Layer | File |
|-------|-------|------|
| 1 | global | `$EVIDENCE_CONFIG_DIR/config.toml`, else `$XDG_CONFIG_HOME/evidence/config.toml`, else `~/.config/evidence/config.toml` |
| 2 | project | `.evidence/config.toml`, shared with the project |
| 3 | local | `.evidence/config.local.toml`, private to this worktree and ignored by Git |
| 4 | environment | `EVIDENCE_<SECTION>__<KEY>` variables |

The default global configuration uses `$XDG_CONFIG_HOME` when set.
An environment variable is read only if its first segment names a valid configuration
section (`USER`, `EXECUTION`, `STORE`, `DISCOVERY`, `COVERAGE`, `REMOTE`, `BRANCH`,
`DAEMON`, or `GC`), with `__` separating key segments. For example,
`EVIDENCE_EXECUTION__JOBS=8` sets `execution.jobs`, and `EVIDENCE_USER__NAME=Ada` sets
`user.name`. Outside a project, only the global file and the environment are read.

A key is the dotted path of a value in the TOML files, such as `user.name`,
`execution.jobs`, or `remote.origin.url`. Each command reads the merged configuration once
at startup; [evidence daemon](evidence-daemon.md) reads it when the daemon starts. Every
file is validated: an unknown section, unknown key, or value of the wrong type causes
commands that load configuration to fail ([evidence status](evidence-status.md) reports it
as a diagnostic instead).

## Commands

`list`
: Print every explicitly set value, one per line, sorted by key, in `KEY = VALUE` format
  with JSON value notation. Values left at their built-in defaults are omitted.

`get <KEY>`
: Print the merged value of `KEY`. Strings are printed without quotes, numbers and
  booleans as-is, and arrays or tables as compact JSON. If `KEY` has no explicit value
  (unset, left at its default, or nonexistent), `get` prints nothing and exits with `1`.
  Specifying a table key such as `execution` prints the entire table.

`set <KEY> <VALUE>`
: Write `KEY = VALUE` to a single configuration file: the project file by default, the
  global file with `--global`, or the local file with `--local`. `VALUE` is parsed as a
  TOML literal when valid (`4`, `true`, `"text"`, or `["a", "b"]`); any other input, such
  as `Ada` or `../peer`, is stored as a string. Dotted keys create any missing parent
  tables. The file is created if it does not exist, and existing comments and formatting
  are preserved. Before writing, `set` validates the resulting configuration; if
  validation fails, it prints the error and leaves the file unchanged. Outside a project,
  `set` requires `--global`.

`path`
: Print each configuration layer and its file path. Outside a project, only the global
  layer is printed.

## Options

`--show-origin`
: For `list`: append `# LAYER (FILE)` after each value, identifying the source file.

`--global`
: For `set`: write to the global file. Required outside a project. Cannot be combined with
  `--local`.

`--local`
: For `set`: write to `.evidence/config.local.toml`. Use for settings that should not be
  shared through Git, such as peer URLs (`remote.NAME.url`) and daemon permissions.

`KEY`
: Dotted configuration key.

`VALUE`
: TOML value or bare string.

See [Global Options](setup.md#global-options).

## Configuration

The table below lists all supported keys. See the
[Configuration File](guides/config-file.md) guide for complete details.

| Key | Default | Used by |
|-----|---------|---------|
| `user.name` | unset | Author of records (`log`), `pinned_by` of pins |
| `execution.jobs` | number of CPUs | `update --jobs` default |
| `execution.timeout` | none | Timeout of each production command, such as `"10m"` |
| `store.encryption` | `true` | Encryption of new snapshots and metadata |
| `store.path` | `.evidence/objects` | Location of the object store |
| `discovery.ignore` | `[]` | Gitignore-style patterns skipped when finding evidence files |
| `extensions.assess.coverage.broad_share` | `0.5` | [evidence assess](evidence-assess.md) |
| `extensions.assess.coverage.broad_min_lines` | `40` | [evidence assess](evidence-assess.md) |
| `remote.NAME.url` | none | Peers for `update`, `push`, `switch`, `merge`, `resolve`, and `revert` |
| `branch.NAME.remote` | none | Upstream of branch `NAME` |
| `extensions.daemon.receive`, `extensions.daemon.write.BRANCH`, `extensions.daemon.push_bytes`, `extensions.daemon.peer_bytes` | see [evidence daemon](evidence-daemon.md) | [evidence daemon](evidence-daemon.md) |
| `gc.auto` | `false` | Periodic `gc` after `update` |

## Output

`set` prints `Set KEY in FILE`. `path` prints one line per layer as `LAYER  FILE`,
followed by `(not present)` when the file does not exist.

With `--json`:

| Command | Key | Value |
|---------|-----|-------|
| `list` | `config` | An array of objects with `key`, `value`, and `origin` |
| `get` | `value` | The value as JSON |
| `set` | `config` | An object with `key` and the path written in `path` |
| `path` | `files` | An array of objects with `layer`, `path`, and `exists` |

## Exit Status

`0` on success. `1` when `get` finds no value. `2` when a value is invalid, the resulting
configuration fails validation, `set` is invoked outside a project without `--global`, or
a configuration file cannot be read.

## Examples

Set a global author name for all projects. It is recorded as the author of new versions.

```console
$ evidence config set --global user.name "Ada"
Set user.name in /path/to/.config/evidence/config.toml
```

Configure a peer for this worktree only. Relative paths are resolved against the project
root when the peer is used.

```console
$ evidence config set --local remote.origin.url ../peer
Set remote.origin.url in /path/to/alice/.evidence/config.local.toml
```

Set values of different types and read them back. Arrays and tables are formatted as JSON.

```console
$ evidence config set execution.jobs 4
Set execution.jobs in /path/to/c/.evidence/config.toml
$ evidence config set execution.timeout 10m
Set execution.timeout in /path/to/c/.evidence/config.toml
$ evidence config set discovery.ignore '["vendor/"]'
Set discovery.ignore in /path/to/c/.evidence/config.toml
$ cat .evidence/config.toml
[execution]
jobs = 4
timeout = "10m"

[discovery]
ignore = ["vendor/"]
$ evidence config get discovery.ignore
["vendor/"]
$ evidence config get execution
{"jobs":4,"timeout":"10m"}
```

Inspect which file supplies each value. Here the project file overrides the global
`user.name`.

```console
$ evidence config list --show-origin
discovery.ignore = ["vendor/"]  # project (/path/to/c/.evidence/config.toml)
execution.jobs = 4  # project (/path/to/c/.evidence/config.toml)
execution.timeout = "10m"  # project (/path/to/c/.evidence/config.toml)
user.name = "Grace Hopper"  # project (/path/to/c/.evidence/config.toml)
```

Environment variables override every configuration file.

```console
$ EVIDENCE_USER__NAME=Env evidence config get user.name
Env
```

Invalid keys and values are rejected before anything is written.

```console
$ evidence config set foo.bar 1
error: configuration: TOML parse error at line 1, column 2
  |
1 | [foo]
  |  ^^^
unknown field `foo`, expected one of `user`, `execution`, `store`, `discovery`, `coverage`, `remote`, `branch`, `daemon`, `gc`
$ evidence config set execution.jobs notanumber
error: configuration: TOML parse error at line 2, column 8
  |
2 | jobs = "notanumber"
  |        ^^^^^^^^^^^^
invalid type: string "notanumber", expected usize
```

Querying a key without a value exits with `1`, which scripts can check.

```console
$ evidence config get gc.auto; echo $?
1
```

Show all configuration file paths and whether they exist.

```console
$ evidence config path
global   /path/to/.config/evidence/config.toml
project  /path/to/c/.evidence/config.toml
local    /path/to/c/.evidence/config.local.toml  (not present)
```

`status` continues working with an invalid file and reports it as a diagnostic, whereas
other commands refuse to run.

```console
$ printf '[execution]\njobs = "x"\n' > .evidence/config.local.toml
$ evidence status
error[config] .evidence/config.local.toml /execution/jobs: "x" is not of type "integer"
error[config]: invalid type: found string "x", expected usize for key "default.execution.jobs" in .evidence/config.local.toml TOML file
$ evidence update
error: configuration: invalid type: found string "x", expected usize for key "default.execution.jobs" in .evidence/config.local.toml TOML file
```

## Files

`$EVIDENCE_CONFIG_DIR/config.toml` or `~/.config/evidence/config.toml`
: Global configuration file.

`.evidence/config.toml`
: Project configuration file.

`.evidence/config.local.toml`
: Local configuration file.

## See Also

[Evidence Configuration](../book/customizing/configuration.md),
[First-Time Setup](../book/getting-started/first-time-setup.md),
[Configuration File](guides/config-file.md), [Global Options](setup.md#global-options)
