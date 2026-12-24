# evidence

The Core library for tracking provenance, freshness, and reproduction of knowledge built from
files. The [client](../evidence-client/README.md) and extensions use this crate to work with projects. The Core interprets
evidence definitions and decides what to adopt. It uses [`evidence-ledger`](../evidence-ledger/README.md)
for record histories, synchronization, object storage, and atomic adoption.

**Role:** one deep module with one entry point. Open a `Project` once, then ask it questions
or tell it to change something. What the caller never has to know:

- where the project root and its `.evidence/` directory are, and how configuration layers merge;
- how knowledge is discovered and how the dependency graph is built;
- how ids and paths resolve to knowledge;
- the clock, the project lock, and the object store layout;
- how commands run, and how results are checked, stored, and propagated.

## Rust library contract

| API | Behavior |
|---|---|
| `Extension` | Define the typed request, response, and error for an operation an application can register and call through `evidence-client`. |
| `Project::add` and `Project::remove` | Create an evidence definition or remove the selected knowledge. Removal deletes a subject inside the project unless `keep_subject` is set, and keeps subjects outside it. Knowledge rendered by a template is removed through its template's input. The project refreshes its loaded workspace after a successful operation. |
| `Project::show` and `KnowledgeView` | Read Core's view of the declaration (`definition`), loaded worktree state (`state`), currency status, and direct relationships. JSON omits absent optional fields and omits `working_differs` when false. That flag compares a generated subject on disk to its adopted snapshot. |
| `Project::inspect` | Resolve current or fixed subject versions (`SubjectSnapshot`), content and storage, and the ranges and freshness of claims. |
| `Project::record` and `RecordTransaction::record_derived` | Capture exact claim inputs and atomically adopt opaque derived payloads with their evidence inputs and companion files. |
| `Project::version_log` and `Project::version_diff` | Read the causal Ledger history of an evidence ID, which also works after its knowledge is removed, and compare a recorded version with another or with the worktree. |
| `Project::verify_store` | Check local objects and the shared roots in the Git lockfile. `StoreCheck` gives the count checked and sorted, deduplicated corrupt IDs. `Project::gc` also verifies the local Ledger replica. |
| `Project::prune_store` | Keep snapshots required by current definitions and state, fixed citations, and registered derived records. Passing `true` for `drop_history` also permits dropping snapshots kept solely by local run/pin history. The history events and Ledger records are preserved. The default retention policy for CLI garbage collection keeps local history snapshots. |
| `Project::fingerprint` | A process-local change hint over paths and metadata. A changed value prompts `reload`. Use snapshot IDs for content identity. |
| `Project::at` | Set the project clock used for status, pinning, updates, and derived record timestamps. |
| `format::render` | Encode the original evidence definition as TOML, preserving opaque extension annotations. Keep runtime state in the worktree state store. |
| `PinOptions::by` | Override the configured `user.name` for the local pin record. |

The Rust package exports these APIs for extensions and embedders. Diagnostic prose,
fingerprint values, and TOML formatting can change between releases.

## Interface

```rust
use evidence::{PinOptions, Project, UpdateOptions};

# fn main() -> evidence::Result<()> {
# let dir = tempfile::tempdir().unwrap();
# let root = dir.path();
let mut project = Project::init(root)?;               // or Project::open(dir)
std::fs::write(root.join("notes.md"), "Written by hand.\n").unwrap();
std::fs::write(
    root.join("notes.md.evid"),
    format!(
        "\"$schema\" = \"{}\"\nid = \"notes\"\n",
        evidence::format::EVID_SCHEMA_URL
    ),
).unwrap();
project.reload()?;

project.update(&UpdateOptions::default())?;           // run commands that are due or stale
project.pin(&PinOptions {                              // record claims (explicit targets only)
    targets: vec!["notes".into()],
    ..PinOptions::default()
})?;
for status in project.statuses() {
    println!("{} {}", status.currency, status.id);     // ok, due, stale, …
}
let inspect = project.inspect();
let notes = inspect.subject("notes", evidence::format::RefVersion::Current)?;
assert_eq!(notes.text(None)?, "Written by hand.\n");
# Ok(()) }
```

| Ask | Change |
|-----|--------|
| `knowledge`, `get`, `find`, `select`, `problems` | `update` (with `UpdateOptions`: targets, force, isolated, dry run) |
| `status`, `statuses`, `show`, `inspect`, `validate` | `pin` (with `PinOptions`: targets, by, dry run) |
| `dependencies`, `dependents`, `downstream` | `add`, `remove` |
| `open_object`, `snapshot_text`, `verify_store` | `gc`, `prune_store` |
| `branches`, `version_log`, `version_diff` | `change_branch`, `switch_branch`, `merge_branch`, `resolve_version`, `revert_version` |
| `config`, `fingerprint` | `reload` |

Worktree updates take `&mut self`, hold the project lock, and leave the project reloaded.
Derived record transactions share that lock. `Project::at(time)` evaluates freshness at a fixed time.

The result types (`KnowledgeStatus`, `UpdateReport`, `PinReport`, …) serialize to
the CLI's `--json` output.

The `format` module is the public API of the declarative file formats, and `state` holds worktree runtime state.

- `format`: the declaration types (`EvidenceFile`, `EvidenceEntry`, `Evidence`, `KnowledgeOrigin`, `Command`, `Reference`, `Config`, …), `parse`, `render`, `evid_schema`, `config_schema`, and `lineage_schema`;
- `state`: runtime worktree state (`State`, `ContentRecord`, `RunRecord`, `PinRecord`, `PublicSnapshot`, `ConfidentialSnapshot`, …).

## What `update` does for one command

1. **Plan:** commands that are due, stale, or requested, in topological order of their
   inputs. Commands on the same level run in parallel threads. Manual citations never
   cause a run.
2. **Materialize inputs:** each input's adopted (Current) or fixed (Revision) version is
   copied to a temporary path, and that exact version is what gets recorded.
3. **Run** the command into a temporary `{output}`, or capture standard
   output with `stdout = true`. Runs never use a shell, and each has a timeout.
4. **Check** the result:
   - it is well-formed (JSON, JSONL, TOML) and matches the declared `schema` (if any);
   - the lineage follows its format and names parts that exist (if `run` names `{lineage}`);
   - `[commands.<name>.verify]` exits with 0 (if declared).
5. **Adopt or keep:** on success, the subject and run record (and any `reproduce.locate`
   values) are adopted together through a journal (a crash leaves the old or the new state,
   never a mix). On failure, everything stays as it was and the failure is recorded.
6. **Propagate** to commands that use the result as an input (or, with `isolated`, only
   report them as affected). Manual citations are never pinned by `update`.

## Inside

The public surface is defined in `lib.rs`, with public `format` and `state` modules.

| Module | Hides |
|--------|-------|
| `project` | The `Project` facade: sequencing, target resolution, and the clock |
| `layout` | Project discovery, configuration layers with origins, and the paths of the Ledger stores |
| `workspace`, `derivation` | Discovery (honors `.evidenceignore`; never enters directory subjects), definitions rendered by templates, typed edges (`input`, `claim`), the command graph and its levels |
| `update`, `exec`, `reproduce`, `subject_schema`, `snapshot`, `lineage` | Runs, reproduction, inputs and outputs, checks, locators, snapshots, and which parts of an output rest on which inputs |
| `history` | Evidence record schema, merge and adoption policy, branches, diffs, GC, and peer synchronization |
| `status`, `inspection`, `pin`, `fingerprint`, `graph`, `reliability` | Currency and reasons; unreliable marks and what they reach; claim evaluation against `Current` and `Revision` references, resolved claim selections, pins, GQL property graph |
| `derived`, `adoption`, `protection`, `plain`, `replay`, `storage_policy` | Opaque derived records, unified `SharedContent` adoption, worktree state protection, confidentiality, and restoration |
| `add`, `remove`, `store`, `validate` | Scaffolding, removal, pruning, validation |
| `format`, `state` | Declarative `.evid`/config formats and runtime worktree state (public) |

## Tests

These tests run real commands (`cp`, `sh`, `jq`, and `git` with local repositories), so they
need a Unix-like system.

- `tests/acceptance.rs` exercises updates, pinning, and fixed revisions through
  project workflows.
- `tests/project.rs`: end-to-end behavior through `Project` only. Covers:
  - pipelines, propagation, `force` / `isolated` / dry run;
  - intervals;
  - failures that keep the last good result;
  - fixed revisions;
  - directory sources with git locators;
  - confidentiality of snapshots and pins;
  - validation;
  - version history and merges;
  - pruning;
  - locking.
- `tests/format.rs`: parser diagnostics and the generated schemas.
- `tests/add.rs`: library scaffolding and removal of evidence definitions.
- Unit tests next to the code, including property tests of graph planning on random DAGs
  (`src/graph_props.rs`).

License: MIT OR Apache-2.0.
