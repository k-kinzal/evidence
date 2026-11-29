# Verification

AGENTS.md is explicit about how far evidence goes. Having evidence does not make knowledge
correct, so evidence does not prove correctness. What it does instead has two parts. It detects
mechanically where evidence does not fully cover knowledge, and it keeps a record of how an
evaluation of the evidence was performed, so that anyone can examine the evaluation again. This
chapter defines both parts. The first is **coverage**, which measures where evidence is present,
absent, out of date, or too coarse to say much. The second is **assessment**, which records
evaluations made outside the system. Neither part certifies anything. Correctness is treated as
something to be verified continuously, and these are the means of verifying it.

## What Currency Leaves Open

[The Currency of Knowledge](freshness.md) decides whether the judgments a piece of knowledge
rests on still apply. That decision says nothing about two things.

The first is the text that no judgment covers. A document can be completely current and still
consist mostly of statements that cite nothing. Coverage answers this question: of the lines of
a subject, which ones rest on evidence, which ones are declared as originating in the subject
itself, and which ones rest on nothing.

The second is whether a judgment was any good. A matched claim rests on exactly what was
judged, but the person who pinned it may have been wrong. Evidence cannot decide this. It can
let an evaluator, such as a model behind a decision API, give its opinion, and it can record
that opinion together with exactly what the evaluator was shown. Assessment does this.

The two parts belong to different components, for the reason AGENTS.md gives for every
component boundary. The Core holds what has to be shared by everyone who works with the
knowledge graph: how coverage is computed and how evaluations are recorded. The `evidence
assess` Extension holds everything else: the commands, the use of coverage as a check, the
particular evaluation of citation correctness, and the connection to evaluators.

```mermaid
flowchart LR
    subgraph ext["evidence assess (Extension)"]
        cov["coverage<br/><i>reports and checks</i>"]
        cc["citation-correctness<br/><i>evaluation protocol</i>"]
        rp["replay"]
    end
    subgraph core["Core"]
        compute["coverage of claims,<br/>usage, requirements,<br/>broad ranges"]
        capture["capturing exact texts<br/>at exact versions"]
        record["assessment records<br/>and archives"]
    end
    evaluator[("external evaluator")]
    cov --> compute
    cc --> capture
    cc --> record
    rp --> record
    cc -- "claimed and cited text" --> evaluator
    rp -- "archived requests" --> evaluator
```

| | Core | `evidence assess` |
|---|---|---|
| coverage | computes every coverage report from definitions, pins, and present versions | selects targets, renders the reports, turns them into checks with exit statuses |
| assessment | captures the texts to be evaluated, records runs, keeps what they name, reads archives back | defines what is asked and how answers are read, talks to evaluators, replays runs |

The Core does not interpret an evaluation. It records the kind of evaluation, the evaluator,
and each outcome as data supplied by the Extension, just as the Ledger records structure without
interpreting meaning. Another Extension can record a different kind of evaluation in the same
records.

## A Running Example

The chapter extends the project of [The Currency of Knowledge](freshness.md). The scores
(`scores.csv`, written by hand) and the generated total are unchanged. A brief that states what
the summary has to contain is added, and the summary gains front matter, a title, and a section
that nothing supports.

```markdown
<!-- brief.md -->
# Brief

The summary must:

- state the total of all scores
- state Alice's score
```

```markdown
<!-- summary.md -->
---
author: Ann
---
# Season Summary

## Total

The total of all scores is 15.

## Alice

Alice scored 7.

## Outlook

Next season starts in May.
```

```toml
# brief.md.evid: the two points of the brief are requirements.
version = 1
id = "brief"

[[requirements]]
id = "total"
select = { lines = 5 }

[[requirements]]
id = "alice"
select = { lines = 6 }
```

```toml
# summary.md.evid
version = 1
id = "summary"

[[claims]]
id = "total"
select = { heading = "## Total" }
evidence = ["total", { ref = "brief", select = { lines = 5 }, satisfies = "total" }]
note = "The section states the generated total."

[[claims]]
id = "alice"
select = { heading = "## Alice" }
evidence = [{ ref = "scores", select = { lines = 3 } }]
note = "Alice's score is the third line of the table."

[[primary]]
select = { lines = 4 }
note = "The title."

[[scope]]
select = { lines = "1-3" }
exclude = true
note = "Front matter."
```

Both claims are pinned. The claim `total` now also states that it satisfies the first point of
the brief. The title is declared primary, and the front matter is excluded from what coverage
counts.

## Counted Lines

Coverage is measured in lines, because a line is the unit that every text format shares and that
a reader can point at. It applies only to text. The lines of a binary file cannot be counted, and
a directory subject is counted file by file where a report looks into its files.

A line of a subject is **counted** when it is not blank and lies within the subject's scope. A
line is blank when it contains only whitespace. Blank lines carry no statement, so they neither
need evidence nor count as having it. Every counted line is counted exactly once, however many
claims cover it, so that one passage cited by many claims cannot make a document look better
covered than it is.

The **scope** of a subject is declared by its author in `[[scope]]` entries. Without an entry
that includes something, the whole subject is in scope. Including entries replace that default
with the parts they name, and excluding entries then remove parts from whatever is in scope.

| Scope entries | Lines in scope |
|---|---|
| none | every line |
| only excluding entries | every line except the excluded parts |
| including entries | the included parts, minus the excluded parts |
| an entry whose selector does not resolve | it contributes nothing, and it is reported |

An entry can name a file or a directory inside a directory subject with `path`, and then applies
only to the files it names. An entry without `select` means whole files. Scope is how an author
states that front matter or a chapter that nothing depends on is not knowledge that needs
evidence. In the example, lines 1 to 3 are excluded, so the summary has seven counted lines.

Coverage is always measured on the present version of a subject, as
[The Present Version](freshness.md) defines it. For generated knowledge that is the adopted
version, not whatever its file holds, and a report states when the two differ.

## Claim Coverage

Claim coverage looks at one subject and asks which of its lines rest on what. Every line gets
one status:

| Status | The line lies in |
|---|---|
| matched | the claimed part of a matched claim |
| stale | the claimed part of a stale claim |
| broken | the claimed part of a broken claim, where that part can still be found |
| primary | a part declared primary, and in no claim |
| uncovered | nothing |
| excluded | no part of the scope (not counted) |

Where parts overlap, the most severe status wins, in the order broken, stale, matched, primary,
uncovered. A line that rests on a judgment that has to be made again needs attention whatever
else covers it, so overlapping with a matched claim must not hide it. A claim whose claimed
part cannot be found covers no lines at all, since there are no lines it can be said to cover,
and the lines it was meant to cover become uncovered. A primary part that cannot be found is
reported and covers nothing.

From these statuses two shares of the counted lines are reported:

- the **backed** share, the matched and primary lines,
- the share **backed by claims**, the matched lines alone.

The two are reported separately because primary text rests on the author's own word, and a
document resting mainly on its author's word should be recognizable as such. A stale line
counts in neither share. It is covered by a claim but not backed by it until someone judges it
again, so coverage falls when a source changes, just as it falls when someone adds unsupported
text. A subject with no counted lines has nothing that needs evidence, and its share is complete.

In the example the report reads:

```console
$ evidence assess coverage summary
summary.md sha256:5679df86ce0a  71.4% backed (57.1% by matched claims, rest primary); without broad claims 71.4% (57.1%)
  matched 4  primary 1  stale 0  broken 0  uncovered 2  (non-blank lines)  excluded by scope 3
  excluded  lines 1-3
  primary   lines 4
  uncovered lines 5
  matched   lines 6-9       total
  matched   lines 10-13     alice
  uncovered lines 14-16
  claim matched  total                    lines 6-9
  claim matched  alice                    lines 10-13
```

Of the seven counted lines, the four non-blank lines of the two sections are matched, the title
is primary, and the heading and sentence of `## Outlook` are uncovered. The same project under
the changes of the running example of [The State of a Claim](freshness.md):

| Change | Matched | Primary | Stale | Broken | Uncovered | Backed | By claims |
|---|---|---|---|---|---|---|---|
| as pinned | 4 | 1 | 0 | 0 | 2 | 71.4% | 57.1% |
| Bob's score corrected, method not yet run | 4 | 1 | 0 | 0 | 2 | 71.4% | 57.1% |
| the method adopts the new total | 2 | 1 | 2 | 0 | 2 | 42.9% | 28.6% |
| Alice's score corrected | 2 | 1 | 2 | 0 | 2 | 42.9% | 28.6% |
| Alice's row deleted from the scores | 2 | 1 | 0 | 2 | 2 | 42.9% | 28.6% |
| the heading `## Alice` renamed | 2 | 1 | 0 | 0 | 4 | 42.9% | 28.6% |

Claims returned by a method of generation are counted like claims written by hand, so a
generated subject can be measured by the same means.

## Usage Coverage

Usage coverage looks at a source from the other side and asks which of its parts are cited. A
line of a source is **used** when a citation of some claim selects it, and its status is the
state of that claim: matched, stale, or broken, the most severe winning where citations overlap.
A line in scope that no citation selects is **unused**. The source's own scope applies, so a
part the source excludes is not expected to be cited.

Only citations of claims count. The inputs of a method are evidence too, but a method reads its
inputs as a whole for a computation. Usage coverage asks which statements of a source other
knowledge rests on, and that is what citations state. In the example, the scores are read by the
method of `total` in full, yet only Alice's row is cited:

```console
$ evidence assess coverage --used scores --lines
used     matched  narrow   in-scope  excluded  broad  target
 33.3%    33.3%    33.3%         3         0      0  scores
unused        1 | name,score
unused        2 | bob,8
matched       3 | alice,7
```

When Alice's score is corrected, line 3 becomes stale and the matched share falls to zero while
the used share stays at a third. When the section `## Alice` cannot be found, line 3 is broken.

A citation that names the whole subject selects every line of it. A citation fixed to the
present version counts like one that follows it. A citation fixed to any other revision is
listed separately and not counted, because it cites content the present version may no longer
have. For a directory subject, every file is counted on its own and their counts are summed;
a citation with `path` selects only the file or directory it names, and a file that is not text
is skipped and reported together with the claims that cite it anyway.

Usage can be restricted to the claims of chosen pairs. This answers questions such as which
parts of a specification its tests cite, as opposed to which parts anything cites:

```console
$ evidence assess coverage --used scores --from summary
```

## Requirement Coverage

A subject can declare **requirements**, parts that other knowledge is expected to address, such
as the points of a brief. Requirement coverage reports, for each requirement, whether some claim
addresses it. Addressing is never inferred from text. A claim addresses a requirement only by
saying so: one of its citations names the requirement with `satisfies`.

Such a citation must select exactly the requirement's part, in the same version. Otherwise a
claim could state that it satisfies a point while citing something else, and a requirement could
appear addressed by a citation that has moved away from it. A citation that names an unknown
requirement, or selects anything other than the requirement's exact part, makes its claim
broken.

Each requirement takes the first state in this table that its satisfying claims reach:

| State | The satisfying claims |
|---|---|
| broken | at least one is broken |
| stale | otherwise, at least one is stale and resolves to the version examined |
| matched | otherwise, at least one is matched and resolves to the version examined |
| other-revision | otherwise, every one resolves to another version of the requirement's subject |
| none | there are none |

The share reported is the share of matched requirements. Requirement coverage is normally
examined in the present version of the subject, and it can be examined in an earlier revision,
which is how one asks whether an earlier version of a brief had been addressed. In the example:

```console
$ evidence assess coverage --requirements brief
brief sha256:faa4e468a54c  50.0% of 2 requirement(s) matched
  matched        total                lines 5-5      summary#total (matched)
  none           alice                lines 6-6
```

| Change | `total` | `alice` | Share |
|---|---|---|---|
| as pinned | matched | none | 50% |
| the method adopts a new total | stale | none | 0% |
| the citation selects lines 4–5 instead of line 5 | broken | none | 0% |
| line 6 of the brief reworded; examined at the earlier revision | other-revision | none | 0% |

## Broad Ranges

A claim that covers most of a long document makes claim coverage look complete without saying
which part rests on what. A citation that selects most of a long source makes usage coverage
look complete in the same way, and as [Sameness of Content](freshness.md) explains, it is also
affected by every change anywhere in what it selects. Both cases are detected.

A range is **broad** when it selects more than a given share of the counted lines of a file that
has at least a given number of counted lines. The share defaults to one half and the number to
40 lines. Both are set in the `[coverage]` section of the configuration, as `broad_share` and
`broad_min_lines`. The minimum exists because selecting all of a short file is precise: the
whole file is exactly what is meant, as with the single number that `total` holds. The ranges
checked are the claimed part of every claim, measured against its own subject, and the selection
of every citation, measured against the file it selects from.

Claim coverage and usage coverage also state their shares without broad ranges, as **narrow**
shares, so that a high share earned by a few broad ranges can be seen for what it is. Suppose a
60-line log is cited by three claims of a findings document, one citing the whole log, one lines
1 to 31, and one lines 1 to 30:

```console
$ evidence assess coverage --broad
broad: a range over 50% of the counted lines of a file of at least 40 lines
  broad findings#all  log#1-60  60/60 lines (100%)
  broad findings#most  log#1-31  31/60 lines (52%)
2 broad range(s), 2 not acknowledged
```

Thirty lines are exactly half and therefore not broad. The usage of the log is 100%, its narrow
usage 50%. In the same way, a 50-line document with one claim over lines 1 to 45 and another
over the remaining five is 100% backed, but only 10% without broad claims.

Breadth is sometimes intended. A finding can summarize a whole log. The author acknowledges this
by giving the claim a reason:

```toml
[[claims]]
id = "all"
select = { lines = 3 }
evidence = ["log"]
broad = "The finding summarizes the whole log."
```

The reason acknowledges every broad range of the claim, its own and those of its citations. An
acknowledged range is still reported, with its reason, and is still left out of the narrow
shares, because acknowledging breadth explains it without making the range any more precise.
The reason is not part of the claim's definition. It says nothing about what the claim rests on,
so adding it does not make the claim stale.

## Coverage as a Check

Coverage is meant to be used as a check that runs alongside tests: a document that falls behind
its sources fails it, just as a document to which someone adds unsupported text does. All
coverage reports are computed locally from definitions, pins, and present versions. They change
nothing and contact no peer and no evaluator, so a check gives the same answer whenever it is
run against the same state.

`evidence assess coverage` reports claim coverage by default, `--used` usage coverage,
`--requirements` requirement coverage, and `--broad` broad ranges. Without targets, or with
targets that select several pairs, claim and usage coverage are reported as one row per pair
and a total. The total is computed over all counted lines together, so a long document weighs
more than a short one. Pairs without a text subject are skipped from claim coverage, counted,
and reported. A single pair is reported in detail, and `--lines` prints every line with its
status. With `--used`, a target can also be a file or directory inside a directory subject, and
`--files` adds one row per file.

A report becomes a check through a threshold or through breadth:

| Report | Fails when |
|---|---|
| claim coverage with `--min PERCENT` | the backed share, or for several pairs the total backed share, is below the percentage |
| usage coverage with `--min PERCENT` | the share matched by current claims over all targets is below the percentage |
| requirement coverage with `--min PERCENT` | the share of matched requirements is below the percentage |
| `--broad` | any broad range among the targets or the citations of them is not acknowledged |

A broad range alone does not fail an ordinary report. It fails only the report of broad ranges,
so that a project decides for itself whether breadth is to be enforced. Every report can also
be produced as JSON. The Extension writes its own documents; the envelope of
[Interfaces](interfaces.md) belongs to the `evidence` command, and Extensions are free to choose
their output.

## Assessment Records

An evaluation of evidence is made outside the system, and what evidence keeps of it is a record.
An **assessment record** sits beside the evidence file of a pair, named after it with `.asse` in
place of `.evid`: `summary.md.evid` has `summary.md.asse`. It accumulates the **runs** of
evaluations of that pair's claims, in the order they were recorded, and it changes only by
appending a run. A run that evaluated claims of several pairs appears in the record of
each of those pairs, with the results for that pair's claims and the same ID everywhere. A
cited pair whose own claims were not evaluated gets no record.

| A run records | Why |
|---|---|
| its ID | names the complete exchange, kept in the archive |
| when it was recorded | self-reported, like every timestamp |
| the kind of evaluation, the evaluator, and the model requested | says how the evaluation was made |
| for each claim, the identity of its definition | a changed definition is a different claim |
| for the claimed part and each cited part, the pair, the version, the file and selector, and the identity of the exact text | names exactly what was shown to the evaluator |
| for each claim, its outcome: a value, a refusal, or a failure with its error | the result, including the absence of one |

The identity of an exact text covers the text as it was sent, whitespace included, so a record
says precisely what the evaluator saw rather than something equivalent to it.

The complete exchange with the evaluator, every request and response and everything the
evaluator returned about them, is stored as one **archive** in the object store of the working
copy that ran the evaluation. The run's ID is the identity of the archive. Records and archive
check each other: an archive is read back only if it matches its ID and agrees with the record
that names it. The versions a record names are kept in the store as long as the record exists,
so that what was evaluated remains available after the knowledge has moved on and old versions
have been collected.

A run is recorded entirely or not at all, following [Atomicity](ledger.md). The archive is
stored first, then the records of every pair involved are written together, so a run never
appears in one record and is missing from another. A run with no results is not recorded.

An assessment record is a record of an evaluation, never a certificate. It does not change the
state of any claim, it is not read when currency is decided, and it never pins anything.
A claim judged `contradicted` by an evaluator stays matched if its judgment still applies, and a
claim judged `supported` stays stale if its source has changed. Whether to act on an evaluation
is for a person to decide, and if they do, they act on the claim and pin it again, which is the
only way a judgment enters the record.

A public archive is also available through Ledger synchronization. The version
record that first captures a public run maps its run ID to a public chunk manifest.
Later versions inherit access through the causal history. A reader checks the
archive digest, format, public input classes, and its link to the selected pair
before relying on it. Git can carry the public sidecar and archive independently.

## Evaluating Citation Correctness

`evidence assess citation-correctness` is the one kind of evaluation the Extension defines. It
asks an evaluator, for each selected claim, whether its citations establish what it claims.
Targets are pairs, paths, or directories, and a single claim is selected with `#`, as in
`summary#alice`.

```mermaid
sequenceDiagram
    participant A as evidence assess
    participant C as Core
    participant E as evaluator
    A->>C: capture the selected claims
    Note over C: resolves the present version of every subject once,<br/>keeps those versions, extracts the exact texts
    C-->>A: claimed text and cited texts, with their identities
    A->>A: group claims that cite identical texts
    A->>E: one request per group, claims and citations in separate fields
    E-->>A: one answer per question, or a refusal or an error
    A->>C: record the run: archive and assessment records
    C-->>A: run ID
    Note over A: only now are results printed
```

The texts are taken from the present versions, as [The Present Version](freshness.md) defines
them: the content as it stands for knowledge written by hand, the adopted version for generated
knowledge, and the named revision for a fixed citation. An evaluation therefore concerns the
text as it is now, whatever the claim's state. A stale claim is evaluated on its present text
and sources, and that is often exactly what one wants to know about it. A claim whose claimed or
cited part cannot be found cannot be evaluated, and the whole command stops before anything is
sent.

The claimed text and the cited texts are sent in separate fields, the claims as one list and the
citations as another, and each question names its claim by its position in the list. Separating
them lets the evaluator tell the statement under examination from the sources it is examined
against. Each question tells the evaluator to treat both as quoted data, so that text in a
document cannot pose as an instruction to the evaluator. For the summary's claim `alice`, after
Alice's score has been corrected in the table but not in the summary, the evaluator receives:

```json
{
  "claims": ["## Alice\n\nAlice scored 7.\n\n"],
  "citations": ["alice,9\n"]
}
```

Claims whose cited texts are identical, in the same order, are asked about in one request with
one question per claim, also across pairs, because they are to be judged against the same
excerpts. A request holds at most 16 questions by default (`--questions-per-request`, from 1 to
64), at most 4 requests are in flight at once (`--jobs`, from 1 to 64), and each request has a
deadline of 120 seconds (`--timeout`).

Each claim is judged against its citations as a whole, for the subject, behavior, and conditions
it describes, and the answer is one of four labels:

| Label | The citations |
|---|---|
| `contradicted` | contain an excerpt that explicitly shows the opposite of a material part of the claim, for the same subject and conditions |
| `supported` | establish every material part of the claim, and contradict none |
| `partial` | establish at least one material part and leave another unestablished, and contradict none |
| `insufficient` | establish none of the material parts and do not show the opposite |

Contradiction takes precedence over everything else. A claim of which one material part is
contradicted is `contradicted`, however well the rest is supported, because a source showing
the opposite is the most important thing an evaluation can find. Requiring direct evidence of
the opposite under the same conditions keeps a merely different statement from counting as a
contradiction.

An answer is accepted only as a probability distribution over the four labels: it names one of
them, gives a probability between 0 and 1 for each of the four and for nothing else, gives the
chosen label a probability no lower than any other, and sums to 1 within 0.02, which allows for
four values rounded to two decimals. The probabilities of all four labels are kept, so that
`partial` at 0.30 and `partial` at 0.90 can be told apart. A confidence is kept as well when the
evaluator provides one between 0 and 1; its meaning is the evaluator's.

An evaluator that declines a question is recorded as having refused. A request that cannot be
sent, that receives an error, or whose answer is missing or is not a valid distribution is
recorded as failed, with its error, and the evaluator's response is kept in the archive. A
failed evaluation is still part of the account of how the knowledge was examined, and dropping it
would make the remaining results look more complete than they are.

```console
$ evidence assess citation-correctness --provider system-one \
    --endpoint http://127.0.0.1:18765/decision --model test summary
Assessment sha256:938e589a4b8589a7533cc278e63653a99775c3f2e5237da1878e6b367df31066
summary#total  supported  P(supported)=0.9
summary#alice  refused
```

## Replaying a Run

A recorded run can be **replayed**. Replaying sends every request of the original run again,
exactly as archived, with the same grouping, the same questions, and the same model, and records
the answers as a new run whose archive refers to the original. The new run is appended to the
record of every pair the original run had results for, and it names the same versions and texts
as the original, because those are what its requests contain.

```console
$ evidence assess --endpoint http://127.0.0.1:18765/decision replay summary \
    sha256:938e589a4b8589a7533cc278e63653a99775c3f2e5237da1878e6b367df31066
```

A replay answers whether the same question receives the same answer today. It does not answer
whether the claim is supported now. The sources may have changed since, and the replay still
asks about the texts of the original run, which remain available because the record keeps the
versions it names. To evaluate the present texts, one evaluates again. Hosted evaluators may
answer the same request differently over time, and a replay is how that difference is made
visible.

The run is named by its ID together with any pair whose record contains it. The provider and
model must be those of the recorded run, and the endpoint must be the recorded one, either given
explicitly or as the provider's default. A recorded run is data in the project, and anyone who
can change project files could change it, so the endpoint recorded in a run must never be able to
direct a credential to another destination. Replaying requires the archive. A public run
can be obtained from a peer or Git. A confidential archive requires the worktree
store and its key.

## Evaluators and Credentials

An evaluator is reached through a **provider**, which determines the protocol, the default
endpoint and model, and the environment variable that holds the credential. The provider
defaults to `jev`.

| Provider | Default model | Default endpoint | Credential |
|---|---|---|---|
| `jev` | `jev-1.14.0` | `https://api.typesafe.ai/v1/systemone` | `TYPESAFE_API_KEY` |
| `openai` | `gpt-6-luna` | `https://api.openai.com/v1/decisions` | `OPENAI_API_KEY` |
| `gemini` | `gemini-decision-1` | `https://generativelanguage.googleapis.com/v1beta/decisions` | `GEMINI_API_KEY` |
| `foundry` | none | none | `AZURE_API_KEY` |
| `azure-openai` | none | none | `AZURE_API_KEY` |
| `cloudflare` | taken from the endpoint, after `/run/` | none | `CLOUDFLARE_API_TOKEN` |
| `ollama` | `nimble` | `http://localhost:11434/v1/systemone` | optional |
| `vllm` | none | `http://localhost:8000/v1/systemone` | optional |
| `llama-cpp` | none | `http://localhost:8080/v1/systemone` | optional |
| `system-one` | none | none | optional |

Where the table has no default, the value must be given. The provider, endpoint, model, and
credential variable can be given with `--provider`, `--endpoint`, `--model`, and `--api-key-env`,
or through `ASSESS_PROVIDER`, `ASSESS_ENDPOINT`, `ASSESS_MODEL`, and `ASSESS_API_KEY_ENV`. For
`cloudflare` the model is part of the endpoint, and a model given separately must agree with it.

An endpoint is an HTTP or HTTPS URL without user information and without a query, so that no
credential or parameter can travel in the URL and end up in the archive. HTTPS endpoints are
verified against the certificates the system trusts, and redirects are not followed, so a
request and its credential reach the configured endpoint and nowhere else.

A credential is read from the environment, sent only in a request header, and never written
anywhere, neither in the record nor in the archive. A record must be shareable without
revealing how its author authenticates.

An evaluation sent to a remote endpoint requires `--allow-confidential` when any excerpt
has confidential or unknown storage. Local evaluators can use a loopback endpoint. The archive contains the
requests and responses. The sidecar contains the run metadata, excerpt identities, and outcomes.
Both are encrypted when any evaluated text is confidential or its storage is unknown. Public
archives are written to `.evidence/assessments/` and can be shared with their sidecars through
Git for independent re-examination. The Ledger can also carry public archives linked
by captured records for each assessed pair.

## Exit Statuses

Every command of `evidence assess` distinguishes three outcomes, so that a check can tell a
failed verification from a misuse:

| Status | `coverage` | `citation-correctness` and `replay` |
|---|---|---|
| 0 | the report was produced and no check failed | every claim was assessed |
| 1 | a threshold or the breadth check failed | at least one claim was refused or failed, after the run was recorded |
| 2 | the targets, options, or project could not be read | the input, configuration, or credential is invalid and nothing was sent, or the run could not be recorded |

Problems with the input are detected before anything is sent: an unknown claim, a part that
cannot be found, a missing credential, an invalid endpoint, or a replay that does not match the
recorded run. Status 1 of an evaluation never means that a claim was found unsupported. A label
is an outcome, not a failure, and an evaluation that ends with every claim `contradicted` exits
with 0.

## What Verification Guarantees

Coverage guarantees that text without evidence is visible. Every counted line is either backed
by a matched claim, declared primary by its author, covered by a claim that has to be judged
again or repaired, or reported as uncovered, and a citation or claim too coarse to say what
rests on what is reported as broad. Because coverage is computed from the same states that
decide currency, it falls whenever a source changes, and it rises only through a new judgment or
a new declaration by an author.

Assessment guarantees that an evaluation can be examined. A record states which evaluator was
asked, about exactly which texts at exactly which versions, and what it answered, including when
it did not. The archive allows the same questions to be put again, and anyone who holds the
texts can put them to a different evaluator.

Neither guarantees that knowledge is correct. Coverage shows where evidence is, not whether it
supports anything, and an assessment shows what an evaluator said, not whether the evaluator was
right.
