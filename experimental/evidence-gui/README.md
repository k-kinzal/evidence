# Evidence Workbench

> [!NOTE]
> Evidence Workbench is an experimental desktop application and a reference client for Evidence.
> Core remains the project's development priority.

## Launch

On macOS, build the application bundle and open it from Finder or with `open`.

```sh
experimental/evidence-gui/macos/bundle.sh
open "target/evidence-desktop/Evidence Workbench.app"
```

Choose **File → Open Project…** and select a project folder or any folder inside one.
The macOS build uses a local ad hoc signature. The development binary can also be run directly
on GPUI-supported systems, with an optional project directory.

```sh
cargo run --locked --manifest-path experimental/evidence-gui/Cargo.toml --target-dir target -- .
```

With no argument, the binary checks the current directory and opens the project chooser
screen if needed. See the [GPUI platform requirements](https://docs.rs/gpui/0.2.2/gpui/#dependencies).

## Desktop controls

Use the **File**, **Edit**, **View**, **Project**, **Evidence**, and **Window** menus. On macOS they
appear in the system menu bar. On other platforms they appear in the application window.
**⌘K** / **Ctrl+K** finds evidence by title, ID, path, or tag. **⌘R** / **Ctrl+R** rereads the
project, including files changed in an external editor. Drag the divider to size the inspector.

Right-click a piece of knowledge, a revision, a branch, or a peer for operations on that row. The
**Inspect**, **Compare**, and **Copy** submenus group related commands. Use the arrow keys and Enter
to navigate an open context menu. **Evidence** menu commands are also available from the inspector's
**⋯** button. The sidebar keeps the current branch, local branches, and peers in view during
inspection.

## Workflows

- **Trace evidence.** Open **Evidence Graph** to see immediate grounds and users of a piece of
  knowledge. Follow a row to move the focus. Filter by citation, production input, or template definition.
  Dashed links represent fixed revisions. **Show Downstream Impact…** follows Core's transitive
  impact.
- **Review a change.** Open **Review Queue** and inspect the reasons, claims, selected ranges, and
  pinned excerpts of the selected knowledge. **Pin Evidence…** records the resolved versions after
  review. **Coverage** shows subject, usage, and requirement reports.
- **Inspect or revise a definition.** **Project → Add Evidence…** creates a definition from a
  scaffold. **Files** previews the working files and opens them in their associated applications.
- **Update or reproduce.** **Project → Update Project…** offers a preview, offline operation,
  a target, and parallelism. Core restores recorded content and runs applicable productions.
  **Activity** shows the results of operations in the current session.
- **Audit history and resolve conflicts.** **History** lists immutable records for the selected
  ID and shows local run or pin events below them. Open a record to inspect its parent IDs or
  right-click a revision to compare it with a specific parent or the working copy. Reverting
  records a new version. **Review Queue** exposes the recorded sides of a conflict.
- **Inspect evaluations.** **Assess** in the inspector displays `<subject>.asse` evaluation reports
  and runs `verify` through the assessment extension.
- **Inspect the underlying project.** **Branches & Peers** handles branch management and
  exchange. **Graph Query** runs read-only GQL. **Project Settings** shows the effective settings
  and their sources and provides local store maintenance.

For a walkthrough with this repository, find `spec.model`, follow its citation to `agents`, then
inspect a downstream specification. The workbench's design and implementation are linked through
`design.evidence-gui`. Opening and browsing a project are inspection operations. Update and clone
can run commands declared by the project.

## Development

```sh
cargo test --locked --manifest-path experimental/evidence-gui/Cargo.toml --target-dir target
```

See [Design](DESIGN.md) for the interaction model, semantics, and responsibility boundaries.
The text input is adapted from the GPUI input example under Apache-2.0.
