# evidence update

## Name

evidence-update - Recover, restore, and refresh evidence in dependency order

## Synopsis

```text
evidence update [--force] [--isolated] [-n | --dry-run] [-j <JOBS> | --jobs <JOBS>]
                [--offline] [--branch <BRANCH>] [TARGET...]
evidence update --pin <TARGET>... [-n | --dry-run] [--offline]
```

## Description

`evidence update` brings a project up to date. It advances every subject to the version
its evidence file calls for, runs any productions that need to run, and records the
results in the ledger. With `--pin`, it instead records editable subjects and the versions
their claims cite (see [Recording Pins](#recording-pins)).

An update proceeds in this order:

1. **Lock and recover.** Acquires the project lock, then completes any interrupted
   adoption remaining in the journal (see
   [Locking and Recovery](setup.md#locking-and-recovery)). A dry run performs no recovery
   and acquires the lock only when contacting peers.
2. **Record definitions.** Records every evidence file whose content differs from the
   version applied in this worktree as a new `define` version on the current branch, with
   the applied version as its parent. A deleted evidence file is recorded as a version
   that removes the definition. Skipped when `--dry-run` is specified.
3. **Fetch.** Unless `--offline` is specified, connects to every peer configured via
   `remote.NAME.url` and fetches records on the current branch (or `--branch`) that this
   project does not yet have, along with their ancestors. When targets are given, only
   records for those targets and their dependencies are fetched. Fetched records are
   stored even during a dry run. If any peer is unreachable, the update stops with an
   error while keeping definitions recorded in step 2.
4. **Adopt.** For each evidence ID, writes the branch's current version into the
   worktree: its evidence file and, if the version carries a snapshot, its subject. When
   peers have recorded concurrent versions of an ID, compatible changes are combined into
   a `merge` version; otherwise a `conflict` version is recorded, the worktree keeps its
   version, and the ID is reported as `conflict` (see
   [evidence resolve](evidence-resolve.md)). An incoming version never overwrites an
   unrecorded local edit (`local-edit`), and a pair whose snapshot cannot be obtained from
   any peer is reported as `missing-object`. Pairs that depend on a blocked ID are held
   back as `waiting`. Blocked pairs do not run in this update.
5. **Synchronize members.** Lists declaring `[members]` create, move, or remove their
   members' evidence files to match the list.
6. **Restore.** Restores subjects that are missing from the worktree but have an accepted
   snapshot, either from a shared plaintext snapshot or by replaying from the exact
   versions of their inputs. A restored subject is not run again unless `--force` is
   specified.
7. **Run.** Schedules productions level by level in dependency order so each production
   runs after the productions that write its inputs. Up to `--jobs` productions within a
   level run in parallel. Each run reads its inputs from the object store, executes its
   `run` command, and—if it succeeds—adopts the new subject, its generated claims, and
   their pins in a single journal transaction. A failed run records only the failed
   attempt and leaves the previous subject intact.
8. **Record results.** Records each accepted run as a `run` version. If `gc.auto` is
   enabled, verifies the object store (see [evidence gc](evidence-gc.md)).

Discovery diagnostics are included in the update report, including for a dry run. Valid
productions can run even when another definition was rejected. With explicit targets,
diagnostics are reported for selected pairs, pairs whose productions run, and evidence
files matched by target paths, including rejected files.

### Which Productions Run

Without targets, a production runs whenever one of the following reasons applies (printed
after each result):

| Code | Message |
|------|---------|
| `never-run` | `never run; run evidence update` |
| `due` | `interval INTERVAL elapsed since TIME` (the production declares `interval`) |
| `production-changed` | `the production definition changed since the last run` |
| `input-changed` | `input NAME changed (OLD -> NEW)`, or `upstream ID changed in this run` |
| `storage-changed` | the storage policy of the subject or its dependencies changed |
| `output-missing` | `subject was deleted; evidence update restores it` |
| `modified` | `subject differs from the adopted version ...; evidence update replaces it` |
| `member-changed` | `its entry in PARENT changed` |
| `requested` | the production was named as a target |
| `forced` | `--force` was given |

A produced subject that was edited or deleted manually is therefore restored: the
production runs again and writes the adopted version. Productions whose last attempt
failed are retried only when one of these reasons applies.

A `TARGET` may be an evidence ID, the path to a subject or evidence file, or a directory.
A directory selects every pair whose subject or evidence file resides inside it, and the
project root selects every pair. A named target runs even when already current (reason
`requested`). Unnamed pairs do not run for their own reasons; they run only if an input
they read changes during this update. With `--isolated`, dependent pairs do not run at
all; their IDs are listed under `Affected:` instead. Naming a target that has no
productions emits a `note` and is not an error.

An update never rewrites claims. Pairs whose inputs or references changed without
running—typically editable documents that cite the changed knowledge—are listed under
`Affected:`. Their claims become `stale`; review them and run `evidence update --pin ID`.

### Subject Schemas

When a pair declares a [subject schema](guides/evid-format.md#schema), update checks
candidate production results before adopting them and reports violations in working
subjects, including editable ones. A schema violation exits with status 1. Fix the
definition if it declares the wrong constraints, or fix the content to match the
constraints. Editable subjects keep their current working content during this check.

### Recording Pins

With `--pin`, no productions run and nothing is fetched beyond the specified targets. For
each target, `update --pin`:

1. Records the subject as it currently exists on disk (for pairs without productions,
   this is how an edited subject receives a new version).
2. Pins every selected claim by resolving each claim's selector against the subject and
   each reference against the current version of the cited pair, recording those versions
   along with `user.name` and the timestamp.

These versions are recorded as a `pin` version on the current branch. A target is an
evidence ID or path, optionally followed by `#CLAIM` to pin a single claim; `ID#CLAIM`
can be repeated. A target without claims records only its subject.

Pinning is atomic across targets. If a subject fails its declared schema or if any selected claim cannot be pinned (for example,
because its selector no longer matches the subject), nothing is recorded for any target,
and the remaining targets are reported as `Would pin`. Pinning is also refused while a
target contains conflict markers, or while a target has a `local-edit`, `missing-object`,
or `waiting` issue after fetching.

## Options

`TARGET...`
: Evidence IDs or paths to update, as described in
  [Which Productions Run](#which-productions-run). Without targets, every production with
  a reason runs. Cannot be combined with `--pin`.

`--force`
: Run every selected production regardless of whether it has a reason, reporting the
  reason `forced`. Without targets, every production in the project runs. Fixed input
  revisions declared in the evidence file are still respected. Cannot be combined with
  `--pin`.

`--isolated`
: Run only the named targets. Pairs that depend on them do not run, even when their inputs
  change; their IDs are listed under `Affected:`. Has no effect without targets. Cannot be
  combined with `--pin`.

`-n`, `--dry-run`
: Show what would happen without modifying the worktree. Records are still fetched from
  peers (unless `--offline` is specified) and stored so the plan reflects them, but
  nothing is adopted, restored, run, or recorded. Productions that would run are shown as
  `would run`, and incoming versions as `incoming` or `diverged`. With `--pin`, displays
  `Would pin` and records nothing.

`-j <JOBS>`, `--jobs <JOBS>`
: Run at most `JOBS` productions concurrently. Defaults to `execution.jobs`, or the number
  of CPUs if unset. `0` is treated as `1`. Cannot be combined with `--pin`.

`--offline`
: Do not contact any peer; operate only on locally stored records. Combine with `--pin` to
  record a pin without fetching first.

`--branch <BRANCH>`
: Fetch records for `BRANCH` instead of the current branch and stop. The worktree is not
  modified and no productions run; use [evidence switch](evidence-switch.md) to work on
  the fetched branch or [evidence merge](evidence-merge.md) to integrate it. Naming the
  current branch has the same effect as omitting the option. With `--offline`, nothing is
  fetched. Cannot be combined with `--pin`.

`--pin <TARGET>...`
: Record the selected subjects and pin their claims, as described in
  [Recording Pins](#recording-pins). Requires one or more targets; every argument after
  `--pin` is treated as a target.

See [Global Options](setup.md#global-options).

## Configuration

`remote.NAME.url`
: Peers to fetch from. Every configured peer is contacted unless `--offline` is specified.

`branch.NAME.remote`
: When set for the current branch, only versions recorded locally or received from that
  peer can become the branch's current versions.

`execution.jobs`
: Default value for `--jobs`.

`execution.timeout`
: Default timeout for each production command, such as `"10m"`. Individual productions may
  declare their own timeout.

`store.encryption`, `store.path`
: Whether new snapshots are encrypted (default `true`) and the location of the object
  store.

`user.name`
: Author recorded on new versions and `pinned_by` metadata on pins.

`gc.auto`
: When `true`, `update` verifies and cleans the object store once it holds at least 1024
  records, at most once per day.

`discovery.ignore`
: Paths skipped when discovering evidence files.

## Output

Lines are printed in this order:

- `Received N record(s).` when records were fetched from peers.
- One line per distributed issue: `CODE  ID  MESSAGE`. Codes are `conflict`, `local-edit`,
  `missing-object`, `waiting`, and (with `--dry-run`) `diverged` (would integrate
  concurrent versions) and `incoming` (would adopt a new definition).
- One line per definition or subject schema diagnostic, showing its severity, code,
  location if known, and message.
- One line per list member that changed: `added`, `moved`, `removed`, `kept`, or
  `skipped`, followed by `member KEY of PARENT  EVIDENCE-FILE` and, for `kept` and
  `skipped`, the reason.
- `note      MESSAGE` for selected pairs that were not run (nothing to run, or a locked
  snapshot requiring its inputs).
- `restored  ID` for each subject restored from a snapshot.
- `Everything is up to date.` if none of the above occurred and nothing ran.
- One line per production: status, `ID/PRODUCTION`, details, and reasons. The status is
  `changed` (a new subject was adopted), `unchanged` (the run produced the same bytes as
  the adopted version), `failed`, or `would run`. Details include
  `subject changed SNAPSHOT` or `subject unchanged SNAPSHOT`, `claims +ADDED ~UPDATED
  -REMOVED =UNCHANGED` for productions that write claims, and `pinned N`. A failed run is
  followed by an indented error line.
- `Affected: ID, ...` as described above.

With `--pin`, each target prints `Pinned ID  N claim(s)` (`Would pin` with `--dry-run` or
when another target failed), or `Cannot pin ID  REASONS`.

With `--json`, the result key is `update`. Its object contains `dry_run`, `runs`, and
`affected`, plus `skipped` (`id`, `code`, `message`), `members`, `fetched`, `distributed`
(`id`, `code`, `message`), `restored`, `schema_issues`, and `diagnostics` when non-empty.
Each discovery diagnostic contains `severity`, `code`, and `message`, and may also carry
`file`, `line`, and `pointer`. Each schema issue groups diagnostics by evidence `id`.
Each entry in `runs` contains `id`, `production`, `writes`, `reasons` (`code`, `message`),
`status`, `run`, `content`
(`changed`, `snapshot`, `previous`), `claims`, `pinned`, `inputs` (`name`, `id`,
`snapshot`, `fixed`, and optional `fragment`), `message`, and `duration_ms`. With `--pin`, the result key is
`pin`, containing `dry_run`, `recorded`, and `pairs` (`id`, `pinned`, and `failed` with
`claim` and `reasons`). A pinned claim carries `claim`, `subject`, `fragment`, and
`evidence` (each entry has `key`, `snapshot`, and optional `fragment`). A pin rejected
before planning can return `{ "recorded": false, "error": "…" }` under `pin`.
Each member change has `parent`, `key`, `action`, `evid`, and an optional `message`.

## Exit Status

`0`
: The update completed without errors in scope.

`1`
: A definition or subject schema requires attention, a production failed, a pin could
  not be recorded, a locked snapshot could not be restored, or (outside `--dry-run`)
  the update left a `conflict`, `local-edit`, or `missing-object` issue. Discovery
  warnings alone do not change the exit status.

`2`
: The update could not run: no project found, an invalid target, an unreachable peer, a
  held project lock, or invalid configuration.

## Examples

The first update runs every production that has never run.

```console
$ evidence update
changed   decisions/extract  subject changed sha256:1e34842b1376  never run; run `evidence update`
```

After `notes` changes, preview the update and then run it. `decisions` runs because its
input changed; `summary`, which cites `decisions`, is affected and now needs review.

```console
$ evidence update --dry-run
would run decisions/extract    input `notes` changed (sha256:6cde02bc29ce -> sha256:c730e91c1e10)
Affected: summary
$ evidence update
changed   decisions/extract  subject changed sha256:96ce9582bf86  input `notes` changed (sha256:6cde02bc29ce -> sha256:c730e91c1e10)
Affected: summary
$ evidence update
Everything is up to date.
```

Run a single target and leave its dependents for later. Because `upper` reads `decisions`,
it would also have run without `--isolated`.

```console
$ evidence update --isolated decisions
changed   decisions/extract  subject changed sha256:9d55f5d223a3  requested
Affected: summary, upper
$ evidence update
changed   upper/shout  subject changed sha256:f2d5fe63d508  input `decisions` changed (sha256:ddc7c8938304 -> sha256:9d55f5d223a3)
```

A produced subject edited manually is replaced with the adopted version. Here the run
produces the same bytes as before, so the status is `unchanged`.

```console
$ echo junk > upper.txt
$ evidence update
unchanged upper/shout  subject unchanged sha256:f2d5fe63d508  subject differs from the adopted version sha256:f2d5fe63d508; `evidence update` replaces it
$ cat upper.txt
- WRITE THE CLI IN ZIG.
- ADD A TEST.
```

Changing a production's `run` command triggers a re-run.

```console
$ evidence update -n
would run upper/shout    the production definition changed since the last run
$ evidence update -j 2
changed   upper/shout  subject changed sha256:a1e3677726ce  the production definition changed since the last run
```

A production with `interval = "2s"` becomes due after two seconds.

```console
$ evidence update
unchanged clock/tick  subject unchanged sha256:1b482239066a  interval 2s elapsed since 2026-11-28T07:24:26.312608Z
```

Run every production regardless of whether it has a reason.

```console
$ evidence update --force
unchanged clock/tick  subject unchanged sha256:1b482239066a  forced
unchanged decisions/extract  subject unchanged sha256:9d55f5d223a3  forced
unchanged upper/shout  subject unchanged sha256:a1e3677726ce  forced
```

After revising the summary, pin it to the versions it now cites. Pin a single claim with
`ID#CLAIM`.

```console
$ evidence update --pin summary
Pinned summary  1 claim(s)
$ evidence update --pin 'summary#language'
Pinned summary  1 claim(s)
```

A claim whose selector no longer matches cannot be pinned, and nothing is recorded for any
target.

```console
$ evidence update --pin notes summary
Would pin notes  0 claim(s)
Cannot pin summary  range heading=# Summary: heading `# Summary` not found
```

A failing production exits with `1` and leaves the previous subject intact, if one exists.

```console
$ evidence update
failed    out/gen    never run; run `evidence update`
          `sh` exited with code 3
```

Fetch a branch from a peer for review. The worktree stays on the current branch.

```console
$ evidence update --branch proposal
Received 1 record(s).
```

Concurrent versions that cannot be merged automatically are recorded as a conflict.

```console
$ evidence update --dry-run notes
Received 1 record(s).
diverged  notes  would integrate concurrent versions
note      nothing to run: `notes` has no productions (its editable subject is maintained separately)
$ evidence update
conflict  notes  unresolved subject
```

An unreachable peer stops the update. Pass `--offline` to work without contacting peers.

```console
$ evidence update
error: TCP peer: Connection refused (os error 61): Connection refused (os error 61)
$ evidence update --offline
Everything is up to date.
```

## See Also

[evidence status](evidence-status.md), [evidence log](evidence-log.md),
[evidence switch](evidence-switch.md), [evidence resolve](evidence-resolve.md),
[evidence push](evidence-push.md),
[Recording Knowledge](../book/basics/recording-knowledge.md),
[Citing Knowledge](../book/basics/citing-knowledge.md),
[Working with Peers](../book/basics/working-with-peers.md),
[Acquisitions and Reconstruction](../book/distributed/acquisitions.md),
[The Journal](../book/internals/journal.md), [Replay](../book/internals/replay.md)
