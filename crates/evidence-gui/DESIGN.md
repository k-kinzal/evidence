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

## Browsing the evidence graph

The graph centers on one Evidence ID. Its incoming visual arrows point from grounds to that ID.
Outgoing arrows point to the pairs that use it. The arrows show the flow of knowledge from source
to dependent. Core's pair edges determine which endpoints exist and whether the relation is a
citation, production input, or membership. A dashed link means every reference represented by
that link selects a fixed revision. A source with a missing working definition stays visible.

Paging and link filters constrain what is on screen. Selecting a node recenters the neighborhood
and updates the inspector. **Back** restores the previous focus. Global find and the library
use the same evidence metadata with independent search state. The right panel can be hidden
to leave more space for the graph.

## Reviewing claims and coverage

The review queue groups distributed findings, validation diagnostics, and freshness. A pair's
overall state leads to reasons and affected claims. In the inspector, current selections and
recorded pinned snapshots are labeled separately. Selectors are resolved on the appropriate
subject version. Pinning is a deliberate action that records exact evidence inputs for a judgment.
Matching describes the freshness of that judgment.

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

History is scoped to an Evidence ID. Immutable records display their parent IDs and branch.
Local run and pin events are shown separately. Diffs and reverts use Core's version resolution.
A branch conflict stays visible in Review, where the user can inspect the recorded sides or
prepare the working definition for manual resolution. Peer exchange and configuration use
the Core interfaces for clone, update, and push. Authentication and confidentiality remain
the responsibility of those interfaces and the extension.

## Settings and tooling

The project settings show effective values and their origin. GQL passes through the Client
query interface. The activity screen gives session feedback for updates, pins, sync, and
other commands. Durable history stays in Evidence rather than the workbench.
