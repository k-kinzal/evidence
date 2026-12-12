# evidence-knowledge

> [!NOTE]
> `evidence-knowledge` is an experimental extension built on Evidence. It exercises
> Evidence's schema, adoption, provenance, history, and reconciliation interfaces
> to expose gaps while Evidence itself remains the development priority.

Build a typed graph of entities, relationships, and documented decisions. An agent can
retrieve a definition, navigate to related topics and decisions, and follow the citations
back to the exact snapshots recorded by Evidence.

## Try it on Evidence

Run these commands from the Evidence repository root.

```sh
cargo install --path crates/evidence-cli --locked
cargo install --path experimental/evidence-knowledge --locked
evidence knowledge context knowledge.evidence "Ledger" --depth 2
evidence knowledge context knowledge.evidence "Reconciliation" --as-of 2026-11-28
evidence knowledge ontology knowledge.evidence
evidence knowledge check knowledge.evidence
evidence knowledge history knowledge.evidence
```

The [reference graph](../../evidence/knowledge/evidence.json) is hand-written and
works without a model. It explains what the Ledger is, which layer it supports, when
Core and Ledger were separated in this repository, and how reconciliation uses Core.
The decision dates come from the cited repository history. Run
`evidence update --offline --pin knowledge.evidence` after reviewing the graph and its
citations to record the reviewed snapshots and make their excerpts available.

A read returns JSON. `search GRAPH QUERY` ranks IDs, labels, aliases, and descriptions.
`context GRAPH TOPIC` starts from all equally ranked best matches and returns a bounded
neighborhood in both directions. Use the returned IDs to resolve ambiguous matches.
Each returned item includes the claim ID, its current Evidence state, pinned and resolved
source snapshots, and an excerpt when the pinned public text is available. Check
`currency`, `state`, `reasons`, `ambiguous`, and `truncated` before using the result in an answer.
Pass `-C DIR` to select a project when running as `evidence-knowledge` directly.
For local inspection of a graph with confidential subjects, pass `--local`. Keep
that output within the same confidentiality boundary as the project.

## Model and history

An ontology defines named classes with optional parent classes, and predicates with
allowed source and target classes. Every graph embeds its ontology and identifies
entities and statements by stable IDs. A decision entity can record the outcome,
documented rationale, and date. Relations can link a decision to the facts, policy,
precedent, or alternative that informed it. The project defines those predicates.

A relation uses a half-open date interval `[valid_from, valid_until)`. Omitted bounds
remain open. `--as-of YYYY-MM-DD` filters that interval and hides decisions with a later
known decision date. It defaults to the current UTC date. `history` lists Evidence's
immutable versions in causal order. Use `evidence log GRAPH` for adoption and pin events.
An as-of query applies domain dates to the version of the graph under inspection.
Use Evidence's version history to inspect what earlier graph versions recorded.

## Author a graph

Generate the two subject schemas for external validation or tooling:

```sh
evidence knowledge schema ontology > ontology.schema.json
evidence knowledge schema graph > graph.schema.json
```

Validate subjects via `schema` and `[commands.<name>.verify]` (for example
`run = ["evidence-knowledge", "verify", "{output}"]`).
For a hand-written graph, add a manual `[[evidence]]` citation for `/ontology` and for
each `/entities/ID` and `/statements/ID`. Cite external Evidence knowledge at the most
specific range that supports the text. The reference graph uses the following pattern
to ground its Ledger definition.

```toml
[[evidence]]
id = "entities.ledger"
at = "json:/entities/ledger"
from = [{ ref = "spec.overview", at = "heading:## Components" }]
```

Run `evidence knowledge check GRAPH` to check the graph and its claim bindings. Then
review the citations and use `evidence update --offline --pin GRAPH` to pin them.
Evidence status and reconciliation report when those citations need review.

## Generate and reconcile a graph

In a project that already has Evidence definitions for `my.ontology` and `my.notes`,
the following definition creates the graph. Save it as `graph.json.evid`.

```toml
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "my.graph"
schema = "graph.schema.json"
visibility = "public"

[evidence]
by = "extract"
from = { ontology = "my.ontology", notes = "my.notes" }

[commands.extract]
run = ["evidence-knowledge", "generate", "--context", "{context}", "--provider", "codex", "--model", "YOUR_MODEL_ID"]
timeout = "3m"

[commands.extract.verify]
run = ["evidence-knowledge", "verify", "{output}"]
```

Use an explicit model ID available to your CLI account. Set `--provider claude` to use
Claude Code. Both adapters use structured output and a temporary working directory with
agent tools disabled. Generation sends the ontology and the selected UTF-8 source text
to the chosen model provider. It requires captured input storage to be public, supports
up to 128 KiB of input text per production, and waits up to 120 seconds by default
(`--timeout-seconds` configures the provider deadline). Set the Evidence production
timeout above the provider deadline. Authentication is handled by the installed CLI.

In a project with encryption enabled, mark input knowledge intended for model processing
with `visibility = "public"`. Core permits that setting when the input's
grounds are public. With the example definition, public classification applies to the
generated graph as well.

Every generated entity and statement needs a quote that resolves uniquely in the
captured source file and falls within the declared input selection. The generator
records those validated quotes in the graph's `citations` map against the command's
declared inputs. Core validates the candidate against `schema`, runs
`[commands.extract.verify]`, and adopts the subject together with the recorded run
inputs. Queries resolve each citation against those recorded input snapshots and compare
them with the current sources. Assessing whether a quote supports an extracted
interpretation is a separate review.

```sh
evidence update --offline my.graph
cargo install --path crates/evidence-reconcile --locked
evidence reconcile register
reconciled --interval 30
```

From another terminal, use `evidence reconcile status` to inspect the last pass.
Core reruns extraction when an input changes according to its declared selector.
An invalid extraction leaves the last adopted graph in place and is reported as a
failed run. There is no separate graph database or updater. A model run can vary even
with identical inputs and model ID. Its recorded snapshot provides content identity
and a basis for checking reproduction. Use `evidence update --offline --force my.graph`
to regenerate after updating the installed extractor or provider CLI.

See [design and research notes](DESIGN.md) for the vocabulary and boundaries.
