# evidence graph

## Name

evidence-graph - Show the evidence graph or query it with GQL

## Synopsis

```text
evidence graph [QUERY]
```

## Description

Builds a property graph from the project's evidence files and prints either the entire
graph or the subset selected by a read-only GQL query. The graph is built in memory each
time from the current evidence files in the worktree; nothing is written, and the ledger,
snapshots, pins, and history are not included. When an entry is marked `unreliable`, the current
subjects are also read to find what rests on the marked ranges. Use [evidence status](evidence-status.md)
for health and [evidence log](evidence-log.md) for history.

### Nodes

| Label | Node ID | Properties |
|-------|---------|------------|
| `Evidence` | the evidence ID | the definition fields (`$schema`, `id`, `subject`, `format`, `schema`, `visibility`, `evidence`, `commands`, `meta`), plus `evid` (the path of the evidence file), `resolved_subject` (the subject path), `dirs` (every directory containing the subject, outermost first), and `origin` (`written` or `generated`) |
| `Template` | the template's evidence ID | the fields of the template document (`each` and the keys rendered for each item), plus `id` and `evid` (the path of the template document) |
| `Command` | `ID#command:NAME` | the fields of `[commands.NAME]` (`name`, `run`, `stdout`, `verify`, `reproduce`, `refresh`, ...), and `unreliable` from the entry that names it |
| `Claim` | `ID#claim:KEY` | the fields of the manual evidence entry (`id`, `at`, `from`, `note`, `unreliable`) |
| `Unresolved` | the referenced target | `id`; created for a reference whose target does not exist |

Paths are relative to the project root. `subject` is always set; when the evidence file
does not declare it, `subject` holds the derived subject path.

### Edges

| Label | From | To | Properties |
|-------|------|----|------------|
| `DEFINED_BY` | rendered `Evidence` | its `Template` | item key, template ID and revision, input ID, input snapshot and storage class |
| `READS` | `Template` | the input's `Evidence`, or an `Unresolved` node | the `each.from` reference |
| `HAS_COMMAND` | `Evidence` | its `Command` | none |
| `HAS_CLAIM` | `Evidence` | its `Claim` | none |
| `INPUT` | `Command` | `Evidence` or `Unresolved` node it reads | Reference fields: `ref`, and optional `path`, `revision`, `at` |
| `CITES` | `Claim` | `Evidence` or `Unresolved` node it cites | Reference fields: `ref`, and optional `path`, `revision`, `at` |
| `SELECTS` | `Claim` | `Evidence` or `Claim` node that a [query](guides/evid-format.md#queries-query) in its `from` selects now | `query` |
| `INHERITS_UNRELIABLE` | `Claim` or `Command` | each `Claim` or `Command` marked [`unreliable`](guides/evid-format.md#unreliable-evidence-unreliable) that it rests on, directly or through others | `lines` of the subject, such as `2-3,7`, when the lineage of a command limits the mark to them |

All edges are directed. `INHERITS_UNRELIABLE` is derived from the others and leads straight to
the marked entry. `SELECTS` is a weak edge: its target may bear on the claim, but the
claim does not depend on it. Name the edge labels in a query to follow dependencies only. A
query in `from` that cannot be evaluated adds no edges and is reported as a warning.

### Queries

`QUERY` is a read-only GQL query in the grammar implemented by
[froGQL](https://github.com/pleiad/frogql/blob/main/docs/query-language.md): `MATCH`
with node and edge patterns, `WHERE`, and an optional `RETURN` with `AS`, `ORDER BY`, and
expressions. Statements that would modify the graph are rejected by the parser. Warnings
from the query compiler are printed to standard error as `warning: ...`.

## Options

`QUERY`
: A read-only GQL query. When omitted, the entire graph is printed.

See [Global Options](setup.md#global-options).

## Configuration

`discovery.ignore`
: Gitignore-style patterns for paths skipped when finding evidence files. Ignored
  evidence files are excluded from the graph. Defaults to `[]`.

## Output

The text output is either a Graphviz DOT graph or a table.

- Without a query: the entire graph as DOT.
- A `MATCH` without `RETURN`: the nodes and edges of the matched paths as DOT.
- A `RETURN` that includes at least one node, edge, or path: those elements as DOT, along
  with the endpoints of returned edges. Scalar columns are omitted in this case; use
  `--json` to inspect them.
- A `RETURN` of only scalar values: a tab-separated table with a header row of column
  names and one row per result. Cells are JSON values, so strings are quoted. A column is
  named by its `AS` alias, by the variable name for a bare variable, or `colN` otherwise.

The DOT graph has the form `digraph evidence { ... }`, with one line per node
(`"ID" [label="LABEL: ID"];`), followed by one line per edge
(`"FROM" -> "TO" [label="LABEL"];`). A query with no matches prints an empty graph
when it returns graph variables or has no `RETURN` clause. An empty scalar projection prints its column headers.

With `--json`, the result key is `graph`, containing `nodes` (each with `id`, `labels`,
and `props`), `edges` (each with `id`, `labels`, `endpoints`, `directionality`, and
`props`), and `result`. For a query with `RETURN`, `result` has `columns` and `rows`; a
node in a row appears as `{"node": ID}` and an edge appears as `{"edge": ID}`. Without
`RETURN`, `result` is `null`.

## Exit Status

`0` on success, including when a query matches nothing. `2` if the query cannot be parsed
or executed, or if the evidence files cannot be loaded.

## Examples

Print the full graph of a small project where `decisions` is produced from `notes`, and
the `language` claim of `summary` cites `decisions`.

```console
$ evidence graph
digraph evidence {
  "decisions" [label="Evidence: decisions"];
  "notes" [label="Evidence: notes"];
  "summary" [label="Evidence: summary"];
  "decisions#command:extract" [label="Command: decisions#command:extract"];
  "summary#claim:language" [label="Claim: summary#claim:language"];
  "decisions" -> "decisions#command:extract" [label="HAS_COMMAND"];
  "decisions#command:extract" -> "notes" [label="INPUT"];
  "summary" -> "summary#claim:language" [label="HAS_CLAIM"];
  "summary#claim:language" -> "decisions" [label="CITES"];
}
```

Render it as an image with Graphviz.

```console
$ evidence graph | dot -Tsvg > graph.svg
```

List the evidence IDs in sorted order.

```console
$ evidence graph "MATCH (e:Evidence) RETURN e.id AS id ORDER BY id"
id
"decisions"
"notes"
"summary"
```

List which production reads which evidence ID in a project that also produces `upper` from
`decisions`. Without aliases, the columns would be named `col0` and `col1`.

```console
$ evidence graph "MATCH (p:Command)-[:INPUT]->(e:Evidence) RETURN p.name AS production, e.id AS input"
production	input
"extract"	"notes"
"shout"	"decisions"
```

Filter on a node property to list the editable knowledge and its subject paths.

```console
$ evidence graph "MATCH (e:Evidence {origin: 'written'}) RETURN e.id, e.resolved_subject"
col0	col1
"notes"	"notes.md"
"summary"	"summary.md"
```

Show the chain from a document through its claims to what they cite as a subgraph.

```console
$ evidence graph "MATCH p = (:Evidence {id: 'summary'})-[:HAS_CLAIM]->(:Claim)-[:CITES]->(:Evidence) RETURN p"
digraph evidence {
  "decisions" [label="Evidence: decisions"];
  "summary" [label="Evidence: summary"];
  "summary#claim:language" [label="Claim: summary#claim:language"];
  "summary" -> "summary#claim:language" [label="HAS_CLAIM"];
  "summary#claim:language" -> "decisions" [label="CITES"];
}
```

List the entries marked unreliable, then everything that rests on them.

```console
$ evidence graph "MATCH (e:Evidence)-[:HAS_CLAIM]->(c:Claim) WHERE c.unreliable IS NOT NULL RETURN e.id AS id, c.id AS claim, c.unreliable AS reason"
id	claim	reason
"vendors"	"acme-risk"	"Placeholder until the audit report arrives."
$ evidence graph "MATCH (e:Evidence)-[:HAS_CLAIM|HAS_COMMAND]->(x)-[:INHERITS_UNRELIABLE]->(o) RETURN e.id AS id, o.id AS source, o.unreliable AS reason"
id	source	reason
"report"	"acme-risk"	"Placeholder until the audit report arrives."
```

Inspect the properties of a node as JSON.

```console
$ evidence --json graph "MATCH (e:Evidence) WHERE e.id='notes'"
{
  "graph": {
    "edges": [],
    "nodes": [
      {
        "id": "notes",
        "labels": [
          "Evidence"
        ],
        "props": {
          "$schema": "https://evidence-cli.github.io/schemas/v1/evid.schema.json",
          "origin": "written",
          "dirs": [],
          "evid": "notes.md.evid",
          "id": "notes",
          "resolved_subject": "notes.md",
          "subject": "notes.md"
        }
      }
    ],
    "result": null
  },
  "version": 1
}
```

Queries cannot modify the graph.

```console
$ evidence graph "CREATE (n)"
error: Parse error: expected path pattern, got Create
```

## See Also

[Querying the Graph](../book/tools/querying-the-graph.md),
[Evidence File Format](guides/evid-format.md), [evidence status](evidence-status.md),
[evidence assess](evidence-assess.md)
