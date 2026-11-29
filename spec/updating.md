# Updating

AGENTS.md requires that evidence keep knowledge up to date "by detecting affected knowledge
and continuously updating it in order of dependency", and that records adopted together are
"either fully reflected or not reflected at all". [The Currency of Knowledge](freshness.md) defines what it is for knowledge to be out
of date. This chapter defines what is done about it: how generated knowledge is produced
again, in what order, under what conditions a result becomes the knowledge, and how a change
travels from one piece of knowledge to the next. Only generated knowledge is brought up to
date this way. Written knowledge is never rewritten by an update. The update reports where
it has become stale and leaves the judgment to a person.

## What an Update Is

An **update** is one request to bring generated knowledge up to date. It runs productions,
and each run passes through the same four phases: it is **planned** because there is a reason
for it, it is **run** on isolated copies of its inputs, its result is **checked** against the
conditions the definition sets, and a result that passes is **adopted** as the new present
version. The update repeats these phases in stages, one stage per depth of the graph, so that
every stage is planned from what the previous stages adopted.

```mermaid
flowchart TD
    prepare["prepare<br/><i>lock the project, complete interrupted adoptions,<br/>record local edits, fetch from peers</i>"]
    members["bring members in step with their lists"]
    restore["restore content that can be restored instead of generated"]
    plan{"plan the next stage:<br/>which productions have a reason to run?"}
    run["run them, several at a time"]
    check["check each result"]
    adopt["adopt each passing result atomically,<br/>record each failure"]
    report["report the runs, definition diagnostics, and affected knowledge"]
    prepare --> members --> restore --> plan
    plan -- "some" --> run --> check --> adopt
    adopt -- "a list was adopted anew" --> members
    adopt --> plan
    plan -- "no stages left" --> report
```

An update changes the project, so it holds the project lock for its whole duration. If another
operation holds the lock, the update stops at once with exit status 2 instead of waiting,
because two changing operations that interleaved could each plan from a state the other is
about to replace. Before anything else, the update completes or discards adoptions that an
earlier operation left unfinished, records local edits as new versions, and fetches records
from the participant's peers, all as [The Ledger](ledger.md) specifies. From then on it works
on local records only.

### Definition Diagnostics

The update report includes diagnostics from discovering and validating evidence files.
A definition rejected during discovery cannot contribute productions. The update still
plans and runs independent valid productions. Errors in scope make the update require
attention even if no production could run. Warnings are reported with their severity and
do not fail an update. A dry run reports the same kind of diagnostics in its plan.

A project-wide update reports all discovery diagnostics. An update with explicit targets
reports diagnostics for the selected pairs, pairs reached by production runs, and evidence
files matched by the target paths. A path can match a rejected evidence file directly,
through its default subject path, or through a containing directory.

## The Running Example, Extended

The project of [The Currency of Knowledge](freshness.md) is extended by two more generated
pairs, so that the graph has depth: `count` is the number of players, and `mean` is computed
from `total` and `count`. The total also gains a condition that its result must meet before it
is adopted, which is that it must be a whole number.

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
# total.txt.evid, as in the previous chapter, with a condition on the result.
[verify]
run = ["grep", "-qxE", "[0-9]+", "{output}"]
```

```toml
# count.txt.evid
version = 1
id = "count"

[[productions]]
name = "count"
writes = ["subject"]
inputs = ["scores"]
stdout = true
run = ["awk", "-F,", "NR > 1 {{ n += 1 }} END {{ print n }}", "{input.scores}"]
```

```toml
# mean.txt.evid
version = 1
id = "mean"

[[productions]]
name = "divide"
writes = ["subject"]
inputs = ["total", "count"]
stdout = true
run = ["awk", "NR == FNR {{ t = $1; next }} {{ print t / $1 }}", "{input.total}", "{input.count}"]
```

## Choosing What Runs

A production runs only for a reason, and the reasons are the facts from which
[The Currency of Knowledge](freshness.md) decides that generated knowledge is not current.
Deciding what to run and reporting the state of the project are thus one decision, seen from
two sides: whatever a status report gives as the reason that a production is stale, due,
modified, or missing is what makes a plain update run it, and nothing else does. The one
exception is a member that its list no longer lists, which runs only when it is named.

| Reason | Code | Arises when |
|---|---|---|
| never run | `never-run` | the production has no successful run |
| definition changed | `production-changed` | the method differs from the one the last run used |
| input changed | `input-changed` | an input resolves to content other than the last run read, or an input was adopted anew earlier in this update |
| due | `due` | the production's interval has elapsed since its last run |
| modified | `modified` | the content where the subject is kept is not its adopted version |
| missing | `output-missing` | the subject's content is gone |
| protection changed | `storage-changed` | the subject's dependencies no longer allow its current protection |
| entry changed | `member-changed` | the member's entry in its list changed |
| requested | `requested` | the pair was named as a target |
| forced | `forced` | the update was forced |

A failed attempt is not among the reasons. Running the same method on the same inputs again
is expected to fail in the same way, so a failed production runs again only when something it
depends on changes, when it becomes due, or when it is named. A production that reads nothing
and has no interval, such as a fetch from outside the project, likewise runs only when its own
record gives a reason, such as a changed definition or missing content, or when it is named,
since nothing inside the project can tell that its source has moved on.

An update without targets covers the whole project and runs every production that has a
reason. An update with **targets**, given as evidence IDs, subject paths, or directories that
contain subjects, runs the named pairs unconditionally, which is how a person asks for an
acquisition to be fetched again. The targets do not extend upstream. A target reads the
present version of each of its inputs, and that present version is always the adopted one,
which exists whether or not the input is stale (see
[The Present Version](freshness.md)). Running the stale inputs first would be a different
request, and naming them makes it. The targets do extend downstream. A pair that reads a
target runs in the same update whenever the target's subject is adopted anew, so that the
change travels along the graph as AGENTS.md requires. With `--isolated` the update runs only
the targets and reports their dependents as affected instead.

| Request | Runs | Reported as affected |
|---|---|---|
| `evidence update` | every production with a reason, and everything downstream of what changed | written knowledge downstream of what changed |
| `evidence update T` | `T`, and the productions downstream of `T` whose inputs changed in this update | written knowledge downstream of what changed |
| `evidence update --isolated T` | `T` only | every pair downstream of `T` that did not run |

A target with no productions has nothing to run. It is noted as such, and the rest of the
update proceeds.

Only input edges cause runs. A citation records that a part of some knowledge was judged
against another, and no method of generation follows from it. When the knowledge a claim
cites changes, the claim becomes stale and its pair is reported, but no production of that
pair runs because of it, not even one that writes the same subject.

## Order and Parallelism

The work of an update is ordered by a graph whose nodes are productions. A production runs
after the production that writes the subject of each of its inputs, after the production that
writes its parent list if it belongs to a member, and, if it writes only claims, after the
production that writes its own subject, so that its claims are made about the version adopted
in this update. An input fixed to a revision imposes no order, because no run can change what
it names. Since the order must be satisfiable, input edges must not form a cycle. An update
that finds a cycle stops before running anything, names the cycle, and exits with status 2.
Running the productions outside the cycle would be possible, but it would leave the project in
an arbitrary partial state, and the cycle is a mistake in the definitions that has to be
repaired.

The graph is divided into **stages** by depth. The first stage holds the productions that
depend on no other production, and each further stage holds those whose dependencies all lie
in earlier stages. Productions in one stage are independent of each other, so they run
concurrently, up to a number of jobs taken from `--jobs`, else from the configuration key
`execution.jobs`, else from the number of processors. Every result of a stage is checked and
adopted, in a fixed order, before the next stage is planned. Each decision to run therefore
rests on what has actually been adopted, and never on a result that does not yet exist.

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
    Staged --> Adopted: the adoption is committed
    Adopted --> [*]: changed or unchanged
    Failed --> [*]: the failure is recorded, the adopted version stays
```

A run that is interrupted, for instance because the process is killed, changes no knowledge
if it stops before its adoption is committed, and is completed by the next changing operation
if it stops after the commit. The sections below define each state in turn.

## What a Run Sees

A run is an execution of a method, and its record can only be as true as the account of what
the method was given. The knowledge a run reads is therefore handed to the command as copies
of exactly the versions that are recorded, and writing to those copies reaches neither the
knowledge nor the record. A command can still read other files, as an acquisition reads its
source outside the project, but nothing read that way is an input, and only the record says
what the result rests on.

Each input is resolved when the run is prepared, to its present version or to the revision
it is fixed to, that version is kept
in the object store, and a copy of it is made for the command. The command reads the copy,
never the original. The run records exactly the version it copied, so the record is true even
if the original is edited while the command runs. The pair is then reported as out of date at
once, since its input no longer has the content it read. The command receives the whole input
subject, also when the input selects a part. The selector decides only which changes make the
production out of date ([The Currency of Generated Knowledge](freshness.md)). The command also
receives a copy of the present version of its own subject, if there is one, so that a method
can build on its previous result.

The command refers to what it is given through placeholders in its arguments, which
[Interfaces](interfaces.md) defines in full:

| Placeholder | Given to the command |
|---|---|
| `{input.NAME}`, `{input.NAME.snapshot}` | the copy of an input, and the snapshot ID of the version copied |
| `{subject}` | the copy of the present version of the subject, if any |
| `{output}`, `{claims}` | where the command writes the new subject and the claims it returns |
| `{context}` | a JSON document describing the run: the pair, the production, what it writes, its namespace, every input with its name, copy, snapshot ID, declaration, and storage class, and the previous version, locator values, and claims |
| `{id}`, `{dir}`, `{root}` | the evidence ID, the evidence file's directory, the project root |
| `{cache}` | a directory of this pair that persists from run to run |
| `{env.NAME}` | a variable of the environment `evidence` runs in |

The command is started directly, never through a shell, so arguments mean exactly what the
definition says. It runs in the directory of the evidence file, or in the directory `cwd`
names relative to it. It inherits the environment of the `evidence` process, extended by the
variables the definition sets in `env` and by `EVIDENCE_ID`, `EVIDENCE_ROOT`,
`EVIDENCE_SUBJECT`, `EVIDENCE_OUTPUT`, `EVIDENCE_CLAIMS`, `EVIDENCE_CACHE`, and
`EVIDENCE_CONTEXT` for programs that prefer variables to arguments. Its standard input is
empty unless `stdin` names a file. The production's `timeout` sets the command's time
limit and defaults to `execution.timeout` when configured. The limit covers both the
command and collection of its output. On Unix, commands with time limits run in their
own process groups. If the limit expires, Evidence terminates the group, including
descendants that still hold the output pipes after the command exits, and fails the run.

The cache and the inherited environment are given to the command but are not recorded as
inputs. They exist for efficiency and for credentials, and a method whose result depends on
them cannot be reproduced from its evidence. For the same reason that credentials pass
through the environment, environment variables are not allowed in fixed locator values,
which are recorded and published.

## Collecting the Result

A production writes the subject, claims about the subject, or both, and its result is
collected from the places named by `{output}` and `{claims}`. With `stdout = true`, the
command's standard output is the main result: the subject if the production writes one,
otherwise the claims. A subject may be a file or a directory.

Claims are returned as a JSON document of the form `{"claims": [...]}`, each element written
as a hand-written claim would be. A command that writes no claims document has failed, and a
production that has nothing to claim returns the empty set explicitly. Otherwise a command
that crashed before writing its claims could not be told apart from one that found nothing to
claim. The set a run returns replaces the set the production's previous run returned, as a
whole. Claims that are no longer returned are removed together with their pins, and claims
written by hand on the same subject are not touched.

A production that returns claims owns a **namespace**, and the claims it returns are its
judgment, made by the method on the versions the run read. They must keep to what the run can
vouch for:

- every claim ID lies inside the production's namespace, occurs once in the set, and collides
  with no other claim of the pair,
- every claim has at least one citation,
- every citation names the subject itself, an input of the production that is not fixed, or a
  revision given explicitly, because a run cannot assert relationships to knowledge it did not
  read,
- every claimed part and cited part can be found in the versions the run read.

After the command has finished, the locator values of the production are evaluated: fixed
values have their placeholders filled in, and locator commands run in the same way as the
command itself, with their trimmed standard output recorded as the value.

### Collecting Command Markers

When a production sets `marker_input`, the command returns a range list in place of
the final subject. Core validates the list against the captured input in the object
store and builds the marked document before checking its schema, running `[verify]`,
or hashing and adopting it. Invalid output fails the run and leaves the previously
adopted document available. The production history records the method, input snapshot
IDs, and resulting marked snapshot through the ordinary run and adoption records.
Reading a marker in status, coverage, or a citation uses the stored index.

## Conditions for Adoption

A result becomes the knowledge only when everything the definition demands of it holds. The
conditions belong to the method ([The Currency of Generated Knowledge](freshness.md)), since
what a run may yield is part of what defines generated knowledge.

| Condition | Holds when |
|---|---|
| the command succeeded | it started, exited with status 0, and finished within its time limit |
| the subject was written | a production that writes the subject has written `{output}` |
| the subject is well-formed | a generated JSON, JSON Lines, or TOML subject parses as its format |
| the subject conforms | if declared, its [subject schema](interfaces.md#subject-schemas) accepts the candidate |
| the subject is accepted | the `[verify]` command, given the candidate as `{output}`, exits with status 0 |
| the locator is known | every locator command succeeded |
| the claims keep to their contract | the claims document is valid and every returned claim meets the conditions above |
| the definition is the one that ran | the evidence definition and referenced schemas are the ones the run used |

The last condition guards against a definition being edited while its method runs. A result
produced under one definition is not evidence for another, so nothing is adopted, and the
edit is kept. If `[schema]` is present, the candidate bytes checked against it must be the
bytes adopted.

For an editable subject, Core checks the working file during status and update. A schema
violation blocks a pin of that subject, a production that generates claims for it, or a
production using it as a current input. The author can revise the file or its schema before
retrying. Core resolves fixed citations against their recorded historical versions.

A result that passes is adopted even if it is identical to the adopted version. The run is
then **unchanged**: its record replaces the previous one, so that it names the inputs this run
read and the claims it returned are pinned again, but the present version stays the same and
nothing downstream is affected. A run that adopts a different subject, the same subject under
a different protection, or a different set of claims, is **changed**.

## When a Run Fails

A run that fails at any point, including when a command times out, adopts nothing. The
adopted version, the record of the last successful run, the generated claims, and their
pins all stay as they were, and only the
failed attempt is recorded, with its time and the reason. The pair is reported as failed
until a later run succeeds, and the update exits with status 1.

Because the adopted version stays, a failure does not travel downstream. The productions that
read the failed pair receive no new version and so no reason to run from it. When they run for
reasons of their own, they read the version that was adopted before. This follows from the
definition of the present version: until a new result is adopted, the knowledge is what it
was. The single exception is an input that has never been produced. It has no present version
at all, so a production that reads it fails as well, naming the missing input. The rest of the
update goes on, since failures of independent knowledge have nothing to do with each other.

## Adopting Atomically

Adopting a run changes several things that only make sense together: the subject's content
where it is kept, the record of the run with the versions it read, the generated claims and
the pins made for them, and the entries of the lockfile that other participants rely on.
If only some of them changed, the project would claim that a run produced content it did not
produce, or would pin claims against content that is not there. They are therefore adopted
through one journal transaction per run. Everything is staged first, and the commitment is a
single act. [Atomicity](ledger.md) in the Ledger chapter defines the mechanism.

The unit of adoption is the run, not the update. An update that is interrupted after some
stages leaves the runs it has adopted in place and the rest unrun. Each piece of knowledge is
then either at its old version or at its new one, and the knowledge not yet regenerated is
still out of date, so the next update continues where this one stopped. A run interrupted
before its commitment changes nothing, and one interrupted after it is completed by the next
operation that changes the project. Operations that only read report the number of
adoptions waiting to be completed, and leave them alone.

The versions adopted in an update are recorded in the Ledger as versions of their evidence
IDs once the update has finished running. A failed attempt stays in the local history of
the participant and is not shared.

## Propagation

When a run adopts a new version, everything that rested on the old version has to be
reconsidered, and how depends on the kind of knowledge downstream. A production that reads the
new version as an input runs in a later stage of the same update, with the reason that its
input changed in this update, so a change crosses any number of generated layers in a single
update. A claim that cites the new version becomes stale, as
[The Currency of Knowledge](freshness.md) defines, and stays stale until a person judges it
again. An update does not decide anything about written knowledge, so it only reports it.

At its end, the update reports as **affected** every pair that lies downstream of a subject
adopted anew, along inputs, citations, or membership, and that did not run. For written
knowledge this is the list of what needs review. After an isolated update it also contains the
generated knowledge that was not run. A citation or input fixed to a revision is not followed,
because it does not refer to the present version. An unchanged run affects nothing, which is
what stops a change from travelling further than it matters. In the example, correcting Bob's
score changes the total but not the number of players, so the mean is computed again because
of the total alone.

## Members

A pair whose subject is a list can declare `[members]`, and then every entry of the list is a
member pair of its own ([The Model](model.md)). Keeping knowledge current includes keeping the
set of members equal to the set of entries, so an update brings the members in step with
their list before it plans anything, and again whenever a list is adopted anew during the
update. The members are read from the present version of the list. For a generated list this
is its adopted version, so editing the file of a generated list adds or removes no members.

```toml
# players.json.evid: every player in the list gets a score card.
version = 1
id = "players"

[members]
key = "/id"
id = "card-{member.id}"
subject = "cards/{member.id}.txt"
on_removed = "delete"

[members.template]
title = "Score card of {member.name}"

[[members.template.productions]]
name = "card"
writes = ["subject"]
inputs = ["scores"]
stdout = true
run = ["awk", "-F,", "$1 == \"{member.id}\" {{ print $2 }}", "{input.scores}"]
```

Entries are matched to members by the key the definition names, so a member keeps its evidence
ID and history while other fields of its entry change. A member's evidence file names only its
parent and its key, together with any overrides its author adds. Its definition is the
template with the entry's fields filled in, overridden by those additions. A value taken from
an entry is inserted literally, so it cannot add a placeholder to a command, and it cannot
place a member outside its parent's directory.

| The list | The update |
|---|---|
| gains an entry | creates the member's evidence file; its productions run in the same update |
| changes an entry | runs the member's productions in the same update; a member without productions has its recorded entry refreshed |
| changes the path an entry yields | moves the member's evidence file and subject; the member keeps its ID and history |
| loses an entry, `on_removed = "keep"` (the default) | keeps the member and reports it stale as no longer listed; it runs only when named, even in a forced update |
| loses an entry, `on_removed = "delete"` | removes the member's evidence file and subject and records the removal, unless other pairs depend on the member, in which case it is kept and reported |
| has an entry that cannot become a member | reports the problem and leaves the other members alone; an entry blocked by an occupied path is retried by the next update |

Since the members of a list run in the same update as the list, updating the list alone
carries a change to exactly the members whose entries changed. A member is not removed while
other knowledge depends on it, because removing it would silently break claims that a person
has judged.

## Updating and Pinning

An update never pins a claim written by hand. Pinning records that a person has judged, and
a program cannot make that judgment on a person's behalf (see
[Remembering a Judgment](freshness.md)). When a run adopts a new version of a generated
subject, the hand-written claims about it keep their pins and become stale if their claimed
part changed. `evidence update --pin TARGET…` is the explicit act of pinning. It records the
judgment for the named pairs and claims, runs no production, and cannot be combined with
targets to run.

Claims returned by a production are pinned by the run that returned them, against the versions
the run read and the subject version it adopted, and the pin names the run and the production
as the one who made it. This is not an exception to the rule above. Generated knowledge is by
definition whatever its method yields, so the run is the judgment.

## Forced, Offline, and Dry-Run Updates

| Option | Effect |
|---|---|
| `--force` | every selected production runs, whether or not it has a reason; inputs fixed to a revision still read that revision |
| `--isolated` | only the targets run; dependents are reported as affected |
| `--offline` | no records are fetched from peers; the update works on local records |
| `--dry-run` | reports what would run and why, and changes nothing |
| `--jobs N` | at most `N` runs at a time |

A forced update without targets runs every production of the project, including members, but
not members that are no longer listed. Forcing is for methods whose result can change for
reasons the record cannot see, such as a source outside the project. It does not change what a
run is given, only that it runs.

A dry run fetches records from peers unless it is also offline, because what would run depends
on what is known. That changes no knowledge, since a transfer only adds records. It restores
nothing, creates no members, runs nothing, and writes nothing to the working files. It plans
every stage as if each planned run changed its result, so it reports an upper bound. A
production that would run only because an upstream run changes its result may stay idle in
the real update when that run turns out unchanged.

## The Boundary with Reproduction

Before planning, the update restores the generated knowledge whose accepted versions can be
recreated without running anything new: content shared in plain form, and encrypted content
whose replay can be checked against its identity. A restored pair is not run again unless the
update is forced. A selected pair whose accepted version cannot be opened locally is not run
either, because running it would replace a version accepted elsewhere. It is reported as
waiting for that version, and the update exits with status 1. Pairs that the Ledger holds back
because of a conflict or a missing object, together with everything that depends on them, are
not run. How knowledge is recreated from its evidence, and which knowledge cannot be, is
defined in [Reproduction](reproduction.md).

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

The author reads the report, judges it, and pins it with `evidence update --pin summary scores`.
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
