# Extensions

Extensions are standalone executables installed alongside `evidence` (see
[Install](../install.md)). Running `evidence NAME ARGS...` invokes the `evidence-NAME`
executable found on `PATH` with `ARGS...`. A global `-C DIR` option before `NAME` sets the
extension's working directory. The adapter passes explicit JSON, color, and verbosity settings
as `EVIDENCE_JSON`, `EVIDENCE_COLOR`, and `EVIDENCE_VERBOSE`.
`evidence` exits with the extension's exit status, or with `2` if the extension cannot be
started.

`evidence --list-cmds` lists all built-in commands alongside the extensions found on
`PATH`.

| Command | Program | Description |
|---------|---------|-------------|
| [evidence assess](evidence-assess.md) | `evidence-assess` | Measure coverage and assess how well citations support claims |
| [evidence wiki](evidence-wiki.md) | `evidence-wiki` | Browse, search, serve, and build a project as a wiki |
| [evidence daemon](evidence-daemon.md) | `evidence-daemon` | Serve a worktree or bare peer over TCP |
| [evidence reconcile](evidence-reconcile.md) | `evidence-reconcile`, `reconciled` | Maintain registered worktrees with one local controller |
| [evidence completions](evidence-completions.md) | `evidence-completions` | Generate shell completion scripts |

Rust applications register implementations of Core's `Extension` trait with `evidence-client`
and call them with typed requests. See the README in `crates/evidence-client/` for examples.

## See Also

[Writing Extensions](../book/customizing/extensions.md),
[Global Options](setup.md#global-options)
