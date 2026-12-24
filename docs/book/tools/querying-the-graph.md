# Querying the Graph

Every production input and every citation is an edge in the project's graph. `evidence
status` uses those edges to work out what is stale. `evidence graph` lets you see them
yourself and ask questions about them: what depends on this, what does that rest on, and
which claims cite editable data. Reach for this tool *before* you change something to see
how far the change will reach.

## The Graph Model

The graph is built from the current evidence files. It describes definitions, not
history—versions, pins, and health aren't in it. It has five kinds of nodes:

| Label | One for each | Node ID | Properties |
|---|---|---|---|
| `Evidence` | Piece of knowledge | The evidence ID | The fields of the evidence file, including `[meta]`, plus `evid` (its path), `resolved_subject` (the subject's path), `dirs` (every directory containing the subject, such as `["docs", "docs/adr"]`), and `origin` (`written` or `generated`) |
| `Template` | Template (an evidence document with `[each]`) | The template's evidence ID | The fields of the template document, plus `id` and `evid` |
| `Command` | Automated command (`[commands.<name>]`) | `ID#command:NAME` | The command's fields, such as `name` and `run` |
| `Claim` | Manual evidence entry | `ID#claim:KEY` | The entry's fields, such as `id`, `at`, `from`, and `note` |
| `Unresolved` | Target that is referenced but doesn't exist | The missing target | `id` |

Edges point from the dependent knowledge to the knowledge it depends on:

| Label | From | To | Properties |
|---|---|---|---|
| `DEFINED_BY` | Knowledge rendered by a template | Its `Template` | The derivation, such as the item key and the input snapshot |
| `READS` | `Template` | The `Evidence` its `[each]` reads | The `from` reference |
| `HAS_COMMAND` | `Evidence` | `Command` | |
| `INPUT` | `Command` | The input's `Evidence` | The reference's fields (`ref`, and optional `path`, `revision`, `at`) |
| `HAS_CLAIM` | `Evidence` | `Claim` | |
| `CITES` | `Claim` | The cited `Evidence` | The reference's fields (`ref`, and optional `path`, `revision`, `at`) |
| `SELECTS` | `Claim` | Each `Evidence` or `Claim` a query in its `from` selects | `query` |
| `INHERITS_UNRELIABLE` | `Claim` or `Command` | Each entry marked `unreliable` that it rests on | `lines`, when the lineage of a command limits the mark to them |

```mermaid
flowchart LR
    card["Evidence<br/>card"] -->|HAS_COMMAND| render["Command<br/>card#command:render"]
    render -->|INPUT| total["Evidence<br/>total"]
    render -->|INPUT| top["Evidence<br/>top"]
    summary["Evidence<br/>summary"] -->|HAS_CLAIM| leader["Claim<br/>summary#claim:leader"]
    leader -->|CITES| top
    leader -->|"CITES (lines:5)"| scores["Evidence<br/>scores"]
```

*Figure: Part of the score project's graph. Commands and claims are their own nodes,
sitting between dependent knowledge and what it depends on.*

Notice the direction, which is the opposite of the figures in
[Evidence Basics](../basics/index.md). There, arrows showed how a change flows; here,
they show what depends on what. In this project, the path from `card` to `scores` takes
two steps, each through a production.

## Showing the Graph

Without a query, `evidence graph` prints the entire graph in Graphviz DOT format:

```console
$ evidence graph
digraph evidence {
  "scores" [label="Evidence: scores"];
  "card" [label="Evidence: card"];
  "summary" [label="Evidence: summary"];
  "top" [label="Evidence: top"];
  "total" [label="Evidence: total"];
  "card#command:render" [label="Command: card#command:render"];
  "summary#claim:total" [label="Claim: summary#claim:total"];
  "summary#claim:leader" [label="Claim: summary#claim:leader"];
  "top#command:rank" [label="Command: top#command:rank"];
  "total#command:sum" [label="Command: total#command:sum"];
  "card" -> "card#command:render" [label="HAS_COMMAND"];
  "card#command:render" -> "total" [label="INPUT"];
  "card#command:render" -> "top" [label="INPUT"];
  "summary" -> "summary#claim:total" [label="HAS_CLAIM"];
  "summary#claim:total" -> "total" [label="CITES"];
  "summary" -> "summary#claim:leader" [label="HAS_CLAIM"];
  "summary#claim:leader" -> "top" [label="CITES"];
  "summary#claim:leader" -> "scores" [label="CITES"];
  "top" -> "top#command:rank" [label="HAS_COMMAND"];
  "top#command:rank" -> "scores" [label="INPUT"];
  "total" -> "total#command:sum" [label="HAS_COMMAND"];
  "total#command:sum" -> "scores" [label="INPUT"];
}
```

If you have Graphviz installed, you can render it as an image:

```sh
evidence graph | dot -Tsvg > graph.svg
```

For five pieces of knowledge, the diagram is useful. For five hundred, it isn't, and you
need queries.

## Asking Questions

Pass a query as the argument. Queries are written in GQL, the ISO standard graph query
language, in the read-only form implemented by
[froGQL](https://github.com/pleiad/frogql/blob/main/docs/query-language.md). If you know
Cypher, the syntax will look familiar: a query `MATCH`es a pattern of nodes and edges and
`RETURN`s values from it.

```console
$ evidence graph "MATCH (e:Evidence) RETURN e.id AS id, e.resolved_subject AS subject, e.origin AS origin ORDER BY id"
id	subject	origin
"card"	"reports/card.txt"	"generated"
"scores"	"data/scores.csv"	"written"
"summary"	"reports/summary.md"	"written"
"top"	"reports/top.txt"	"generated"
"total"	"reports/total.txt"	"generated"
```

`(e:Evidence)` matches every node with the label `Evidence` and binds it to `e`. Results
are printed as tab-separated columns with JSON values, so strings are quoted. Name columns with `AS`. A bare variable keeps its own name, and other unnamed columns
default to `col0`, `col1`, and so on.

Queries are strictly read-only. Any statement that would modify the graph is rejected,
and a query with a syntax error exits with status 2:

```console
$ evidence graph "MATCH (e:Evidence RETURN e"
error: Parse error: expected path pattern, got Name("e")
```

### What Depends on This?

This is the most useful question to ask before making a change. A pattern with a repeated
edge, `-[...]->{1,6}`, follows one to six edges with any of the listed labels. Leaving out
`SELECTS` keeps to what really depends on it:

```console
$ evidence graph "MATCH (d:Evidence)-[:HAS_CLAIM|CITES|HAS_COMMAND|INPUT]->{1,6}(:Evidence {id: 'scores'}) RETURN DISTINCT d.id AS id ORDER BY id"
id
"card"
"summary"
"top"
"total"
```

Everything in the project depends on the scores, which is what you'd expect. Asking the
same question about `total` is more revealing:

```console
$ evidence graph "MATCH (d:Evidence)-[:HAS_CLAIM|CITES|HAS_COMMAND|INPUT]->{1,6}(:Evidence {id: 'total'}) RETURN DISTINCT d.id AS id ORDER BY id"
id
"card"
"summary"
```

Changing how the total is computed affects `card` and `summary`, and nothing else. Each hop
between two pieces of knowledge takes two edges—through a production or a claim—so `{1,6}`
reaches knowledge three hops away. Raise the upper bound for deeper projects. `DISTINCT`
removes duplicates when multiple paths lead to the same node.

Reverse the pattern to ask what something rests on:

```console
$ evidence graph "MATCH (:Evidence {id: 'card'})-[:HAS_CLAIM|CITES|HAS_COMMAND|INPUT]->{1,6}(s:Evidence) RETURN DISTINCT s.id AS id ORDER BY id"
id
"scores"
"top"
"total"
```

And `NOT EXISTS` finds the leaves at the end of the chain—knowledge that nothing else
depends on:

```console
$ evidence graph "MATCH (e:Evidence) WHERE NOT EXISTS { MATCH (d:Evidence)-[:HAS_CLAIM|CITES|HAS_COMMAND|INPUT]->{1,6}(e) } RETURN e.id AS id ORDER BY id"
id
"card"
"summary"
```

### Which Claims Cite What?

Edge properties hold the details of a reference, such as which part it selects:

```console
$ evidence graph "MATCH (e:Evidence)-[:HAS_CLAIM]->(c:Claim)-[r:CITES]->(s:Evidence) RETURN c.id AS claim, s.id AS source, r.at AS part"
claim	source	part
"total"	"total"	null
"leader"	"scores"	"lines:5"
"leader"	"top"	null
```

`null` means the whole source. You can combine conditions across multiple nodes—for
example, to find claims that rest directly on editable data rather than on a produced
result:

```console
$ evidence graph "MATCH (c:Claim)-[:CITES]->(e:Evidence) WHERE e.origin = 'written' RETURN c.id AS claim, e.id AS source"
claim	source
"leader"	"scores"
```

### Finding Mistakes

Because the graph includes references that don't resolve, it's a quick way to spot broken
references across a large project. Suppose the `total` claim cites `totals` by mistake:

```console
$ evidence graph "MATCH (c:Claim)-[:CITES]->(u:Unresolved) RETURN c.id AS claim, u.id AS missing"
claim	missing
"total"	"totals"
```

### Looking at Definitions

You can query any field of an evidence file, including `[meta]`:

```console
$ evidence graph "MATCH (e:Evidence) WHERE e.visibility = 'public' RETURN e.id AS id, e.evid AS file"
id	file
"scores"	"data/scores.csv.evid"
$ evidence graph "MATCH (e:Evidence)-[:HAS_COMMAND]->(p:Command) RETURN e.id AS id, p.name AS production, p.run AS run ORDER BY id"
id	production	run
"card"	"render"	["sh","-c","echo \"$(cat {input.top}) leads with a team total of $(cat {input.total}).\" > {output}"]
"top"	"rank"	["sh","-c","sort -t, -k2 -nr {input.table} | head -n 1 | cut -d, -f1 > {output}"]
"total"	"sum"	["awk","-F,","{{ s += $2 }} END {{ print s }}","{input}"]
```

Aggregates work too—for example, `RETURN count(e) AS knowledge`.

## Printing Part of the Graph

A query that returns a path, or has no `RETURN` clause at all, prints the matched subgraph
as DOT. That lets you render just the neighborhood you care about:

```console
$ evidence graph "MATCH p = (:Evidence {id: 'card'})-[:HAS_COMMAND]->(:Command)-[:INPUT]->(:Evidence) RETURN p"
digraph evidence {
  "card" [label="Evidence: card"];
  "top" [label="Evidence: top"];
  "total" [label="Evidence: total"];
  "card#command:render" [label="Command: card#command:render"];
  "card" -> "card#command:render" [label="HAS_COMMAND"];
  "card#command:render" -> "total" [label="INPUT"];
  "card#command:render" -> "top" [label="INPUT"];
}
```

## Queries in Scripts

With `--json`, the output is a JSON object: `graph.nodes` and `graph.edges` hold the
matched part of the graph, and `graph.result` holds the columns and rows of a `RETURN`:

```console
$ evidence graph --json "MATCH (e:Evidence {id: 'total'})-[:HAS_COMMAND]->(p) RETURN e.id AS id, p.name AS production"
{
  "graph": {
    "edges": [],
    "nodes": [],
    "result": {
      "columns": [
        "id",
        "production"
      ],
      "rows": [
        [
          "total",
          "sum"
        ]
      ]
    }
  },
  "version": 1
}
```

A dependency query like the ones above makes a solid CI check. For example, it can list
every document that depends on a dataset about to be replaced so its owners can be
notified in advance.
