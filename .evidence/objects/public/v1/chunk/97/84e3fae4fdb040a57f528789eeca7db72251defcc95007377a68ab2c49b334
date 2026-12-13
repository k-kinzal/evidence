# Workbench design

## Purpose and boundaries

The workbench is an experimental Evidence application and an integration surface for Core.
It accesses projects through `evidence_client::Client`, calls typed Core operations, and invokes
citation evaluation through the registered assessment extension. GPUI owns presentation,
selection, navigation, and local session feedback. Core and Ledger own graph semantics,
freshness, reproducibility, storage policy, adoption, conflict handling, and durable records.

Opening a workspace displays its known graph links while freshness and validation run in the background.
File previews, coverage, history, and graph queries load on demand. Operations run off the UI thread. Only one UI-initiated mutation
runs at a time. Core's locking and journal govern the same worktree when a CLI process is active.

## Desktop workspace

A project occupies one window with a project sidebar, a main pane, and a resizable inspector.
The sidebar keeps branches and peers in view. The main pane switches between the evidence
trace, evidence table, and review queue while the selection stays available in the inspector.
The toolbar holds frequent actions. The menu bar groups commands by scope and enables them
according to focus and workspace state. macOS uses the system menu bar. Other platforms use an
in-window menu bar. The macOS bundle can be launched from Finder. Open Recent lists projects opened in the current session.

Context menus target the Evidence ID, immutable record ID, branch, or peer on the clicked row.
Opening a menu on an adjacent piece of knowledge leaves the graph focus in place. Inspecting or
focusing it is an explicit action. Submenus group inspection, comparisons, and copy targets.
Changes that require choices or confirmation use a focused dialog. GPUI dispatches actions to
the same Workbench operations from menus and keyboard shortcuts.

The layout draws on the repository sidebar, graph rows, and selection details described in the
[GitKraken Desktop documentation](https://help.gitkraken.com/gitkraken-desktop/interface/).
Menu placement and contextual commands follow the
[macOS menu bar](https://developer.apple.com/design/human-interface-guidelines/the-menu-bar)
and [context menu guidelines](https://developer.apple.com/design/human-interface-guidelines/context-menus).

## Browsing the evidence graph

The trace is centered on one Evidence ID. Its ground rows feed into the selected knowledge.
From there the trace leads to its users. Color and text distinguish citation, production input,
and template definition. A dashed link means every reference represented by that link selects a fixed
revision. A source with a missing working definition stays visible and can be inspected by ID.
The trace comes from the project graph. Use Claims for the exact selections and revisions of
citations, and Overview for production inputs and their method.

Selecting a row recenters the neighborhood. Back restores the previous focus. Global find and
the evidence table use the same knowledge metadata with independent search state. Downstream Impact
uses Core's transitive traversal, where a change to the current version does not follow a
fixed-only link.

## Reviewing claims and coverage

The review queue groups distributed findings, validation diagnostics, and freshness. The
overall state of a piece of knowledge leads to reasons and affected claims. In the inspector,
current selections and recorded pinned snapshots are labeled separately. Selectors are resolved
on the appropriate subject version. Pinning is a deliberate action that records exact evidence
inputs for a judgment. Matching describes the freshness of that judgment.

Coverage separates the ranges supported in a subject, the ranges used as evidence elsewhere,
and declarations of requirements satisfied by claims. The assessment extension computes the
coverage reports and interprets the requirement annotations. The Workbench combines those
results with Core's resolved versions and selections. Evaluation archives show the method,
timing, exact targets, and the outcome returned by the assessment extension.

## Updating and reproducing

The interface shows production commands, input references, run reasons, and reconstruction
commands when declared. Update presents a plan on request. Applying an update asks Core to
evaluate the current state and run the applicable workflow. Its results include production
outcomes, definition diagnostics, affected claims, restoration, and synchronization findings.
An invalid definition marks the plan or result as needing attention, and Review shows the
diagnostic after the update. Reproduction and
confidentiality are displayed through the available content, storage and record metadata,
and the issues emitted by Core. The GUI never substitutes a working file for a fixed citation.

## History and synchronization

History is scoped to an Evidence ID. The revision table shows the branch and parent count.
A piece of knowledge with no reachable records has an empty revision table. Opening a record shows the full parent IDs and other immutable fields. The Compare submenu names each
parent and uses exact record IDs. Local run and pin events appear separately. Diffs and reverts
use Core's version resolution.
A branch conflict stays visible in Review, where the user can inspect the recorded sides or
prepare the working definition for manual resolution. Peer exchange and configuration use
the Core interfaces for clone, update, and push. Authentication and confidentiality remain
the responsibility of those interfaces and the extension.

## Settings and tooling

The project settings show effective values and their origin. GQL passes through the Client
query interface. The activity screen gives session feedback for updates, pins, sync, and
other commands. Durable history stays in Evidence rather than the workbench.
