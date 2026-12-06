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
consist mostly of statements that cite nothing. Coverage answers this question: of the non-blank
lines of a subject, which ones rest on matched, stale, or broken evidence entries, and which
ones rest on nothing.

The second is whether a judgment was any good. A matched claim rests on exactly what was
judged, but the person who pinned it may have been wrong. Evidence cannot decide this. It can
let an evaluator, such as a model behind a decision API, give its opinion, and it can record
that opinion together with exactly what the evaluator was shown. Assessment does this.

Core resolves the present or fixed subject, each evidence entry's range, each cited part, and
their snapshot identities and storage classes. It also supplies each entry's freshness and
stores opaque derived records under the project's retention, confidentiality, and
synchronization rules. The [Extension contract](extensions.md#boundary-of-the-core) applies to
any caller.

`evidence assess` computes subject claim coverage, inbound usage coverage, and broad-range
detection purely from the Evidence Graph and its `[extensions.assess.coverage]` configuration,
without requiring coverage annotations inside `.evid` files. It also defines the evaluation
requests and outcomes, the sidecar and archive formats, and the interpretation and replay of
those records.

```mermaid
flowchart LR
    cov["Assess coverage"] --> inspect["Core: versions, ranges, and freshness"]
    assess["Assess citation correctness"] --> capture["Core: freeze claim text and citations"]
    assess --> record["Core: record opaque payload and inputs"]
    replay["Assess replay"] --> record
    assess -- "claimed and cited text" --> evaluator["Evaluator"]
    replay -- "archived requests" --> evaluator
```

## A Running Example

The chapter extends the project of [The Currency of Knowledge](freshness.md). The scores
(`scores.csv`, written by hand) and the generated total are unchanged, and the summary gains a
title and a section that nothing supports.

```markdown
<!-- summary.md -->
# Season Summary

## Total

The total of all scores is 15.

## Alice

Alice scored 7.

## Outlook

Next season starts in May.
```

```toml
# summary.md.evid
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "summary"

[[evidence]]
id = "total"
at = "heading:## Total"
from = "./total.txt"
note = "The section states the generated total."

[[evidence]]
id = "alice"
at = "heading:## Alice"
from = "./scores.csv#lines:3"
note = "Alice's score is the third line of the table."
```

Both manual evidence entries are pinned.

## Counted Lines

Coverage is measured in lines, because a line is the unit that every text format shares and that
a reader can point at. It applies only to text. The lines of a binary file cannot be counted, and
a directory subject is counted file by file where a report looks into its files.

A line of a subject is **counted** when it is not blank. A line is blank when it contains only
whitespace. Blank lines carry no statement, so they neither need evidence nor count as having
it. Every counted line is counted exactly once, however many evidence entries cover it, so that
one passage cited by many entries cannot make a document look better covered than it is. In the
example, the summary has seven counted (non-blank) lines.

Coverage is always measured on the present version of a subject, as
[The Present Version](freshness.md) defines it. For generated knowledge that is the adopted
version, not whatever its file holds, and a report states when the two differ.

## Claim Coverage

Claim coverage looks at one subject and asks which of its lines rest on manual evidence entries
in the Evidence Graph. Every line gets one status:

| Status | The line lies in |
|---|---|
| `matched` | the range of a matched evidence entry |
| `stale` | the range of a stale (or never pinned) evidence entry |
| `broken` | the range of a broken evidence entry, where that range can still be found |
| `uncovered` | no evidence entry |

Where ranges overlap, the most severe status wins, in the order `broken`, `stale`, `matched`,
`uncovered`. A line that rests on a judgment that has to be made again needs attention whatever
else covers it, so overlapping with a matched entry must not hide it. An entry whose `at` range
cannot be found covers no lines at all, since there are no lines it can be said to cover, and
the lines it was meant to cover become uncovered.

From these statuses, claim coverage reports the **backed** share (`ratio`): the matched
non-blank lines divided by all non-blank lines (0 when the file has no non-blank lines), along
with the **narrow** share (`narrow_ratio`) computed without broad entries. A stale or broken
line does not count as backed until someone reviews and pins it again, so coverage falls when a
source changes, just as it falls when someone adds unsupported text.

In the example the report reads:

```console
$ evidence assess coverage summary
summary.md sha256:5679df86ce0a  57.1% backed; without broad claims 57.1%
  matched 4  stale 0  broken 0  uncovered 3  (non-blank lines)
  uncovered lines 1-2
  matched   lines 3-6       total
  matched   lines 7-10      alice
  uncovered lines 11-13
  claim matched  total                    lines 3-6
  claim matched  alice                    lines 7-10
```

Of the seven non-blank lines, the four non-blank lines of `## Total` and `## Alice` are
matched, while the title and `## Outlook` are uncovered. The same project under the changes of
the running example of [The State of a Claim](freshness.md):

| Change | Matched | Stale | Broken | Uncovered | Backed |
|---|---|---|---|---|---|
| as pinned | 4 | 0 | 0 | 3 | 57.1% |
| Bob's score corrected, command not yet run | 4 | 0 | 0 | 3 | 57.1% |
| the command adopts the new total | 2 | 2 | 0 | 3 | 28.6% |
| Alice's score corrected | 2 | 2 | 0 | 3 | 28.6% |
| Alice's row deleted from the scores | 2 | 0 | 2 | 3 | 28.6% |
| the heading `## Alice` renamed | 2 | 0 | 0 | 5 | 28.6% |

## Usage Coverage

Usage coverage looks at a source from the other side of the Evidence Graph and asks which of
its parts are cited by other pairs. A line of a source is **used** when a reference of some
manual evidence entry selects it, and its status is the state of that entry: `matched`, `stale`,
or `broken`, the most severe winning where references overlap. A non-blank line that no
reference selects is `unused`.

Only manual citation entries count. The inputs of an automated command are evidence too, but a
command reads its inputs as a whole for a computation. Usage coverage asks which statements of
a source other knowledge rests on, and that is what manual citations state. In the example, the
scores are read by the `sum` command of `total` in full, yet only Alice's row is cited:

```console
$ evidence assess coverage --used scores --lines
used     matched  narrow   lines  broad  target
 33.3%    33.3%    33.3%       3      0  scores
unused        1 | name,score
unused        2 | bob,8
matched       3 | alice,7
```

When Alice's score is corrected, line 3 becomes `stale` and the matched share falls to zero
while the used share stays at a third. When the section `## Alice` cannot be found, line 3 is
`broken`.

A reference without a selector selects every line of the target subject. A reference fixed to
the present version counts like one that follows it. A reference fixed to any other revision is
listed separately (`other_revision`) and not counted, because it cites content the present
version may no longer have. For a directory subject, every file is counted on its own and their
counts are summed; a reference with `path` selects only the file or directory it names, and a
file that is not text is skipped and reported together with the entries that cite it anyway.

Usage can be restricted to the entries of chosen pairs with `--from`. This answers questions
such as which parts of a specification its tests cite, as opposed to which parts anything cites:

```console
$ evidence assess coverage --used scores --from summary
```

## Broad Ranges

An evidence entry that covers most of a long document makes claim coverage look complete
without saying which part rests on what. A reference that selects most of a long source makes
usage coverage look complete in the same way, and as [Sameness of Content](freshness.md)
explains, it is also affected by every change anywhere in what it selects. Both cases are
detected.

A range is **broad** when it selects strictly more than a given share of the counted non-blank
lines of a file that has at least a given number of counted non-blank lines. The share defaults
to `0.5` (one half) and the minimum line count defaults to `40`. Both are configured in
`[extensions.assess.coverage]` in project or local configuration (`config.toml`) as
`broad_share` (between `0.0` and `1.0`) and `broad_min_lines`. The minimum exists because
selecting all of a short file is precise: the whole file is exactly what is meant, as with the
single number that `total` holds. The ranges checked are the claimed part of every manual
evidence entry, measured against its own subject, and the selection of every reference, measured
against the file it selects from.

Claim coverage and usage coverage also state their shares without broad ranges, as **narrow**
shares, so that a high share earned by a few broad ranges can be seen for what it is. Suppose a
60-line log is cited by three entries of a findings document, one citing the whole log, one
lines 1 to 31, and one lines 1 to 30:

```console
$ evidence assess coverage --broad
broad: a range over 50% of the counted lines of a file of at least 40 lines
  broad findings#all  log#1-60  60/60 lines (100%)
  broad findings#most  log#1-31  31/60 lines (52%)
2 broad range(s)
```

Thirty lines are exactly half and therefore not broad. The usage of the log is 100%, its narrow
usage 50%. In the same way, a 50-line document with one entry over lines 1 to 45 and another
over the remaining five is 100% backed, but only 10% without broad entries.

## Coverage as a Check

Coverage is meant to be used as a check that runs alongside tests: a document that falls behind
its sources fails it, just as a document to which someone adds unsupported text does. All
coverage reports are computed locally from the Evidence Graph, pins, and present versions. They
change nothing and contact no peer and no evaluator, so a check gives the same answer whenever
it is run against the same state.

`evidence assess coverage` reports claim coverage by default, `--used` usage coverage, and
`--broad` broad ranges. Without targets, or with targets that select several pairs, claim and
usage coverage are reported as one row per pair and a total. The total is computed over all
counted lines together, so a long document weighs more than a short one. Pairs without a text
subject are skipped from claim coverage, counted, and reported. A single pair is reported in
detail, and `--lines` prints every line with its status. With `--used`, a target can also be a
file or directory inside a directory subject, and `--files` adds one row per file.

A report becomes a check through a threshold or through breadth:

| Report | Fails when |
|---|---|
| claim coverage with `--min PERCENT` | the backed share, or for several pairs the total backed share, is below the percentage (or a target failed to count) |
| usage coverage with `--min PERCENT` | the share matched by current entries over all targets is below the percentage |
| `--broad` | any broad range exists among the targets or the citations of them (or a target failed to count) |

A broad range alone does not fail an ordinary report. It fails only the `--broad` report,
so that a project decides for itself whether breadth is to be enforced. Every report can also
be produced as JSON. The Extension writes its own documents; the envelope of
[Interfaces](interfaces.md) belongs to the `evidence` command, and Extensions are free to choose
their output.

## Assessment Records

An evaluation of evidence is made outside the system, and what evidence keeps of it is a record.
An **assessment record** is stored through Core's managed evaluation record store (under the
`assess` namespace) linked to each evaluated pair. It accumulates the **runs** of
evaluations of that pair's claims, in the order they were recorded, and it changes only by
recording a new run. A run that evaluated claims of several pairs is linked to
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

Use `evidence assess show TARGET` to list runs and `evidence assess show TARGET RUN` to
read an archive. Public archives travel through the generic `assess` links of the owning
pairs' Ledger histories. The Extension checks the archive format, the public input classes,
and the result's relationship to the selected pair after Core verifies the content identity.
Git can carry public sidecars and archives independently.

## Evaluating Citation Correctness

`evidence assess citation-correctness` is the one kind of evaluation the Extension defines. It
asks an evaluator, for each selected claim, whether its citations establish what it claims.
Targets are pairs, paths, or directories, and a single entry is selected with `#`, as in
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
    A->>C: submit archive bytes, snapshot inputs, and companion files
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
document cannot pose as an instruction to the evaluator. For the summary's entry `alice`, after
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

Coverage guarantees that text without evidence is visible. Every counted non-blank line is
either backed by a matched evidence entry, covered by an entry that has to be judged again or
repaired, or reported as uncovered, and a citation or entry too coarse to say what rests on
what is reported as broad. Because coverage is computed from the Evidence Graph and the same
states that decide currency, it falls whenever a source changes, and it rises only through a
new judgment or a new citation.

Assessment guarantees that an evaluation can be examined. A record states which evaluator was
asked, about exactly which texts at exactly which versions, and what it answered, including when
it did not. The archive allows the same questions to be put again, and anyone who holds the
texts can put them to a different evaluator.

Neither guarantees that knowledge is correct. Coverage shows where evidence is, not whether it
supports anything, and an assessment shows what an evaluator said, not whether the evaluator was
right.
