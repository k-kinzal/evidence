# Cheat Sheet

A quick reference to the most common Evidence commands, organized in the order you'll
usually encounter them. Each section links to the full
[Reference](reference/setup.md) documentation for every command and option.

## Getting Started

Initialize a new project in the current directory:

```sh
evidence init
```

Clone an existing project from a peer:

```sh
evidence clone /mnt/shared/evidence-peer work
evidence clone tls://192.168.10.4:7467 work
```

Run any command as if started in another directory:

```sh
evidence -C path/to/project status
```

See [evidence init](reference/evidence-init.md) and [evidence clone](reference/evidence-clone.md).

## Define Knowledge

Each piece of knowledge is defined in an evidence file next to its subject—for example,
`reports/triage.md` is described by `reports/triage.md.evid`. See the
[Evidence File Format](reference/guides/evid-format.md) for the complete list of keys.

Generate a subject with a command, refreshing it at most once every six hours:

```toml
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "raw"

[evidence]
by = "fetch"

[commands.fetch]
run = ["curl", "-fsS", "https://example.com/findings.json", "-o", "{output}"]

[commands.fetch.refresh]
interval = "6h"
```

Generate a subject from other knowledge:

```toml
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"

[evidence]
from = "findings/raw.json"
by = "summarize"

[commands.summarize]
run = ["summarize", "{input}", "{output}"]
```

Cite a source from a section of an editable document:

```toml
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "triage"

[[evidence]]
id = "findings"
at = "heading:## Findings"
from = "raw"
```

Cite a specific part of a source so only changes to that part trigger staleness:

```toml
from = "raw#json:/findings/0"
```

Cite a fixed snapshot that never moves:

```toml
from = "raw@sha256:73b327e226a6342e25d414f68ac3cd59d9260d9f0dc199c5908c9efb291b6c22"
```

## Ways to Select Part of a Document

Anywhere a key accepts a selector (`at`, or after `#` in a reference), you can use
shorthand strings or single-key tables (omit `at` to select the entire document):

| Shorthand | Object form | Selects |
|---|---|---|
| `"lines:40-58"` | `{ lines = "40-58" }` | Lines 40 through 58 (`"lines:12"` or `{ lines = 12 }` for one line) |
| `"heading:## Impact"` | `{ heading = "## Impact" }` | A Markdown section, including its subsections |
| `"json:/findings/3"` | `{ json = "/findings/3" }` | A single JSON value (`jsonl:`, `yaml:`, `toml:` work similarly) |
| `"xpath://item[@id='3']"` | `{ xpath = "//item[@id='3']" }` | A single XML node (`css:` selects an HTML element) |
| `"csv:row=2-4"` | `{ csv = "row=2-4" }` | Records or cells in CSV/TSV (`cell=2,3`) |
| `"text:Release%20notes"` | `{ text = "Release%20notes" }` | A unique source text excerpt |
| `"marker:intro"` | `{ marker = "intro" }` | Lines between `span:intro` and `/span:intro` |

## Ways to Refer to Evidence

Anywhere a command accepts a target, you can pass any of these:

| Target | Example |
|---|---|
| An evidence ID | `triage` |
| A subject or evidence file path | `reports/triage.md`, `reports/triage.md.evid` |
| A directory of subjects | `reports/` |
| A single claim (`update --pin`, `assess`) | `'triage#findings'` |
| A recorded version (`diff`, `revert`) | `triage@sha256:7bb308ea5095` |

## Update Knowledge

Check which knowledge needs attention, along with any file or configuration diagnostics:

```sh
evidence status
```

Run every due or stale production in dependency order:

```sh
evidence update
```

Run specific targets even if they're already current:

```sh
evidence update triage reports/
```

Preview what an update would do without changing anything:

```sh
evidence update --dry-run
```

Force a production to run without re-running downstream dependents:

```sh
evidence update --force --isolated raw
```

Limit how many productions run in parallel:

```sh
evidence update --jobs 2
```

Record an editable subject and pin all of its claims:

```sh
evidence update --pin triage
```

Pin a single claim:

```sh
evidence update --pin 'triage#findings'
```

See [evidence update](reference/evidence-update.md) and
[evidence status](reference/evidence-status.md).

## Inspect the Graph

Print the dependency graph in Graphviz DOT format:

```sh
evidence graph
```

Query the graph using GQL:

```sh
evidence graph "MATCH (e:Evidence) RETURN e.id AS id ORDER BY id"
evidence graph "MATCH p = (:Evidence {id: 'triage'})-[:HAS_CLAIM]->(:Claim)-[:CITES]->(:Evidence) RETURN p"
```

Request machine-readable JSON output from any built-in command:

```sh
evidence --json status
```

See [evidence graph](reference/evidence-graph.md).

## Look at History

View the version history of an evidence ID:

```sh
evidence log triage
```

View history across all branches, or on a specific branch:

```sh
evidence log triage --all
evidence log triage --branch draft
```

Compare a recorded version with the current recorded version. Use `evidence diff triage`
to compare the current record with the worktree.

```sh
evidence diff triage@sha256:7bb308ea5095
```

Compare two recorded versions, or print a summary of changed fields:

```sh
evidence diff triage@sha256:7bb308ea5095 triage@sha256:8119c98f7337
evidence diff triage@sha256:7bb308ea5095 triage@sha256:8119c98f7337 --stat
```

See [evidence log](reference/evidence-log.md) and [evidence diff](reference/evidence-diff.md).

## Undo Things

Restore an earlier version by recording it as a new version:

```sh
evidence revert triage@sha256:7bb308ea5095
```

Overwrite manual edits to a produced subject by re-running its production:

```sh
evidence update raw
```

See [evidence revert](reference/evidence-revert.md).

## Move Between Branches

List branches:

```sh
evidence branch
```

Create a branch:

```sh
evidence branch draft
```

Switch to another branch:

```sh
evidence switch draft
```

Delete a local branch:

```sh
evidence branch -d draft
```

See [evidence branch](reference/evidence-branch.md) and
[evidence switch](reference/evidence-switch.md).

## Combine Diverged Branches

Merge another branch into the current branch:

```sh
evidence switch main
evidence merge draft
```

Write conflict markers into the working files of conflicted knowledge:

```sh
evidence resolve triage
```

Resolve a conflict by taking one recorded side directly:

```sh
evidence resolve triage --take theirs
evidence resolve triage --take ours
```

See [evidence merge](reference/evidence-merge.md) and
[evidence resolve](reference/evidence-resolve.md).

## Add a Remote

Register a remote peer in your local configuration:

```sh
evidence config set --local remote.team.url /mnt/shared/evidence-peer
```

Create a bare peer for a team to push to:

```sh
evidence init --bare /mnt/shared/evidence-peer
```

## Push Your Changes

Push the current branch to a named remote:

```sh
evidence push team
```

Push to the only configured remote:

```sh
evidence push
```

See [evidence push](reference/evidence-push.md).

## Pull Changes

Fetch records from all configured remotes and update the worktree:

```sh
evidence update
```

Preview incoming changes without applying them:

```sh
evidence update --dry-run
```

Update using local records only:

```sh
evidence update --offline
```

Fetch another branch for review without switching to it:

```sh
evidence update --branch draft
```

## Serve a Peer

Serve a peer over TCP (read-only unless `extensions.daemon.receive` is enabled):

```sh
evidence -C /srv/evidence daemon --listen 192.168.10.4:7467
```

See [evidence daemon](reference/evidence-daemon.md).

## Measure and Assess

Show which lines of a document are backed by citations:

```sh
evidence assess coverage triage --lines
```

Check how much of a source is actually cited by claims:

```sh
evidence assess coverage --used raw --from triage
```

List broad citation ranges:

```sh
evidence assess coverage --broad
```

Evaluate whether a citation supports its text, or verify a subject and issue `<subject>.asse`:

```sh
evidence assess decision --provider ollama --model nimble 'triage#findings'
evidence assess verify --record --provider ollama --model nimble triage
```

See [evidence assess](reference/evidence-assess.md).

## Publish a Wiki

Initialize, preview, build, and check a project wiki:

```sh
evidence wiki init
evidence wiki serve
evidence wiki build --out _site
evidence wiki check
```

See [evidence wiki](reference/evidence-wiki.md).

## Configure Evidence

Set your name globally across all projects:

```sh
evidence config set --global user.name "Ada Lovelace"
```

Set a project-wide option, or a local option for the current worktree only:

```sh
evidence config set execution.jobs 4
evidence config set --local execution.timeout 10m
```

List every active setting along with the file it comes from:

```sh
evidence config list --show-origin
```

Read a single configuration value:

```sh
evidence config get execution.jobs
```

See [Configuration File](reference/guides/config-file.md) for all available keys.

## Maintenance

Verify and clean up the local object store:

```sh
evidence gc
```

List built-in commands and extensions found on `PATH`:

```sh
evidence --list-cmds
```

Enable shell completion in Bash:

```sh
eval "$(evidence completions bash)"
```

## Important Files

| File | Purpose |
|---|---|
| `<subject>.evid` | Evidence file describing a subject |
| `.evidence/` | Project marker, records, and object store |
| `.evidence/config.toml` | Shared project configuration (safe to commit to Git) |
| `.evidence/config.local.toml` | Local configuration for this worktree only |
| `~/.config/evidence/config.toml` | Global user configuration |
| `.evidence/distributed/heads/` | Selected revisions for each branch line and evidence ID |
| `.evidenceignore` | Ignore patterns for skipping paths during evidence discovery |
