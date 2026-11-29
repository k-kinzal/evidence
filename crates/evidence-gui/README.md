# Evidence Workbench

> [!NOTE]
> `evidence-gui` is an experimental application built on Evidence. Core remains the project's priority.
> The workbench is a reference client for exercising real projects and finding gaps and bugs in Evidence.

## Launch

```sh
cargo run --locked --manifest-path crates/evidence-gui/Cargo.toml --target-dir target -- .
```

The positional argument is a project directory or any directory inside it. With no argument,
the workbench tries the current directory, then offers to open, initialize, or clone a project.
The desktop build uses GPUI and its [platform requirements](https://docs.rs/gpui/0.2.2/gpui/#dependencies).
The manifest and lockfile live alongside the desktop code so normal Core builds keep their own
dependency set.

## Workflows

- **Trace evidence.** Focus a pair in **Evidence graph** or press **⌘K** / **Ctrl+K** to find one
  by title, ID, path, or tag. Grounds are on the left and users are on the right. Follow a node
  to move the focus, or filter by citation, production input, or membership. A dashed link
  selects fixed revisions.
- **Review a change.** Open **Review queue** and inspect the pair's reasons, claims, cited ranges,
  and pinned excerpts. **Pin** records the current resolved versions after review. Open
  **Coverage** for subject, usage, and requirement reports.
- **Inspect or change a definition.** **Add evidence** creates a definition from a template.
  **Files** previews the working files and opens them in the system's associated applications
  for editing. Refresh after external changes with **⌘R** / **Ctrl+R**.
- **Update or reproduce.** **Update** offers a preview, offline operation, a target, and parallelism.
  Core uses the same update path for recorded-content restoration and production runs.
  **Activity** shows the result of each operation in the current session.
- **Audit history and resolve conflicts.** **History** shows immutable records, their parent links,
  and local run or pin events. Compare revisions, inspect a conflict, or record a revert.
  **Branches & peers** handles branch operations, peer configuration, and transfers.
- **Inspect evaluations.** **Assessments** displays recorded citation evaluations and can run or
  replay the assessment extension. An assessment records what was judged against which versions.
- **Use the underlying interfaces.** **Graph query** exposes read-only GQL. **Project settings**
  shows effective settings and their sources and gives access to local store maintenance.

For a walkthrough with this repository, search for `spec.model`. Follow a citation back to
`agents`, then select a downstream specification and inspect its claims. The workbench's own
design and implementation are linked through `design.evidence-gui`. Opening a project and
browsing are inspection operations. Update and clone can run commands declared by the project.

## Development

```sh
cargo test --locked --manifest-path crates/evidence-gui/Cargo.toml --target-dir target
```

See [Design](DESIGN.md) for the screen model, semantics, and responsibility boundaries.
The native input implementation is adapted from the GPUI input example under Apache-2.0.
