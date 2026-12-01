# Evidence Configuration

[First-Time Setup](../getting-started/first-time-setup.md) showed how to set your name.
This section explains how configuration works in general: where settings live, which
setting wins when several layers set it, and which settings exist.

## Layers

Configuration uses TOML, read from up to three files and the environment. Each source
overrides the ones before it:

```mermaid
flowchart LR
    g["global<br/>~/.config/evidence/config.toml"] --> p["project<br/>.evidence/config.toml"]
    p --> l["local<br/>.evidence/config.local.toml"]
    l --> e["environment<br/>EVIDENCE_SECTION__KEY"]
    e --> eff(["effective setting"])
```

*Figure: Configuration layers, from weakest to strongest. A setting in a later layer
overrides the same setting in an earlier one.*

Each layer has a purpose, and choosing the right one is most of the skill:

- **Global** is for you, across every project on this computer: your name or a timeout you
  always want. Evidence reads `$EVIDENCE_CONFIG_DIR/config.toml` if that variable is set,
  `$XDG_CONFIG_HOME/evidence/config.toml` if `XDG_CONFIG_HOME` is set, or
  `~/.config/evidence/config.toml` otherwise.
- **Project** is for everyone who works on the project. Settings that affect results or
  checks belong here, such as which directories to skip or coverage thresholds. If the
  project lives in Git, commit this file.
- **Local** is for this one working copy. It's listed in `.evidence/.gitignore`, so it
  won't be committed. Peers belong here because their URLs are often paths on your own
  machine, as does anything you want to try out without affecting others.
- **Environment variables** override every file. They're useful for a single command or a
  CI job.

`evidence config path` shows the three files for the current directory and whether they
exist:

```console
$ evidence config path
global   /home/you/.config/evidence/config.toml  (not present)
project  /home/you/scores/.evidence/config.toml  (not present)
local    /home/you/scores/.evidence/config.local.toml
```

The local file already exists because [Working with Peers](../basics/working-with-peers.md)
added peers to it and later removed them.

## Setting Values

By default, `evidence config set KEY VALUE` writes to the project file; pass `--global` or
`--local` to target the other files. Keys use the form `section.key`:

```console
$ evidence config set --global user.name "Ada Lovelace"
Set user.name in /home/you/.config/evidence/config.toml
$ evidence config set execution.timeout 10m
Set execution.timeout in /home/you/scores/.evidence/config.toml
$ evidence config set --local execution.jobs 2
Set execution.jobs in /home/you/scores/.evidence/config.local.toml
```

The files are ordinary TOML, and you can edit them by hand. `evidence config set` preserves
the rest of the file's formatting:

```console
$ cat .evidence/config.toml
[execution]
timeout = "10m"
```

`evidence config set` parses the value as TOML when it can (`2`, `true`, `["drafts/**"]`)
and falls back to a string otherwise, which is why `10m` became `"10m"`. It also validates
the result against the configuration schema and rejects values that don't match:

```console
$ evidence config set execution.jobs many
error: configuration: TOML parse error at line 3, column 8
  |
3 | jobs = "many"
  |        ^^^^^^
invalid type: string "many", expected usize
```

Outside a project, there's no project file, so `set` requires `--global`:

```console
$ evidence config set execution.jobs 3
error: not inside an evidence project; use --global
```

There's no `unset` command. To remove a setting, delete it from its file
(`evidence config path` shows you where each file lives).

## Reading Values

`evidence config list` prints the effective value of every active setting. With
`--show-origin`, it also shows where each value comes from:

```console
$ evidence config list --show-origin
execution.jobs = 2  # local (/home/you/scores/.evidence/config.local.toml)
execution.timeout = "10m"  # project (/home/you/scores/.evidence/config.toml)
user.name = "Ada Lovelace"  # global (/home/you/.config/evidence/config.toml)
```

Run this command whenever a setting doesn't seem to take effect—most often, a later layer
is overriding it.

`evidence config get KEY` prints a single value. If the key isn't set, it prints nothing
and exits with status 1, which makes it easy to use in scripts. Passing a section name
prints the whole section as JSON:

```console
$ evidence config get execution.jobs
2
$ evidence config get user
{"name":"Ada Lovelace"}
```

## Environment Variables

You can pass any setting as an environment variable: `EVIDENCE_`, followed by the section
name, two underscores, and the key name, all in uppercase:

```console
$ EVIDENCE_EXECUTION__JOBS=8 evidence config get execution.jobs
8
```

Environment variables override all three files.

## Settings You Are Likely to Use

| Key | Meaning |
|---|---|
| `user.name` | Your name, recorded as the author of new versions and shown in `evidence log` |
| `execution.jobs` | How many productions `evidence update` runs in parallel (default: the number of CPUs) |
| `execution.timeout` | The default `timeout` for a production, such as `"10m"` |
| `discovery.ignore` | Extra gitignore-style patterns of paths that Evidence skips when searching for evidence files |
| `extensions.assess.coverage.broad_share`, `extensions.assess.coverage.broad_min_lines` | Thresholds for when a claim range counts as broad (defaults: `0.5` and `40`). See [Coverage](../tools/coverage.md#broad-claims) |
| `remote.NAME.url` | A peer URL. See [Working with Peers](../basics/working-with-peers.md) |
| `branch.NAME.remote` | The only peer whose records may advance branch `NAME`. See [Maintaining a Project](../distributed/maintaining.md) |
| `store.encryption` | Whether new snapshots are encrypted (default: `true`). See [Storage Policy](storage-policy.md) for what is shared |
| `store.path` | Where the object store lives, relative to the project root (default: `.evidence/objects`) |
| `gc.auto` | Whether Evidence periodically verifies and collects eligible objects after updates (default: `false`) |
| `extensions.daemon.*` | TCP listener settings for `evidence daemon`. See [The Daemon](../server/daemon.md) |

The [Configuration File](../../reference/guides/config-file.md) reference describes every
key. The JSON Schema `schemas/config.schema.json` in the Evidence repository gives your
editor validation and completion for these files.

## Example: Keeping Drafts Out of the Project

Suppose you keep half-finished notes in a `drafts/` directory with evidence files you're
still working on. They show up in `evidence status` like any other pair:

```console
$ evidence status
…
local-only  idea  the private editable subject has no replay inputs
```

Evidence doesn't read `.gitignore`, so ignoring the directory in Git won't hide it here.
Tell Evidence directly instead. Because every project member should share this rule, put
it in the project layer:

```console
$ evidence config set discovery.ignore '["drafts/**"]'
Set discovery.ignore in /home/you/scores/.evidence/config.toml
$ evidence status
…
```

`idea` is gone from the output, and the pair is no longer part of the project. For longer
lists, a `.evidenceignore` file at the project root (using `.gitignore` syntax) does the
same thing and is often easier to maintain.
