# evidence reconcile

`reconciled` runs updates for multiple Evidence working trees. Use `evidence reconcile` to
register those working trees and inspect the last pass over each one. Installing
`evidence-reconcile` supplies both binaries.

## Start and Operate the Controller

```sh
cargo install --path crates/evidence-reconcile --locked
evidence -C /path/to/catalog reconcile register
evidence -C /path/to/analysis reconcile register
reconciled --interval 30
```

`reconciled` runs in the foreground, so you can run it under a service manager. The default
polling interval is 30 seconds per working tree, measured after each pass completes. A new
registration and a daemon restart both schedule an initial pass. Run the control commands
from another terminal.

| Command | Effect |
|---|---|
| `evidence reconcile register [PATH] [--sync]` | Register the working tree containing the path, or set the sync mode of an existing registration |
| `evidence reconcile list` | Show daemon liveness, registrations, and their latest state |
| `evidence reconcile status [PATH]` | Show the most recent result and the evidence IDs and claims that need attention |
| `evidence reconcile trigger [PATH]` | Queue an early ordinary update, subject to the same freshness rules as a scheduled update |
| `evidence reconcile unregister [PATH]` | Stop scheduling the working tree after any pass already started |

`PATH` defaults to the current directory. Use `evidence --json reconcile list` or
`evidence reconcile --json status` for structured output. Use `evidence -C PATH status`
for Core's detailed findings and `evidence -C PATH log ID` for the recorded history.

The CLI and daemon share state under `$XDG_STATE_HOME/evidence/reconcile` or
`~/.local/state/evidence/reconcile`. Both accept `--state-dir DIR` and
`EVIDENCE_RECONCILE_STATE_DIR`. On Unix the state directory requires owner-only access.
Registrations and the last pass summaries persist across restarts. A second daemon using
the same directory exits with an error.

Registration allows commands from the working tree's definitions to run with the daemon
user's permissions. The default updates from local records. Use `register --sync` for
working trees whose configured peers you also trust to supply definitions. An acquisition
command can access an external source in either mode.

## Define What Should Stay Current

For example, put the following in `source.txt.evid` to read a file supplied outside the
working tree. Set an interval for any acquisition whose source can change without a
corresponding Evidence input changing.

```toml
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "source"

[evidence]
by = "fetch"

[commands.fetch]
run = ["cat", "../upstream.txt"]
stdout = true

[commands.fetch.refresh]
interval = "5m"
```

A second definition in `report.txt.evid` names the adopted source as an input.

```toml
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "report"

[evidence]
from = "source"
by = "generate"

[commands.generate]
run = ["wc", "-l"]
stdin = "{input}"
stdout = true
```

A generator can be any command, including one that invokes a model. Declare the knowledge
it reads in `from` and pass the supplied copies to the command. The adopted report carries
its command method and the exact snapshot of `source` that was read. Core runs the
generator when the input changes and adopts the result only after its checks pass.

A hand-written `review.md` can use a citation from its `review.md.evid` to record which
report its conclusion was based on.

```toml
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "review"

[evidence]
id = "conclusion"
at = "lines:1"
from = "report"
```

Pin the claim after reviewing it with `evidence update --pin review`. When the report
changes, `evidence reconcile status` flags the claim for review. The author's text and
its original pin remain available for that review.

Use `evidence update source` to request a particular acquisition before it is due. See
[Updating](evidence-update.md) for targeted updates and [History](evidence-log.md) for the
version records they create.

## Resolve Schema Findings

When a working subject violates its [declared schema](guides/evid-format.md#schema),
`evidence reconcile status` names the evidence ID and shows the validation diagnostics.
An invalid hand-written subject brings the pass to `needs-attention`. A production that
returns an invalid candidate brings the pass to `failed` and keeps the previous adopted
version. Revise the schema in the evidence file if the declared shape is wrong, or fix the
subject or its production to satisfy the contract. A scheduled or triggered pass checks
the result.
