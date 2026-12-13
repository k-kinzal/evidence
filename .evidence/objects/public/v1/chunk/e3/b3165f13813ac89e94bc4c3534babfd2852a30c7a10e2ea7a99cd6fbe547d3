# The Graph

`evidence graph` shows the [knowledge graph](../model.md#the-knowledge-graph) of a project, or the
part of it that a GQL query selects. Core builds the graph and evaluates the query
([Boundary of the Core](../extensions.md#boundary-of-the-core)). The Extension passes the query on and
presents the result. It only reads, so it never changes the project.

## Output

| Request | Text output |
|---|---|
| no query | the whole graph in Graphviz DOT |
| a query that returns nodes, edges, or paths, or has no `RETURN` | the selected nodes and edges in Graphviz DOT |
| a query that returns only scalar values | a tab-separated table with a header, whose cells are JSON values |

Rust callers receive a `GraphView`. Its `report` contains Core's nodes, edges, table and
warnings. Its `render_text` method uses the original query when there are no rows. Two
queries with the same column name can still mean an empty graph and a header-only table.

With `--json`, or when the CLI passes `EVIDENCE_JSON`, the Extension writes one document holding
`version` and the complete result under `graph`. Warnings go to standard error.

## Exit Statuses

The status is 0 when the graph was read, even if the query selected nothing, and 2 when the project
could not be read or the query is invalid.
