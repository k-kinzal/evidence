# Updating

AGENTS.md requires that evidence keep knowledge up to date "by detecting affected knowledge
and continuously updating it in order of dependency", and that records adopted together are
"either fully reflected or not reflected at all". [The Currency of Knowledge](freshness.md) defines what it is for knowledge to be out
of date. This chapter defines what is done about it: how generated knowledge is produced
again, in what order, under what conditions a result becomes the knowledge, and how a change
travels from one piece of knowledge to the next. Only generated knowledge is brought up to
date this way. Written knowledge is never rewritten by an update. The update reports where
it has become stale, and a new judgment is recorded only by an explicit pin.

## What an Update Is

An **update** is one request to bring generated knowledge up to date. It runs automated
commands declared by `evidence[].by`, and each run passes through the same four phases: it is
**planned** because there is a reason for it, it is **run** on isolated copies of its inputs,
its result is **checked** against the schema and verification conditions the definition sets,
and a result that passes is **adopted** as the new present version. The update repeats these
phases in stages, one stage per depth of the graph, so that every stage is planned from what
the previous stages adopted.

```mermaid
flowchart TD
    prepare["prepare<br/><i>lock the project, complete interrupted adoptions,<br/>issue IDs for new knowledge, record local edits, fetch from peers</i>"]
    restore["restore content that can be restored instead of generated"]
    plan{"plan the next stage:<br/>which commands have a reason to run?"}
    run["run them, several at a time"]
    check["check each result<br/><i>well-formedness, schema, verify, locate</i>"]
    adopt["adopt each passing result atomically,<br/>record each failure"]
    report["report the runs, definition diagnostics, and affected knowledge"]
    prepare --> restore --> plan
    plan -- "some" --> run --> check --> adopt
    adopt --> plan
    plan -- "no stages left" --> report
```

An update changes the project, so it holds the project lock for its whole duration. If another
operation holds the lock, the update stops at once with exit status 2 instead of waiting,
because two changing operations that interleaved could each plan from a state the other is
about to replace. Before anything else, the update completes or discards adoptions that an
earlier operation left unfinished, issues permanent Ledger IDs for untracked `.evid` files that
omit `id`, records local edits as new versions, and fetches records from the participant's
peers, all as [The Ledger](ledger.md) specifies. From then on it works on local records only.

### Definition Diagnostics

The update report includes diagnostics from discovering and validating evidence files.
A definition rejected during discovery cannot contribute commands. The update still
plans and runs independent valid commands. Errors in scope make the update require
attention even if no command could run. Warnings are reported with their severity and
do not fail an update. A dry run reports the same kind of diagnostics in its plan.

A project-wide update reports all discovery diagnostics. An update with explicit targets
reports diagnostics for the selected knowledge, knowledge reached by command runs, and evidence
files matched by the target paths. A path can match a rejected evidence file directly,
through its default subject path, or through a containing directory.

## The Running Example, Extended

The project of [The Currency of Knowledge](freshness.md) is extended by two more generated
pieces of knowledge, so that the graph has depth: `count` is the number of players, and `mean` is computed
from `total` and `count`. The total also gains a verification condition that its result must
meet before it is adopted, which is that it must be a whole number.

```mermaid
flowchart LR
    scores["scores<br/><i>written by hand</i>"]
    total["total<br/><i>generated, verified</i>"]
    count["count<br/><i>generated</i>"]
    mean["mean<br/><i>generated</i>"]
    summary["summary<br/><i>written by hand</i>"]
    scores -- input --> total
    scores -- input --> count
    total -- input --> mean
    count -- input --> mean
    total -. "cited by claim total" .-> summary
    scores -. "line 3 cited by claim alice" .-> summary
```

```toml
# total.txt.evid, as in the previous chapter, with a verification check.
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "total"

[evidence]
from = "./scores.csv"
by = "sum"

[commands.sum]
run = ["awk", "-F,", "NR > 1 {{ s += $2 }} END {{ print s }}", "{input}"]
stdout = true

[commands.sum.verify]
run = ["grep", "-qxE", "[0-9]+", "{output}"]
```

```toml
# count.txt.evid
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "count"

[evidence]
from = "./scores.csv"
by = "count"

[commands.count]
run = ["awk", "-F,", "NR > 1 {{ n += 1 }} END {{ print n }}", "{input}"]
stdout = true
```

```toml
# mean.txt.evid
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "mean"

[evidence]
from = { total = "./total.txt", count = "./count.txt" }
by = "divide"

[commands.divide]
run = ["awk", "NR == FNR {{ t = $1; next }} {{ print t / $1 }}", "{input.total}", "{input.count}"]
stdout = true
```

## Choosing What Runs

A plain update and [currency](freshness.md) use the same comparison against the run
that produced the adopted subject. An earlier success under the declared command name
may still supply previous locator values. It cannot establish that this method produced
the adopted content. Waiting for an accepted version, an unavailable input and a failed
attempt are reported separately. The update planner also considers explicit requests,
changes earlier in the update and the retry rule below.

| Reason | Code | Arises when |
|---|---|---|
| never run | `never-run` | the command has no successful run |
| definition changed | `command-changed` | the method fingerprint differs from the adopted run, or the earlier success belongs to a different adoption |
| input changed | `input-changed` | a current input differs from the adopted run under the same comparison used for currency, including after an upstream run |
| due | `due` | `[commands.<name>.refresh].interval` has elapsed since the last run |
| modified | `modified` | the content where the subject is kept is not its adopted version |
| missing | `output-missing` | the subject's content is gone |
| protection changed | `storage-changed` | the subject's visibility policy or dependencies no longer allow its current protection |
| requested | `requested` | the knowledge was named as a target |
| forced | `forced` | the update was forced |

A failed attempt is not among the reasons. Running the same method on the same inputs again
is expected to fail in the same way, so a failed command runs again only when something it
depends on changes, when it becomes due, or when it is named. A command that reads no inputs
and has no refresh interval, such as a fetch from outside the project, likewise runs only when
its own record gives a reason, such as a changed definition or missing content, or when it is
named, since nothing inside the project can tell that its source has moved on.

An update without targets covers the whole project and runs every command that has a
reason. An update with **targets**, given as Ledger IDs, explicit `id` aliases, subject paths,
`.evid` paths, or directories that contain subjects, runs the named knowledge unconditionally,
which is how an external source is fetched again at any chosen time. The targets do not extend
upstream. A target reads the present version of each of its inputs, and that present version is
always the adopted one, which exists whether or not the input is stale (see
[The Present Version](freshness.md)). Running the stale inputs first would be a different
request, and naming them makes it. The targets do extend downstream. When a target changes,
a consumer runs in the same update if its current input from that target differs from the
input it used. For a selection, the comparison covers the selected part. With `--isolated`
the update runs only the targets and reports their dependents as affected instead.

| Request | Runs | Reported as affected |
|---|---|---|
| `evidence update` | every command with a reason, including a change to an input earlier in this update | downstream knowledge that did not run |
| `evidence update T` | `T`, and the commands downstream of `T` whose inputs changed in this update | written knowledge downstream of what changed |
| `evidence update --isolated T` | `T` only | all knowledge downstream of `T` that did not run |

A target with no automated command has nothing to run. It is noted as `nothing-to-run`, and the
rest of the update proceeds.

Only input edges cause runs. A manual citation records that a part of some knowledge was judged
against another, and no command execution follows from it. When the knowledge a manual entry
cites changes, the entry becomes stale and its knowledge is reported, but no command runs because of
it.

## Order and Parallelism

The work of an update is ordered by a graph whose nodes are automated subject producers (at
most one per piece of knowledge). A command runs after the command that produces the subject of each of its
current `from` inputs. An input fixed to a revision imposes no order, because no run can change
what it names. Since the order must be satisfiable, input edges must not form a cycle. An
update that finds a cycle stops before running anything, names the cycle, and exits with status
2. Running the commands outside the cycle would be possible, but it would leave the project in
an arbitrary partial state, and the cycle is a mistake in the definitions that has to be
repaired. This includes a producer naming its own current version in `from`. A fixed
self-reference and the previous `{subject}` provided by Core add no such edge.

The graph is divided into **stages** by depth. The first stage holds the commands that
depend on no other command, and each further stage holds those whose dependencies all lie
in earlier stages. Commands in one stage are independent of each other, so they run
concurrently, up to a number of jobs taken from `--jobs`, else from the configuration key
`execution.jobs`, else from the number of processors. Every result of a stage is checked and
adopted, in a fixed order, before the next stage is planned. Each decision to run therefore
rests on what has actually been adopted, and never on a result that does not yet exist.

The producer of a template's input is scheduled ahead of everything the template renders.
When the input is adopted or restored, Core evaluates the template again and plans the
remaining commands against the rendered definitions. The appearance or retirement of another
item keeps unchanged rendered knowledge current. A failed evaluation preserves what the template
rendered before.

## The Life of a Run

```mermaid
stateDiagram-v2
    [*] --> Preparing: planned, with its reasons
    Preparing --> Running: inputs captured and copied
    Preparing --> Failed: an input cannot be resolved
    Running --> Checking: the command exits with status 0
    Running --> Failed: it cannot start, exits otherwise, or exceeds its time limit
    Checking --> Staged: every condition for adoption holds
    Checking --> Failed: a condition does not hold
    Staged --> Failed: the definition changed during the run
    Staged --> Adopted: available to later stages of this update
    Adopted --> [*]: changed or unchanged
    Failed --> [*]: the failure is recorded, the adopted version stays
```

The enclosing update commits its staged results together. The next changing operation
recovers an interrupted update according to its commit marker. The sections below define each state in turn.

## What a Run Sees

A run is an execution of a method, and its record can only be as true as the account of what
the method was given. The knowledge a run reads is therefore handed to the command as copies
of exactly the versions that are recorded, and writing to those copies reaches neither the
knowledge nor the record. A command can still read other files, as an acquisition reads its
source outside the project, but nothing read that way is an input, and only the record says
what the result rests on.

Each input in `from` is resolved when the run is prepared, to its present version or to the
revision it is fixed to, that version is kept in the object store, and a copy of it is made for
the command. The command reads the copy, never the original. The run records exactly the
version it copied, so the record is true even if the original is edited while the command runs.
The knowledge is then reported as out of date at once, since its input no longer has the content it
read. The command receives the whole input subject, also when the input selects a part. The
selector decides only which changes make the command out of date
([The Currency of Generated Knowledge](freshness.md)). The command also receives a copy of the
present version of its own subject, if there is one, so that a method can build on its previous
result.

The command refers to what it is given through placeholders in its arguments, which
[Interfaces](interfaces.md) defines in full:

| Placeholder | Given to the command |
|---|---|
| `{input}`, `{input.snapshot}` | the copy and snapshot ID of the single declared `from` input |
| `{input.NAME}`, `{input.NAME.snapshot}` | the copy of input `NAME`, and the snapshot ID of the version copied |
| `{subject}` | the copy of the present version of the subject, if any |
| `{output}` | where the command writes the new subject (and the candidate path in `[commands.<name>.verify]`) |
| `{lineage}` | where the command reports which parts of the new subject rest on which parts of its inputs |
| `{context}` | a JSON document (version 2) describing the run: evidence ID, run ID, command name, content mode, optional `title` from `meta.title`, subject path and snapshot, evidence file path, output path, inputs with their ID, name, path, snapshot, storage class, reference, and fixed flag, and previous snapshot and locators |
| `{id}`, `{dir}`, `{root}` | the Ledger evidence ID, the evidence file's directory, the project root |
| `{cache}` | a directory of this knowledge that persists from run to run |
| `{env.NAME}` | a variable of the environment `evidence` runs in |
| `{locate.KEY}` | in `[commands.<name>.reproduce].run` only: the recorded locator value `KEY` |

The command is started directly, never through a shell, so arguments mean exactly what the
definition says. It runs in the directory of the evidence file, or in the directory `cwd`
names relative to it. It inherits the environment of the `evidence` process, extended by the
variables the definition sets in `env` and by `EVIDENCE_ID`, `EVIDENCE_ROOT`,
`EVIDENCE_SUBJECT`, `EVIDENCE_OUTPUT`, `EVIDENCE_CACHE`, and `EVIDENCE_CONTEXT` for programs
that prefer variables to arguments. Its standard input is empty unless `stdin` names a file.
The command's `timeout` sets its time limit and defaults to `execution.timeout` when configured.
The limit covers both the command and collection of its output. On Unix, commands with time
limits run in their own process groups. If the limit expires, Evidence terminates the group,
including descendants that still hold the output pipes after the command exits, and fails the
run.

The cache and the inherited environment are given to the command but are not recorded as
inputs. They exist for efficiency and for credentials, and a method whose result depends on
them cannot be reproduced from its evidence. For the same reason that credentials pass
through the environment, `{env.NAME}` is not allowed in `reproduce.locate` values, which are
recorded and published.

## Collecting the Result

A command produces the subject at `{output}`. With `stdout = true`, the command's standard
output is captured directly to `{output}`. A subject may be a file or a directory; symbolic
links in the output are rejected.

After the command succeeds and passes well-formedness, schema, and verification checks, any
`[commands.<name>.reproduce].locate` entries are evaluated: fixed values have their
placeholders filled in (without `{env.NAME}`), and locator commands run in the same way as the
command itself, with their trimmed standard output recorded as the value.

### Collecting the Lineage

Naming `{lineage}` in `run` declares that the command reports the
[lineage](model.md#lineage) of its output. The path is in the scratch directory of the run and
nothing exists there yet. Once the command has succeeded, Core reads the file, checks it against
the [fixed format](interfaces.md#lineage), and locates every part it names in the candidate subject
and in the exact input versions. What it located is recorded with the run and shared as the run is,
so the lineage of confidential knowledge stays confidential. The file itself is discarded.

Running `reproduce.run` for a recorded version reports no lineage, because it is another command.

## Definition revisions and execution observations

For each successful execution Core records the exact definition digest and path, producer
name, method fingerprint, captured inputs, typed output and available previous context.
Each input records its name, resolved Ledger ID, materialized basename, snapshot kind and
digest, storage class, fixed status and any selection digest.

The execution manifest belongs to the immutable adoption. It travels with eligible public
or protected content. For a local result or an external locator the producing participant
retains it privately under the record ID. Adoption commits the selected observation, output
and branch head together. A failed attempt leaves that selection intact.

Editing a definition, pinning, restoring bytes and reverting can carry an observation.
Only a successful execution can create one. A revert selects the observation of the chosen
version. Its parent records which head it displaced. When a merge changes the method,
the parent observations remain in history and the merged definition needs a new execution.
A restored version carries its own recorded judgments. Compare each of them with the current
grounds. A review of the displaced version supplies no judgment for the selected one.

## Conditions for Adoption

A result becomes the knowledge only when everything the definition demands of it holds. The
conditions belong to the method ([The Currency of Knowledge](freshness.md)), since
what a run may yield is part of what defines generated knowledge.

| Condition | Holds when |
|---|---|
| the command succeeded | it started, exited with status 0, and finished within its time limit |
| the subject was written | `{output}` exists and contains no symbolic links |
| the subject is well-formed | a generated JSON, JSON Lines, or TOML subject parses as its format |
| the lineage is valid | a command that names `{lineage}` wrote it there in the [fixed format](interfaces.md#lineage), and every part it names exists in the candidate or in what `from` selects |
| the subject satisfies its schema | the candidate passes the schema captured for the run, including local `$ref` targets, and the same fingerprint still applies at the adoption check |
| the subject is accepted | `[commands.<name>.verify]`, if declared, exits with status 0 and leaves the candidate's kind and digest unchanged |
| the locator is known | every `[commands.<name>.reproduce].locate` entry evaluated without error |
| the templates can render | every template that reads the current version of the subject renders valid definitions from the candidate |
| the definition is the one that ran | the evidence file, or the template and any editable input that rendered the definition, still match their captured revisions |

The last condition guards against a definition being edited while its command runs. A result
produced under one definition is not evidence for another, so nothing is adopted, and the
edit is kept.

A result that passes is adopted even if it is identical to the adopted version. The run is
then **unchanged**: its record replaces the previous one, so that it names the inputs this run
read, but the present version stays the same and nothing downstream is affected. A run that
adopts a different subject snapshot (or directory kind) or the same subject under a different
storage class is **changed**.

## When a Run Fails

A run that fails at any point—including when a command times out, violates its declared
`schema`, or fails `[commands.<name>.verify]`—adopts nothing. The adopted version, the record
of the last successful run, and any manual pins all stay as they were, and only the failed
attempt is recorded, with its time and the reason. The knowledge is reported as `failed` until a
later run succeeds, and the update exits with status 1.

Because the adopted version stays, a failure does not travel downstream. The commands that
read the failed knowledge receive no new version and so no reason to run from it. When they run for
reasons of their own, they read the version that was adopted before. This follows from the
definition of the present version: until a new result is adopted, the knowledge is what it
was. The single exception is an input that has never been produced. It has no present version
at all, so a command that reads it fails as well, naming the missing input. The rest of the
update goes on, since failures of independent knowledge have nothing to do with each other.

## Adopting Atomically

Each run stages its subject, observed input versions, run record, and per-ID adoption reference
together. Later stages of the same update can read these results under the project writer lock.
The journal retains the previous files and index rows until the update reaches its single commit
decision.

On recovery, an interrupted operation with a commit marker keeps the complete update. An
operation without that marker restores the previous worktree, records and index rows. A
completed update can include both successful runs and failed attempts. The accepted
versions are available to other participants through the Ledger. Failed attempts stay in
the participant's local history. Read-only commands report pending recovery. See
[Atomicity](ledger.md#atomicity).

## Propagation

When a run adopts a new version, reconsider the current inputs it supplies before each
downstream stage. Compare them against that consumer's adopted run using
[the currency rules](freshness.md#the-currency-of-generated-knowledge). A change confined
to an unselected part gives the consumer no reason to run. A change to a selected part can
propagate through multiple generated layers in one update. The same comparison of selected
content applies to manual citations. A stale claim waits for review and a new pin.

At its end, the update reports as **affected** all knowledge that lies downstream of a subject
adopted anew, along inputs or citations, and that did not run. For written
knowledge this is the list of what needs review. After an isolated update it also contains the
generated knowledge that was not run. A reference fixed to a revision is not followed,
because it does not refer to the present version. An unchanged run affects nothing, which is
what stops a change from travelling further than it matters. In the example, correcting Bob's
score changes the total but not the number of players, so the mean is computed again because
of the total alone.

## Updating and Pinning

An update never pins a manual evidence entry. Pinning records a judgment, which a run of
a command does not make about written knowledge (see
[Remembering a Judgment](freshness.md)). When a run adopts a new version of a generated
subject, any manual evidence entries about it keep their pins and become stale if their claimed
part changed. `evidence update --pin TARGET…` is the explicit act of pinning. It records the
judgment for the named knowledge and entries, runs no command, and cannot be combined with targets
to run.

## Forced, Offline, and Dry-Run Updates

| Option | Effect |
|---|---|
| `--force` | every selected command runs, whether or not it has a reason; inputs fixed to a revision still read that revision |
| `--isolated` | only the targets run; dependents are reported as affected |
| `--offline` | no records are fetched from peers; the update works on local records |
| `--dry-run` | reports what would run and why, and changes nothing |
| `--jobs N` | at most `N` runs at a time |

A forced update without targets runs every automated command of the project. Forcing is for
methods whose result can change for reasons the record cannot see, such as a source outside the
project. It does not change what a run is given, only that it runs.

An online dry run previews peer records in memory. An offline dry run uses local records.
Both leave the journal, receipts, keys, index, object store and working files untouched. A dry run plans
every stage as if each planned run changed its result, so it reports an upper bound. A
command that would run only because an upstream run changes its result may stay idle in
the real update when that run turns out unchanged or changes only an unselected part.

## The Boundary with Reproduction

Before planning, the update restores the generated knowledge whose accepted versions can be
recreated without running anything new: content shared in plain form, and encrypted content
whose dual-wrapped replay payload can be opened with the project key or exact dependency
snapshots and checked against its identity. Restored knowledge is not run again unless the
update is forced. Selected knowledge whose accepted version cannot be opened locally is not run
either, because running it would replace a version accepted elsewhere. It is reported as
`locked-snapshot` (waiting for that version), and the update exits with status 1. Knowledge that
the Ledger holds back because of a conflict or a missing object, together with everything that
depends on them, are not run. How knowledge is recreated from its evidence, and which knowledge
cannot be, is defined in [Reproduction](reproduction.md).

## The Example, Updated

The example is run through a sequence of changes, starting from a project in which nothing
has been generated yet. The first update plans two stages. `count` and `total` depend on
nothing but `scores`, so they form the first stage, and `mean` forms the second:

```console
$ evidence update
changed   count/count  subject changed sha256:1121cfccd591  never run; run `evidence update`
changed   total/sum  subject changed sha256:6e2ae11dad06  never run; run `evidence update`
changed   mean/divide  subject changed sha256:10159baf262b  upstream `total` changed in this run; upstream `count` changed in this run
Affected: summary
```

The report is then reviewed and pinned with `evidence update --pin summary scores`.
Bob's score is then corrected from 7 to 8:

```console
$ evidence update
unchanged count/count  subject unchanged sha256:1121cfccd591  input `scores` changed (sha256:916add137887 -> sha256:751a99c1a31c)
changed   total/sum  subject changed sha256:f14b4987904b  input `scores` changed (sha256:916add137887 -> sha256:751a99c1a31c)
changed   mean/divide  subject changed sha256:bbcfa5557121  upstream `total` changed in this run
Affected: summary
```

The steps that follow, and the outcome of each:

| Change | Command | `count` | `total` | `mean` | `summary` | Exit |
|---|---|---|---|---|---|---|
| none generated yet | `evidence update` | changed: 3 | changed: 21 | changed: 7 | affected; claims never pinned | 0 |
| | `evidence update --pin summary scores` | | | | matched | 0 |
| Bob 7 → 8 | `evidence update` | unchanged | changed: 22 | changed: 7.33333 | affected; claim `total` stale | 0 |
| section updated to 22 | `evidence update --pin summary` | | | | matched | 0 |
| Alice 9 → 9.5 | `evidence update` | unchanged | failed verification; 22 stays | not run | claim `alice` stale, not affected | 1 |
| Alice 9.5 → 10 | `evidence update --isolated total` | not run | changed: 23 (requested) | not run; reported affected | affected | 0 |
| none | `evidence update` | unchanged | not run | changed: 7.66667 (its input changed) | still stale | 0 |

The failed step shows the boundary drawn by adoption. The total stays at its adopted value 22,
so the mean has no reason to run and claim `total` in the report is not touched, while claim
`alice` is stale because the table itself changed. The isolated step shows the opposite case:
the total is adopted anew, and the mean, which would otherwise have run in the same update, is
only reported, and catches up in the next plain update because its recorded input no longer
matches the present total.
