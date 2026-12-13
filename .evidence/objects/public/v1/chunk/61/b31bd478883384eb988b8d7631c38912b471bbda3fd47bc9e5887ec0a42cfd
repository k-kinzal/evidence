# Extensions

AGENTS.md places Extensions alongside the Core that keeps knowledge current and reproducible.
Extensions implement a Core contract and the Client lets applications register and call them.
This chapter defines what that placement means and what an Extension may rely on. What a particular
Extension does is specified separately, in one file per Extension under [`extensions/`](extensions/).

The CLI exposes explicitly supplied global options to extensions through
`EVIDENCE_JSON`, `EVIDENCE_COLOR`, and `EVIDENCE_VERBOSE`. The `-C` option sets the
extension process's working directory.

## What Makes Something an Extension

An Extension builds on the Core operations that keep knowledge current, reproduce it, and record it.
It implements Core's `Extension` trait. A Rust caller registers it with a client and receives
its typed response. The CLI exposes these features through separate `evidence-NAME` programs
using the [process adapter](interfaces.md#extensions). Removing an Extension removes access
to its feature. Existing records keep their meaning.

### Boundary of the Core

Core owns evidence definitions, provenance, exact version and selection resolution,
freshness, subject schema validation, and adoption. A caller gets the same resolution of a
current or fixed citation that Core uses. The caller constructs its own reports from those
facts. The reports, metadata, and rules an Extension introduces belong to that Extension, and Core
does not interpret them. An Extension chooses how to use the available operations within
the existing rules for identity, selection, adoption and confidentiality. If a proposed
feature would violate those rules, change the feature. A new Extension needs no new Core
record kind or Ledger interpretation.

The evidence definition has two uses. As a portable document, it preserves the generic `[meta]`
table opaque to Core. As a Core inspection result (`evidence_definition()`), `[meta]` is
cleared so the inspection of a piece of knowledge exposes only the fields Core understands (`$schema`, `id`,
`subject`, `format`, `schema`, `visibility`, `evidence`, and `commands`). An Extension that
reads presentation metadata reads it from `[meta]` in the portable definition and chooses how
to interpret it; Extension configuration lives under `[extensions.NAME]` in `config.toml`.

| Interface | What it provides |
|---|---|
| `Extension` and the Client | A typed contract implemented by the Extension and invoked in the caller's directory |
| `Project::inspect` and claim capture | Subject bytes and file paths, snapshot and storage identities, claim ranges, resolved citations and freshness |
| `Project::show` | The definition, state, and direct relationships of a piece of knowledge as understood by Core |
| `Project::graph` | The knowledge graph and GQL queries over it. Core evaluates them, because what a query in `from` selects decides freshness |
| `Project::fingerprint` | A cheap way to notice that evidence files, subjects, or history changed |
| `Project::record` and public object links | Atomic adoption, retention of input versions, and access to explicitly linked opaque bytes |
| `[meta]` in `.evid` and `[extensions.NAME]` in `config.toml` | Opaque metadata in evidence files and opaque configuration keyed by Extension name; each Extension validates and interprets its own values |
| CLI introspection | Command names from `--list-cmds` and options from `--completion-helper` |

### Derived Records

A local report can use `RecordTransaction::stage_file` and `retain_snapshots` together.
The file and the exact retained versions for a namespace and owner change in one journal
transaction. Replacing that set releases the old retention. This operation creates no
public object link or history entry. The Extension chooses a safe file representation
and owns the relationship between its report and its retained inputs.

For a content-addressed derived record, an Extension uses `record_derived`. It submits its payload with a namespace, the Evidence IDs that own it, and the
exact input snapshot identities and storage classes. Core stores the payload by its content
identity and keeps its input versions reachable during collection. The project journal adopts
the local registration with any companion files. Unknown or confidential input storage makes
the payload confidential. A confidential payload stays local.

For public payloads, record capture adds an object link to each owner's history.
The record carries the namespace, content identity, and shared manifest. Sync transfers the
manifest and object parts through Ledger. A reader resolves links through the owner's applied
ancestry and verifies the content identity before passing bytes to the Extension. The
Extension decides how to decode those bytes, whether they apply, and how to replay its work.

Public object links identify the Extension namespace that owns each derived record.
