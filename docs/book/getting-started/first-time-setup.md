# First-Time Setup

Now that Evidence is installed, there's one setting you should configure before creating
your first project, plus a few conventions worth knowing. You only need to do this once per
machine; your settings persist across upgrades and can be changed at any time.

## Where Configuration Lives

You read and modify configuration values with `evidence config`. Evidence loads settings
from three configuration files, called *layers*:

- **Global** (`~/.config/evidence/config.toml`)—Personal settings that apply to every
  project on your machine. If `XDG_CONFIG_HOME` is set, Evidence uses
  `$XDG_CONFIG_HOME/evidence/config.toml`; if `EVIDENCE_CONFIG_DIR` is set, it overrides
  both with `$EVIDENCE_CONFIG_DIR/config.toml`. Write here with
  `evidence config set --global`.
- **Project** (`.evidence/config.toml`)—Shared settings for everyone working on the
  project, meant to be committed alongside it. This is the default target of
  `evidence config set`.
- **Local** (`.evidence/config.local.toml`)—Settings for your current worktree only.
  Evidence lists this file in `.evidence/.gitignore` so it's never committed. Write here
  with `evidence config set --local`.

More specific layers override broader ones: project settings override global settings, and
local settings override both. To see the exact path of each layer and whether it exists,
run:

```sh
evidence config path
```

```text
global   /home/you/.config/evidence/config.toml  (not present)
project  /path/to/meeting/.evidence/config.toml  (not present)
local    /path/to/meeting/.evidence/config.local.toml  (not present)
```

## Your Identity

Start by setting your name. Evidence attaches it as the author of every version you
record—your pins, adopted runs, and resolutions—and displays it in the history:

```sh
evidence config set --global user.name "Ada Lovelace"
```

Because you passed `--global`, every project on this computer will use this name by
default. If you want a different name for a specific project, run the same command with
`--local` inside that project.

Like a Git commit author, `user.name` is *self-reported*: Evidence records whatever you
configure, doesn't use it to establish trust, and doesn't rely on it to validate record
IDs. Its sole purpose is to help humans reading the history see who recorded each change.

Once configured, your name appears in `evidence log` output:

```text
sha256:1f0a7151c662 pin  2026-11-28T06:57:51.841817Z  Ada Lovelace  subject pins (encrypted)  sha256:8d238c0a945b
```

## Checking Your Settings

To see every active setting and which layer defined it, run:

```sh
evidence config list --show-origin
```

```text
execution.jobs = 2  # project (/path/to/meeting/.evidence/config.toml)
user.name = "Ada Lovelace"  # global (/home/you/.config/evidence/config.toml)
```

To inspect a single key, use `evidence config get`:

```sh
evidence config get user.name
```

```text
Ada Lovelace
```

Evidence supports additional settings for parallelism, command timeouts, remote peers, and
snapshot encryption, but the defaults are ready to use out of the box. See
[Evidence Configuration](../customizing/configuration.md) for a walkthrough and the
[Configuration File](../../reference/guides/config-file.md) reference for every available
key.
