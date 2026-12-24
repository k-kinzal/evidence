# evidence-cli

`evidence` tracks how subjects are produced, which claims cite them, and what needs
attention. Install with `cargo install --path crates/evidence-cli`. Rust programs can use the
same operations through [`evidence-client`](../evidence-client/README.md).

| Command | Purpose |
|---------|---------|
| `evidence init [--bare] [PATH]` | Create a worktree or bare peer |
| `evidence clone REMOTE [DIR]` / `push [REMOTE]` | Exchange histories and shared objects |
| `evidence branch` / `switch` / `merge` / `resolve` / `revert` | Work with branches and versions |
| `evidence log ID` / `diff TARGET [OTHER]` | Inspect recorded history and changes |
| `evidence gc` | Check records and objects and remove unreferenced snapshots |
| `evidence update [TARGET…]` | Recover interrupted updates, synchronize members, restore shared snapshots, and refresh productions in dependency order |
| `evidence reproduce [TARGET…]` | Re-execute recorded commands in an isolated workspace and verify that they produce the same content |
| `evidence status` | Show evidence that needs attention, interrupted updates, and diagnostics for definitions and configuration |
| `evidence graph [QUERY]` | Show the property graph of the definitions, or query it with read-only GQL (the `evidence-graph` extension) |
| `evidence config list [--show-origin]` / `get` / `set [--global\|--local]` / `path` | Work with the configuration layers |
| `evidence <name> …` | Run `evidence-<name>` from `PATH` |

Update targets are IDs, subject paths, or directories of subjects. An explicit target
runs even when current. Use `--force` to run all selected productions, `--isolated` to
avoid updating dependents, `--dry-run` to see a plan, or `--jobs` to set parallelism.
Use `--offline` to skip peer access, `--branch NAME` to fetch another branch, and
`--pin TARGET` to record an editable subject or claims.

`-C DIR` sets the working directory, including for extensions. Arguments after an
extension name belong to the extension. The built-ins also accept `--json`,
`--color auto|always|never`, and `-v` for logging (`EVIDENCE_LOG` works too).

The built-ins use exit code `2` when a command cannot run and `1` for failed updates
or missing configuration keys queried with `config get`. A completed `status` inspection
exits with `0` and reports issues in its output. Its JSON result is
`{"version": 1, "status": {"knowledge": [], "diagnostics": [], "pending_adoptions": 0, "distributed": []}}`
when everything is current. Each piece of knowledge listed has a state other than `ok`.

## Graph queries

```sh
evidence graph
evidence graph "MATCH (e:Evidence) WHERE e.id = 'report'"
evidence graph "MATCH p = (:Evidence {id: 'report'})-[:HAS_CLAIM]->(:Claim)-[:CITES]->(:Evidence) RETURN p"
evidence graph "MATCH (e:Evidence) RETURN e.id AS id ORDER BY id"
```

- `Evidence` nodes expose the definition fields including `meta`, the `.evid` path (`evid`), the
  resolved subject path (`resolved_subject`), the directories containing it (`dirs`), and its
  origin (`origin`, `written` or `generated`).
- `HAS_COMMAND` and `HAS_CLAIM` connect evidence to its declarations.
  `INPUT` connects a command to an evidence node. `CITES` connects a claim to its source.
  `Template` nodes are templates: `READS` connects one to its input, and `DEFINED_BY`
  connects rendered evidence to its template.
  `SELECTS` connects a claim to what a query in its `from` selects.
  `INHERITS_UNRELIABLE` connects a claim or command to each entry marked `unreliable` that it rests on.
  Reference edges carry the declared fields such as `ref`, `at`, `path`, and `revision`.
  A missing target has the label `Unresolved`.
  Snapshots and history live outside the graph.

The full graph and matched subgraphs render as Graphviz DOT. A `MATCH` without
`RETURN` includes the matched paths. A `RETURN` with nodes, edges, or paths includes
those elements in the subgraph. Scalar-only projections render as tab-separated columns.
Use `--json` for the `graph.nodes`, `graph.edges`, and `graph.result` fields.

Queries run in memory using the read-only query grammar implemented by
[froGQL](https://github.com/pleiad/frogql/blob/main/docs/query-language.md).

## Shell completion

Install the extension with `cargo install --path crates/evidence-completions`.

- Bash: `source <(evidence completions bash)`
- Zsh: write `evidence completions zsh` to `_evidence` in a directory on `fpath`, then run `compinit`.
- Fish: write `evidence completions fish` to `~/.config/fish/completions/evidence.fish`.

The scripts ask the core for the current commands with `evidence --list-cmds` and options
with `evidence <command> --completion-helper`. To complete an extension's arguments,
provide a shell function named `_evidence_<name>`. Bash hooks populate `COMPREPLY`, Zsh
hooks use `compadd`, and Fish hooks emit one candidate per line.
