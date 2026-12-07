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
lines of a subject, which ones rest on matched, suspect, stale, or broken evidence entries, and which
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
detection from the Evidence Graph and `[extensions.assess]` / `[meta.assess]` policy without
requiring coverage annotations inside `.evid` files. It provides stateless check commands
(`coverage`, `decision`) and a primary `verify` command that evaluates targets according to
policy and, when `--record` or `--output` is passed, issues minimal self-contained `.asse`
evaluation reports for external re-examination.

```mermaid
flowchart LR
    cov["Assess coverage"] --> inspect["Core: versions, ranges, and freshness"]
    dec["Assess decision"] --> inspect
    ver["Assess verify"] --> cov
    ver --> dec
    ver -- "--record / --output" --> asse["<subject>.asse evaluation report"]
    dec -- "claimed and cited text" --> evaluator["Evaluator"]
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
| `suspect` | the range of a suspect evidence entry |
| `stale` | the range of a stale (or never pinned) evidence entry |
| `broken` | the range of a broken evidence entry, where that range can still be found |
| `uncovered` | no evidence entry |

Where ranges overlap, the most severe status wins, in the order `broken`, `stale`,
`suspect`, `matched`, `uncovered`. A line that rests on a judgment that has to be made again needs attention whatever
else covers it, so overlapping with a matched entry must not hide it. An entry whose `at` range
cannot be found covers no lines at all, since there are no lines it can be said to cover, and
the lines it was meant to cover become uncovered.

From these statuses, claim coverage reports the **backed** share (`ratio`): the matched
non-blank lines divided by all non-blank lines (0 when the file has no non-blank lines), along
with the **narrow** share (`narrow_ratio`) computed without broad entries. A suspect, stale, or broken
line does not count as backed until someone reviews and pins it again, so coverage falls when a
source changes, just as it falls when someone adds unsupported text.

In the example the report reads:

```console
$ evidence assess coverage summary
summary.md sha256:5679df86ce0a  57.1% backed; without broad claims 57.1%
  matched 4  suspect 0  stale 0  broken 0  uncovered 3  (non-blank lines)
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
manual evidence entry selects it, and its status is the state of that entry: `matched`, `suspect`,
`stale`, or `broken`, the most severe winning where references overlap. A non-blank line that no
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

An evaluation of evidence is made to verify knowledge continuously, and what `evidence assess`
issues when `--record` or `--output` is requested on `verify` is an **evaluation report**
(`<subject>.asse`, validated by `schemas/asse.schema.json`). Like a proof certificate in formal
methods—except that empirical knowledge cannot be deductively proven true—an `.asse` file is not
an execution log: it omits raw HTTP requests, raw HTTP responses, prose excerpts, storage engine
classes, and network endpoints, and records only **what was evaluated** and **the minimal
specification required for anyone outside to re-examine it**.

Each `<subject>.asse` file is self-contained for one subject version:

| An `.asse` report records | Why |
|---|---|
| `"$schema"` (`https://evidence-cli.github.io/schemas/v1/asse.schema.json`) | declares the format contract |
| `subject` (when not using the standard `<subject>.asse` sidecar layout) | locates the evaluated subject |
| `snapshot` and `definition` (`sha256:...`) | binds the exact evaluated subject version and normalized `.evid` declaration (excluding `[meta]`) |
| `[coverage]`: `matched`, `suspect`, `stale`, `broken`, `uncovered`, `narrow_matched`, `uncovered_lines`, `broad`, and non-default thresholds | records how completely and narrowly evidence covered the subject, deterministically checkable from the snapshots |
| `[decision]` / `[[decision]]`: `kind`, `provider`, `model`, `timestamp`, and non-default `questions_per_request` | specifies the exact protocol, rubric, model, and batching needed to reconstruct the evaluator requests |
| `[[decision.evidence]]`: `id`, `at`, `definition`, `fragment`, `from` (`{ ref = "...@sha256:...", fragment = "sha256:..." }`), and outcome (`assessed` with `label`, `probabilities`, optional `confidence`, or `refused`) | binds the exact statement and cited excerpts by content digest and records the observed probability distribution or refusal |

The `fragment` digest covers the exact extracted text sent to the evaluator, whitespace included,
and every `from` reference fixes `@sha256:<snapshot>`. Because the texts are deterministically
recoverable from the snapshots, `.asse` never copies confidential prose. Its bytes are identical
whether snapshots are stored in plaintext or encrypted.

When `evidence assess verify --record` writes `<subject>.asse`, Core stages the file atomically
through the project journal and retains the evaluated subject and cited snapshots in the local
object store without adding synthetic `define` records to the subject's Ledger history.
Transport failures or malformed evaluator responses exit before any `.asse` file is written, so
transient execution errors never enter an evaluation report.

An assessment report is a record of an evaluation, never a certificate guaranteeing correctness.
Having `supported` on declared entries says nothing if most of the subject is `uncovered` or
`broad`, and a Decision model is a fallible probabilistic observer rather than an oracle. The
report does not change the state of any evidence entry, is not read when currency is decided,
and never pins anything.

## Evaluating Citation Correctness

`evidence assess decision` runs citation evaluation on its own without writing files, and
`evidence assess verify` runs both structural coverage and citation evaluation according to
`[extensions.assess]` (in `config.toml` / `config.local.toml`) and per-subject `[meta.assess]`
(in `<subject>.evid`). In `decision`, targets are pairs, paths, or directories, optionally
narrowed to a single entry with `#` (`summary#alice`); `verify` operates on whole pairs.

```mermaid
sequenceDiagram
    participant A as evidence assess
    participant C as Core
    participant E as evaluator
    A->>C: inspect present subject and cited snapshots
    Note over C: resolves the present or fixed version,<br/>extracts exact texts and hashes fragments
    C-->>A: statement and cited texts, with snapshot and fragment digests
    A->>A: group entries within each pair that cite identical texts
    A->>E: one request per group, claims and citations in separate fields
    E-->>A: probability distribution per question, or a refusal
    opt verify --record
        A->>C: retain snapshots and atomically stage <subject>.asse
    end
```

The texts are taken from the present versions, as [The Present Version](freshness.md) defines
them: the content as it stands for editable knowledge, the adopted version for produced
knowledge, and the named revision for a fixed citation. Any entry whose statement or cited part
cannot be resolved stops the command before any request is sent.

The statement texts and cited texts are sent in separate `claims` and `citations` fields, and
each question names its statement by index, instructing the evaluator to treat both as quoted
data:

```json
{
  "claims": ["## Alice\n\nAlice scored 7.\n\n"],
  "citations": ["alice,9\n"]
}
```

Entries within the same pair whose cited texts are identical, in the same order, are grouped
into one request (never across different pairs, so every `<subject>.asse` remains self-contained).
A request holds at most 16 questions by default (`--questions-per-request`, 1 to 64), at most 4
requests run concurrently (`--jobs`, 1 to 64), and each request has a deadline of 120 seconds
(`--timeout`).

Each entry is judged against its citations as a whole, for the subject, behavior, and conditions
it describes, and the answer is one of four labels:

| Label | The citations |
|---|---|
| `contradicted` | contain an excerpt that explicitly shows the opposite of a material part of the statement, for the same subject and conditions |
| `supported` | establish every material part of the statement, and contradict none |
| `partial` | establish at least one material part and leave another unestablished, and contradict none |
| `insufficient` | establish none of the material parts and do not show the opposite |

Contradiction takes precedence over everything else. Requiring direct evidence of the opposite
under the same conditions keeps a merely different statement from counting as a contradiction.

An answer is accepted only as a probability distribution over the four labels: each probability
lies between 0 and 1, the chosen label has probability no lower than any other, and the four sum
to 1 within 0.02. Optional `confidence` in `0..=1` is preserved when supplied. An evaluator that
explicitly declines a question is recorded as `refused`. A transport failure, HTTP error,
missing answer, or invalid distribution aborts the command with status 2 without writing `.asse`.

```console
$ evidence assess verify --record --provider system-one \
    --endpoint http://127.0.0.1:18765/decision --model test summary
ok    summary  backed 57.1% (narrow 57.1%, broad 0)
      summary#total  supported  P(supported)=0.9
      summary#alice  supported  P(supported)=0.85
      recorded summary.md.asse
```

## External Re-examination

Re-examining (追試) an `.asse` evaluation report is intentionally outside `evidence assess`'s own
command set: `evidence assess` issues `.asse` reports so independent external tools, auditors, or
harnesses can verify and re-evaluate them without trusting `evidence assess`.

An `.asse` report supports three levels of external re-examination by anyone holding the
referenced snapshots:

1. **Deterministic offline verification**: recompute `snapshot` and `definition`, extract each
   `at` and `from` selector from its `@sha256:...` snapshot to check `sha256(text) == fragment`,
   recompute `[coverage]` counts and `broad` ranges, and check probability distribution axioms.
2. **Same-evaluator reproduction**: reconstruct the exact `citation-correctness` request payload
   from the verified statement and citation texts together with `provider`, `model`, and
   `questions_per_request`, and send it to an endpoint for that provider to check consistency or
   model drift over time. Because `.asse` records no network URL, an untrusted `.asse` file can
   never redirect credentials to another host.
3. **Cross-evaluator examination**: pass the same verified `(statement, citations)` pairs to a
   different model, provider, or human reviewer to obtain an independent second opinion.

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
has confidential or unknown storage. Local evaluators can use a loopback endpoint. Because an
`.asse` report stores only snapshot and fragment digests (`sha256:...`), never raw prose or raw
HTTP payloads, confidential text never enters `.asse`; external re-examination of confidential
subjects requires access to the underlying snapshots (via the project key or exact dependency
possession).

## Exit Statuses

Every command of `evidence assess` distinguishes three outcomes, so that a check can tell a
failed verification from a misuse:

| Status | `coverage` | `decision` and `verify` |
|---|---|---|
| 0 | the report was produced and no check failed | every evaluated entry was assessed and all active policy gates passed |
| 1 | a threshold or the breadth check failed | at least one entry was refused or a coverage/decision policy gate failed (after `.asse` was written when `--record` or `--output` was given) |
| 2 | the targets, options, or project could not be read | the input, configuration, credential, network transport, or evaluator response is invalid and nothing was written |

Problems with input, configuration, transport, or malformed distributions exit with status 2
without writing `.asse`. By default, status 1 on `decision` or `verify` means an entry was
refused or a configured coverage/label policy gate failed; without `allow_labels` configured,
any valid assessed label (including `contradicted`) exits with 0.

## What Verification Guarantees

Coverage guarantees that text without evidence is visible. Every counted non-blank line is
either backed by a matched evidence entry, covered by an entry that has to be judged again or
repaired, or reported as uncovered, and a citation or entry too coarse to say what rests on
what is reported as broad. Because coverage is computed from the Evidence Graph and the same
states that decide currency, it falls whenever a source changes, and it rises only through a
new judgment or a new citation.

Assessment guarantees that an evaluation can be examined independently. An `.asse` report states
exactly what subject version and evidence definitions were evaluated, how completely and narrowly
evidence covered the subject, which provider and model judged each citation, which exact fragment
digests were shown, and what probability distribution came back. Anyone holding the snapshots can
verify every digest and coverage count offline and put the exact same excerpts to the same or a
different evaluator.

Neither guarantees that knowledge is correct. Coverage shows where evidence is, not whether it
supports anything, and an assessment shows what an evaluator said, not whether the evaluator was
right.
