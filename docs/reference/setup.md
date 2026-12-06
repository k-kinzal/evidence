# Setup and Config

Create a project and inspect or change its configuration. This page also documents behavior
shared by every built-in command: global options, environment variables, exit codes,
project discovery, locking, and the files under `.evidence/`.

| Command | Description |
|---------|-------------|
| [evidence init](evidence-init.md) | Create `.evidence/` in a directory, or initialize a bare peer |
| [evidence config](evidence-config.md) | List, get, or set configuration values, and show configuration file paths |

## Global Options

Every built-in command accepts these options, either before or after the command name.

`-C <DIR>`, `--directory <DIR>`
: Run as if `evidence` were started in `DIR`. The directory must exist and is resolved to
  an absolute path before any other step. Project discovery starts there, and relative path
  arguments (targets, `init PATH`, and `clone REMOTE DESTINATION`) are resolved against it.
  For an extension, `DIR` becomes the working directory of the extension process.

`--json`
: Print the result as a single JSON object on standard output instead of text. Every object
  has the form `{"version": 1, "<key>": <result>}`, where `version` is the format version
  and `<key>` names the result (`update`, `status`, `log`, and so on; each command page
  lists its key). Empty fields are often omitted. When a command fails, it prints nothing
  to standard output and writes `{"version": 1, "error": {"message": "..."}}` to standard
  error. The argument parser reports command-line syntax errors as plain text.

`--color <WHEN>`
: Control colored text output. `auto` (the default) enables color when writing to a
  terminal unless `NO_COLOR` is set; `always` enables color even when output is piped;
  `never` disables color. JSON output is never colored.

`-v`, `--verbose`
: Increase log verbosity on standard error. The default level is `warn`; `-v` selects
  `info`, `-vv` selects `debug`, and `-vvv` or more selects `trace`. Ignored when
  `EVIDENCE_LOG` is set.

`-h`, `--help`
: Print help and exit. `-h` prints a summary, and `--help` prints the full help.

`-V`, `--version`
: Print the version and exit.

Arguments after an extension name are passed to the extension. Of the global options above,
only `-C` affects an extension (by setting its working directory); `--json`, `--color`, and
`-v` given before the extension name are accepted by `evidence` but not forwarded. See
[Extensions](extensions.md).

## Environment

`EVIDENCE_LOG`
: A log filter in `tracing` syntax, such as `debug`, `info`, or `warn`. When set and valid,
  it overrides the level selected with `-v`. Logs are written to standard error.

`EVIDENCE_CONFIG_DIR`
: Directory containing the global configuration file `config.toml`. When unset, `evidence`
  uses `$XDG_CONFIG_HOME/evidence/config.toml`, or `~/.config/evidence/config.toml` if
  `XDG_CONFIG_HOME` is unset.

`EVIDENCE_<SECTION>__<KEY>`
: Override a configuration value. Convert the dotted key to uppercase and join its segments
  with `__`; for example, `EVIDENCE_EXECUTION__JOBS=8` sets `execution.jobs`. Environment
  variables take precedence over all configuration files. See
  [evidence config](evidence-config.md).

`NO_COLOR`
: When set, `--color auto` produces no color.

## Exit Status

Built-in commands share these exit codes:

`0`
: The command completed with no conditions it treats as failures.

`1`
: The command completed but reported a failure in its result: a production failed, an
  update left a conflict or a local edit in the way, a pin could not be recorded, a merge
  left issues, `gc` found a corrupt object, or `config get` found no value. Each command
  page lists its specific cases. [evidence status](evidence-status.md) never exits with `1`;
  it reports problems in its output.

`2`
: The command could not run: invalid arguments, no project found, an unreachable peer, a
  refused operation, a held lock, or invalid configuration.

When invoking an extension via `evidence NAME`, `evidence` exits with the extension's
status. If `evidence-NAME` cannot be started, `evidence` exits with `2`.

## Project Discovery

Every command except `init` and `clone` operates on a project. `evidence` locates the
project by searching for a `.evidence/` directory in the current directory (or `-C DIR`)
and then in each parent directory; the nearest match wins. Outside a project, commands fail
with:

```text
error: not inside an evidence project (no `.evidence` directory in DIR or its parents); run `evidence init`
```

`evidence config` also works outside a project, operating on the global file only.

Inside a project, `evidence` discovers evidence files (`*.evid`) by walking the project
root. Hidden directories such as `.evidence/` are skipped, and `discovery.ignore` adds
gitignore-style patterns of paths to exclude.

## Locking and Recovery

Commands that modify the project hold an exclusive lock on `.evidence/lock` for their
duration: `update` (except a `--dry-run` that contacts no peers), `update --pin`,
`branch NAME`, `branch --delete`, `switch`, `merge`, `resolve`, `revert`, and `gc`. A
second command that requires the lock does not wait; it fails immediately with:

```text
error: another `evidence` process is modifying this project (lock: PATH)
```

Changes spanning multiple files are adopted atomically through a journal in
`.evidence/journal/`. New versions are staged first, a commit marker is written, and only
then are the files moved into place. A command that stops before the commit marker leaves
every file untouched; one that stops after the marker is completed by the next command that
acquires the lock, before that command performs any other work. Read-only commands such as
`status` only report the pending adoption.

## Project Files

`evidence init` creates only `.evidence/`. The remaining files and directories appear when
first needed.

| Path | Ignored by Git | Contents |
|------|----------------|----------|
| `config.toml` | no | Project configuration |
| `config.local.toml` | yes | Local configuration for this worktree |
| `distributed/heads/` | no | Selected revisions per evidence ID and branch line |
| `objects/public/`, `objects/confidential/` | no | Shared public snapshots and confidential recovery manifests and pins that a fresh checkout can restore |
| `objects/blob/`, `objects/tree/`, `objects/sealed/`, `objects/tmp/` | yes | Local object store |
| `distributed/records/` | no | Ledger records, one file per content address |
| `distributed/branches/` | no | Immutable branch creation manifests |
| `distributed/local/` | yes | Local ledger index, peer receipts and last verification result |
| `private/worktree.sqlite` | yes | Applied versions, local history and worktree state |
| `private/` | yes | Project key for encrypted snapshots |
| `journal/`, `cache/`, `tmp/`, `lock` | yes | Working state |
| `bare` | no | Marks a bare peer |
| `.gitignore`, `.gitattributes` | no | Keep local files out of Git and keep shared objects byte-exact |

All paths are relative to `.evidence/`. The first command that writes to the project
creates `.gitignore` and `.gitattributes`. Keep `.evidence/private/` with the worktree;
without it, encrypted snapshots and history cannot be read. See
[Evidence in a Git Repository](../book/git/evidence-in-git.md) and
[Objects](../book/internals/objects.md).

## Introspection

These flags support shell completion. Each prints one name per line and exits with `0`.

`evidence --list-cmds`
: Built-in commands and every executable named `evidence-NAME` found on `PATH`, listed as
  `NAME`.

`evidence --list-cmds=builtins`
: Built-in commands only.

`evidence COMMAND --list-cmds`
: Subcommands of a command, such as `evidence config --list-cmds`.

`evidence COMMAND --completion-helper`
: Short and long options of a command, including global options.

```console
$ evidence config --list-cmds
get
list
path
set
```

## See Also

[First-Time Setup](../book/getting-started/first-time-setup.md),
[Evidence Configuration](../book/customizing/configuration.md),
[Configuration File](guides/config-file.md),
[Writing Extensions](../book/customizing/extensions.md),
[The Journal](../book/internals/journal.md)
