# evidence assess

> An extension, installed separately with `cargo install --path crates/evidence-assess`.
> `evidence assess ARGS` runs `evidence-assess ARGS`; see [Extensions](extensions.md).

## Name

evidence-assess - Measure Evidence coverage and assess citation support

## Synopsis

```text
evidence assess [<options>] coverage [--lines] [--min <PERCENT>] [<target>...]
evidence assess [<options>] coverage --used [--from <target>]... [--files] [--lines]
                [--min <PERCENT>] [<target>...]
evidence assess [<options>] coverage --requirements [--revision <SNAPSHOT>] [--min <PERCENT>] <target>
evidence assess [<options>] coverage --broad [<target>...]
evidence assess [<options>] citation-correctness [--questions-per-request <N>] <target>...
evidence assess [<options>] replay <target> <RUN>
evidence assess [<options>] show TARGET [RUN]
evidence assess [<options>] migrate-sidecars
```

where `<options>` are `-C <DIRECTORY>`, `--provider <PROVIDER>`, `--endpoint <URL>`,
`--model <MODEL>`, `--api-key-env <VARIABLE>`, `--allow-confidential`, `--jobs <N>`,
`--timeout <SECONDS>`, and
`--json`. They are accepted before or after the subcommand.

## Description

`evidence assess` answers two questions about a project's claims.

*Coverage* (`coverage`) measures locally how much of a subject is backed by claims, how
much of a source is selected by claims in other documents, and which requirements are
satisfied by claims. It reads evidence files, pins, and snapshots; it writes nothing and
never contacts a peer or a decision API.

*Citation assessment* (`citation-correctness`, `replay`) sends the text selected by each
claim, together with the text selected by its references, to an external decision API and
stores the response as an *assessment record*. Evidence never decides whether a claim is
true. An assessment record is a reproducible account of a single evaluation: what was
asked, which exact versions were evaluated, which provider and model were used, and what
the provider answered.

### coverage

Each counted line of a text subject receives one status:

`matched`
: Inside a claim whose health is `matched`: its pin is current.

`primary`
: Inside a `[[primary]]` range only: content that needs no source.

`stale`
: Inside a claim that is stale or has never been pinned.

`broken`
: Inside a claim whose selector or references cannot be resolved.

`uncovered`
: Outside all claims and primary ranges.

`excluded`
: Outside the scope declared with `[[scope]]`. Excluded lines are not counted.

Blank lines are not counted. The *backed* share is the ratio of matched plus primary lines
to counted lines; the *by-claims* share counts matched lines only; and the *narrow* shares
repeat both calculations excluding broad claims (see `--broad`). For a produced subject,
coverage is computed on the adopted version; if the working file differs, a note is
printed to standard error.

With no target, every pair in the project is reported—one row each plus a total row. A
target that selects exactly one pair prints a detailed report for that pair. Pairs without
a text subject (directories and binary files) are skipped in the table and counted on a
final `skipped` line; use `--used` for them.

In claim coverage, `--lines` applies to the single-pair detailed view. A multi-pair
selection uses the summary table. In usage coverage, the line listing needs a
single file and reports a warning when there are several.

`--used` reverses the question: for each target, it measures which lines are selected by
claim references. Each line is `matched`, `stale`, or `broken` according to the health of
the selecting claim, `unused` if no reference selects it, or `excluded`. A target may also
be a file or directory inside a directory subject. References fixed to another `revision`
of the target are excluded from the count and reported on a `note` line.

For a single target's `[[requirements]]`, `--requirements` reports whether each
requirement is satisfied by a claim (`satisfies = "ID"` on a reference). Each requirement
has one of five states: `matched`, `stale`, `broken`, `other-revision` (satisfied only by
claims fixed to another revision), or `none`.

`--broad` lists claim ranges and references that select too much of a file to serve as
precise evidence: more than `coverage.broad_share` of the counted lines in a file with at
least `coverage.broad_min_lines` counted lines. A broad range is accepted once its claim
carries `broad = "REASON"`; until then, the command exits with status `1`.

### citation-correctness

For every selected claim, `citation-correctness`:

1. Captures the exact inputs: the claim's selected text and the text selected by each of
   its references. The current subject is used for editable pairs, the adopted version for
   produced pairs, and the named version for references fixed with `revision`. Only text
   is assessed.
2. Groups claims whose citation texts are identical and in the same order into a single
   request, with one named question (`q0`, `q1`, ...) per claim and at most
   `--questions-per-request` claims per request. Claims and citations are sent in separate
   `claims` and `citations` fields.
3. Sends the requests, at most `--jobs` concurrently, each with a deadline of `--timeout`
   seconds. HTTP redirects are not followed.
4. Records the run: the complete exchange (requests, responses, endpoint, requested and
   returned model identifiers, and provider request IDs) is stored as a single archive in
   the local object store, and its digest becomes the *run ID*. The archive is plaintext only when
   every captured statement and citation in the run has plaintext storage. A
   confidential input or an unknown storage class makes the entire archive confidential. The run is then appended through the
   journal to the assessment record of every evidence ID involved.
5. Prints the run ID and one line per claim.

The assessment record for an evidence file sits beside it, replacing the final `.evid`
suffix with `.asse` (for example, `design.md.evid` pairs with `design.md.asse`). It is a
JSON file storing the evidence ID and a list of runs. Each run records its run ID, storage
class, timestamp, kind (`citation-correctness`), evaluator (the provider), model, and one
result per claim—including the claim ID, the hashes of the definition, snapshots, and
selected fragments, the request and question it belonged to, and the outcome. A run
spanning multiple evidence IDs appears with the same run ID in each of their assessment
records. Credentials are sent only in HTTP headers and are never stored.

Each claim is judged on its citations as a whole, matching the subject, behavior, and
conditions described by the claim. The outcome is one of four labels:

`supported`
: The citations establish every material part of the claim.

`partial`
: The citations establish at least one material part and leave another open.

`insufficient`
: The citations establish none of the material parts and do not show the opposite.

`contradicted`
: An excerpt shows the opposite of a material part for the same subject and conditions.
  This takes precedence over the other labels.

A successful result stores all four probabilities and, when returned by the provider, a
`confidence` value whose meaning depends on the provider. To estimate how many parts of a
compound claim are supported, select and assess each part as a separate claim. A request
that is refused, fails, or returns a malformed probability distribution is still recorded
as `refused` or `failed` with its error so that failed runs remain replayable.

### replay

`replay` reads the archive for run `RUN` through any evidence ID or path linked to it,
resends every original request with its original grouping, questions, and model, and
records the answers as a new run (with a new run ID and a reference to the original run in
its archive) in the same assessment records. A confidential run requires its local
archive and project key. A public run can be replayed after fetching its Ledger
record and archive, or from a Git checkout containing the sidecar and archive. The provider and model are taken from the recorded run; if
`--provider` or `--model` is given, it must match the recorded value. The endpoint must
also match the recorded endpoint—either the provider's default endpoint or the same URL
passed via `--endpoint`—so that credentials are never sent to a different endpoint. A
provider may return different probabilities for the same request; run
`citation-correctness` again to assess edited selections or changed sources.

### show

`show TARGET` lists the assessment runs for an Evidence ID or path, including public runs
from its applied Ledger history. Use `--json` to read their results. `show TARGET RUN`
prints the complete archive as JSON after verifying its ID and link to the pair.

### migrate-sidecars

Run `migrate-sidecars` on older worktrees before garbage collection. It registers the
archives and their input snapshots for retention, makes eligible public archives available
for synchronization, and seals legacy confidential entries in one transaction. Run IDs are
preserved. It performs no evaluation and
requires the project key to read the sealed results later. With `--json`, the
result is an object with the number of migrated entries in `sealed`.

A version 1 sidecar stores plaintext runs as JSON objects and confidential runs
as `{"key":"sha256:…","sealed":"…"}`. The second field is hexadecimal authenticated
ciphertext, bound to the Evidence ID. A reader with a different key skips the entry.
Re-recording an identical archive ID keeps the existing entry. The sidecar path
must be a regular file or absent and cannot be another pair's subject.

Git can carry public `.asse` files and their public archives under
`.evidence/assessments/<hex-run-id>`. Core publishes registered public archives and links them to their pairs during record capture (for example,
`evidence update --offline`). Subsequent peer synchronization transfers those
archives. A peer can list and replay public runs from the applied Ledger history
without a Git checkout. Confidential run bodies stay with the keyed worktree.

For confidential material previously published in Git, migrating the current
sidecars prevents further plaintext publication from the worktree. Treat existing
copies as already disclosed, limit access to affected mirrors and archives, and
request removal from recipients. Published Git history, clones, forks, backups,
and evaluator records are separate copies.

### Decision API Providers

| Provider | Default model | Default endpoint | Credential variable | Header |
|----------|---------------|------------------|---------------------|--------|
| `jev` | `jev-1.14.0` | `https://api.typesafe.ai/v1/systemone` | `TYPESAFE_API_KEY` | `Authorization: Bearer` |
| `openai` | `gpt-6-luna` | `https://api.openai.com/v1/decisions` | `OPENAI_API_KEY` | `Authorization: Bearer` |
| `gemini` | `gemini-decision-1` | `https://generativelanguage.googleapis.com/v1beta/decisions` | `GEMINI_API_KEY` | `x-goog-api-key` |
| `foundry` | none: give the deployment name | none: ends in `/providers/microsoft/v1/systemone` | `AZURE_API_KEY` | `api-key` |
| `azure-openai` | none: give the deployment name | none: ends in `/openai/v1/decisions` | `AZURE_API_KEY` | `api-key` |
| `cloudflare` | taken from `/run/MODEL` in the URL | none | `CLOUDFLARE_API_TOKEN` | `Authorization: Bearer` |
| `ollama` | `nimble` | `http://localhost:11434/v1/systemone` | none | |
| `vllm` | none | `http://localhost:8000/v1/systemone` | none | |
| `llama-cpp` | none | `http://localhost:8080/v1/systemone` | none | |
| `system-one` | none | none | none | |

A provider without a default endpoint or model requires `--endpoint` or `--model`. A local
server requires a model supported by its decision endpoint. HTTPS endpoints are verified
against the system's trusted root certificates.

## Options

### Common Options

`-C <DIRECTORY>`, `--directory <DIRECTORY>`
: Work in the Evidence project containing `DIRECTORY`. Defaults to the current directory.
  `evidence -C DIR assess ...` has the same effect, because the core runs the extension in
  `DIR`.

`--provider <PROVIDER>`
: The decision API protocol and defaults to use, chosen from the providers table above.
  Defaults to `ASSESS_PROVIDER`, or `jev` if unset. For `replay`, the recorded provider is
  used; if specified, this option must match it. Ignored by `coverage`.

`--endpoint <URL>`
: The full decision API URL, including the operation path. Must use `http` or `https`,
  without user information or a query string. Defaults to `ASSESS_ENDPOINT`, or the
  provider's default endpoint. For `replay`, this must match the recorded endpoint unless
  that endpoint is the provider's default. Ignored by `coverage`.

`--model <MODEL>`
: The model ID, or for `foundry` and `azure-openai`, the deployment name. Defaults to
  `ASSESS_MODEL`, or the provider's default model. For `cloudflare`, the model is read
  from the endpoint URL; if specified, this option must match it. For `replay`, this must
  match the recorded model. Ignored by `coverage`.

`--api-key-env <VARIABLE>`
: Read the credential from the environment variable `VARIABLE` instead of the provider's
  default variable. The credential is sent in the provider's header, or as
  `Authorization: Bearer` for providers without a default header, allowing authentication
  to local endpoints. Defaults to `ASSESS_API_KEY_ENV`. A provider with a default variable
  fails with exit status `2` when that variable is unset or empty.

`--allow-confidential`
: Authorize sending confidential excerpts to a non-loopback evaluator. Set it for
  each new evaluation or replay that sends such inputs. An endpoint on the loopback
  interface can receive them without this flag.

`--jobs <N>`
: Maximum number of concurrent in-flight requests, from `1` to `64`. Defaults to `4`.

`--timeout <SECONDS>`
: Deadline for each HTTP request in seconds, at least `1`. Defaults to `120`.

`--json`
: Print structured output instead of text; see [Output](#output).

`-h`, `--help`; `-V`, `--version`
: Print help or the version.

### coverage

`<target>...`
: Evidence IDs or paths: a pair, a directory of pairs, or—with `--used`—a file or
  directory inside a directory subject. With no target, every pair is included. A single
  target selecting one pair prints the detailed report; otherwise, a table is printed.

`--lines`
: With a single pair, print every line of the subject with its status after the summary
  instead of collapsing into ranges. With `--used`, print the lines of the target, which
  must be a single file. Cannot be combined with `--requirements`.

`--min <PERCENT>`
: Exit with status `1` if the reported share is below `PERCENT`: the backed share (matched
  plus primary) for claim coverage, the used share for `--used`, or the matched share for
  `--requirements`. For a table, the total row is compared.

`--used`
: Report usage coverage of the targets. Cannot be combined with `--requirements` or
  `--broad`.

`--from <target>`
: With `--used`, count only claims from these pairs (IDs or paths). Repeat to include
  multiple pairs.

`--files`
: With `--used`, add one row per file of a directory subject. A target inside a directory
  subject that spans multiple files includes these rows automatically.

`--requirements`
: Report requirement coverage for a single target: the pair that declares the
  requirements.

`--revision <SNAPSHOT>`
: With `--requirements`, inspect the requirements in this revision (`sha256:...`) of the
  target instead of its current version.

`--broad`
: List broad claim ranges of the targets and broad references to them, exiting with status
  `1` if any range is unacknowledged. Cannot be combined with `--used` or
  `--requirements`.

### citation-correctness

`<target>...`
: Evidence IDs, paths, or directories, each optionally followed by `#CLAIM` to select a
  single claim. A target without `#` selects all of its claims. At least one claim must be
  selected.

`--questions-per-request <N>`
: Maximum number of claims grouped into a single request, from `1` to `64`. Defaults to
  `16`. Claims are grouped only when their citation texts are identical.

### replay

`<target>`
: Any evidence ID or path whose assessment record contains the run.

`<RUN>`
: The run ID, as printed by `citation-correctness` and stored in the assessment record.

## Configuration

`coverage.broad_share`
: Share (`0.0` to `1.0`) of a file's counted lines above which a range is considered
  broad. Defaults to `0.5`.

`coverage.broad_min_lines`
: Minimum number of counted lines a file must have before a range can be considered broad.
  Defaults to `40`.

`store.encryption`
: Controls the default storage of project objects. Assessment storage follows the
  captured inputs of the run.

These settings are read from the configuration layers described in
[evidence config](evidence-config.md), including `EVIDENCE_COVERAGE__BROAD_SHARE` and
equivalent environment variables.

## Environment

`ASSESS_PROVIDER`, `ASSESS_ENDPOINT`, `ASSESS_MODEL`, `ASSESS_API_KEY_ENV`
: Defaults for `--provider`, `--endpoint`, `--model`, and `--api-key-env`.

`TYPESAFE_API_KEY`, `OPENAI_API_KEY`, `GEMINI_API_KEY`, `AZURE_API_KEY`, `CLOUDFLARE_API_TOKEN`
: Provider credentials, as listed in the provider table.

`NO_COLOR`
: Disable colors. Output is colored only on a terminal.

## Output

### Text

The `coverage` table has one row per pair and a `total` row:

```text
backed   by-claims  narrow   lines  broad  pair
```

`backed` and `by-claims` are the shares defined above, `narrow` is the backed share
excluding broad claims, `lines` is the number of counted lines, and `broad` is the number
of broad ranges.

The detailed report for a single pair starts with `SUBJECT SNAPSHOT  X% backed (Y% by
matched claims, rest primary); without broad claims X% (Y%)`, followed by the line counts
per status, then either a `STATUS lines RANGE CLAIMS` line per contiguous range or (with
`--lines`) `STATUS NUMBER | TEXT` for every line, and finally one `claim HEALTH ID lines
RANGE REASONS` line per claim, with a `hint:` line whenever Evidence can suggest a fix.

The `--used` table has the columns:

```text
used     matched  narrow   in-scope  excluded  broad  target
```

where `used` counts lines selected by any claim, `matched` counts lines selected by
matched claims, and `narrow` counts lines selected by non-broad claims.

`--requirements` prints `ID SNAPSHOT  X% of N requirement(s) matched`, followed by one
line per requirement showing its state, ID, lines, and satisfying claims as
`ID#CLAIM (HEALTH)`.

`--broad` prints the threshold, one `broad CLAIM  TARGET#FIRST-LAST  SELECTED/TOTAL lines
(SHARE)` line per range (showing `broad (acknowledged)` followed by the reason once
acknowledged), and a count of unacknowledged ranges.

`citation-correctness` and `replay` print `Assessment RUN`, followed by one line per
claim: `ID#CLAIM  LABEL  P(supported)=P`, `ID#CLAIM  refused`, or
`ID#CLAIM  failed (ERROR)`.

### JSON

With `--json`, `coverage` prints `{"version": 1, KEY: REPORT}`, where `KEY` is `coverage`
(claim coverage), `usage` (`--used`), `requirements`, or `broad`. A table of pairs
contains `reports`, `skipped`, `counts`, `ratio`, `evidence_ratio`, `narrow_ratio`,
`narrow_evidence_ratio`, and `broad`. A single pair contains `id`, `subject`, `snapshot`,
`content`, `counts`, the four ratios, `lines` (one status per line), `segments`, and
`claims`. The `usage` report contains `reports`, `skipped`, `counts`, `ratio`,
`matched_ratio`, `narrow_ratio`, and `broad`. The `requirements` report contains `id`,
`snapshot`, `ratio`, and `requirements` (each with `id`, `lines`, `state`, and `claims`).
The `broad` report contains `broad_share`, `broad_min_lines`, `broad` (each range with
`claim`, `target`, `lines`, `selected`, `total`, `share`, and `acknowledged`), and
`unacknowledged`. All ratios are between `0` and `1`.

`citation-correctness` and `replay` print `{"id": RUN, "results": [...]}`, where each
result contains `target` (the claim and exact inputs), `request`, `question`, `status`,
and—depending on the status—the assessed value or `error`.

## Exit Status

`0`
: Success.

`1`
: A `--min` threshold was not met, a broad range is unacknowledged, or at least one claim
  was refused, failed, or received a malformed probability distribution. The run is
  recorded first.

`2`
: An input, configuration, or storage error, such as an unknown target or claim, a
  selection containing no claims, a missing credential, a replay that does not match
  its recorded run, or a run that could not be saved. Input and configuration errors
  are detected before any request is sent.

A provider response that exceeds 32 MiB fails the affected request. A failure to load
TLS trust roots exits with status `2` before an evaluator request is sent. The recorded
request includes the evaluator instructions, including guidance to distinguish actions
a test performs from behaviors it asserts. The instruction wording can evolve with the
adapter.

## Examples

These examples use a project with a requirements document `req`, a design document
`design` whose claim satisfies one requirement, a 60-line source `source`, and a page
`page` whose claim cites all of `source`.

Claim coverage of the entire project:

```console
$ evidence assess coverage
backed   by-claims  narrow   lines  broad  pair
100.0%   100.0%    100.0%       4      0  design
100.0%   100.0%    100.0%       2      0  page
  0.0%     0.0%      0.0%       2      0  req
  0.0%     0.0%      0.0%      60      0  source
  8.8%     8.8%      8.8%      68      0  total (4 pairs)
```

The two documents with claims are fully backed; the sources have no claims of their own,
bringing the total down to 8.8%.

Detailed report for a single document:

```console
$ evidence assess coverage design
design.md sha256:7d11ca0692cf  100.0% backed (100.0% by matched claims, rest primary); without broad claims 100.0% (100.0%)
  matched 4  primary 0  stale 0  broken 0  uncovered 0  (non-blank lines)
  matched   lines 1-7       totp
  claim matched  totp                     lines 1-7
```

The heading selector `# Design` extends to the end of the file, so the single claim covers
all four counted lines.

Requirement coverage with a threshold for CI:

```console
$ evidence assess coverage --requirements req --min 60
req sha256:4e430f6d4654  50.0% of 2 requirement(s) matched
  matched        login-mfa            lines 1-1      design#totp (matched)
  none           audit-logs           lines 2-2
$ echo $?
1
```

`login-mfa` is satisfied by `design#totp`, while nothing satisfies `audit-logs`, so the
matched share of 50% falls below the 60% threshold.

Line-by-line usage coverage of a source:

```console
$ evidence assess coverage --used req --lines
used     matched  narrow   in-scope  excluded  broad  target
 50.0%    50.0%    50.0%         2         0      0  req
matched       1 | MFA is required.
unused        2 | Logs must be kept.
```

Broad citations before and after acknowledgment:

```console
$ evidence assess coverage --broad
broad: a range over 50% of the counted lines of a file of at least 40 lines
  broad page#all  source#1-60  60/60 lines (100%)
1 broad range(s), 1 not acknowledged
$ echo $?
1
```

After adding `broad = "the page summarizes the whole source"` to claim `all`:

```console
$ evidence assess coverage --broad
broad: a range over 50% of the counted lines of a file of at least 40 lines
  broad (acknowledged) page#all  source#1-60  60/60 lines (100%)  — the page summarizes the whole source
1 broad range(s), 0 not acknowledged
```

The threshold comes from configuration; with `broad_share` set to `1.0`, no range is
flagged as broad:

```console
$ EVIDENCE_COVERAGE__BROAD_SHARE=1.0 evidence assess coverage --broad
broad: a range over 100% of the counted lines of a file of at least 40 lines
0 broad range(s), 0 not acknowledged
```

Assess one claim against a local vLLM server (here, an endpoint where nothing is
listening):

```console
$ export ASSESS_PROVIDER=vllm ASSESS_ENDPOINT=http://127.0.0.1:9/v1/systemone ASSESS_MODEL=test
$ evidence assess --timeout 2 citation-correctness 'design#totp'
Assessment sha256:83d442696ce2dd64de1051bb57d70372e5a228b020d68bdff730fa271e37317b
design#totp  failed (io: Connection refused (os error 61))
```

The failure is recorded as a run in `design.md.asse`, and the command exits with status
`1`.

Without a credential, no request is sent:

```console
$ evidence assess citation-correctness design
evidence-assess: set TYPESAFE_API_KEY to the API credential: environment variable not found
```

The default provider is `jev`, which requires `TYPESAFE_API_KEY`; the exit status is `2`.

Replay a recorded run. The endpoint must be passed again because it is not the provider's
default:

```console
$ evidence assess replay design sha256:50a56e73785079211536736a4b9dd2996a3d8a9c501253d2fe8288762b5cadaf
evidence-assess: set --endpoint to the original endpoint (http://127.0.0.1:9/v1/systemone) to replay this run
$ evidence assess replay --endpoint http://127.0.0.1:9/v1/systemone --timeout 2 page sha256:50a56e73785079211536736a4b9dd2996a3d8a9c501253d2fe8288762b5cadaf
Assessment sha256:446f025516ec112b3e99aa315749c0c7f987da8091e26a82429a487afe795dd6
design#totp  failed (io: Connection refused (os error 61))
page#all  failed (io: Connection refused (os error 61))
```

The original run covered claims in both `design` and `page`, so naming either one replays
both; the replay is recorded as a new run with its own run ID.

## See Also

[Coverage](../book/tools/coverage.md), [Citation Assessment](../book/tools/citation-assessment.md),
[Replay](../book/internals/replay.md), [Snapshot Encryption](../book/internals/encryption.md),
[evidence status](evidence-status.md), [evidence update](evidence-update.md) (`--pin`),
[evidence config](evidence-config.md), [Evidence File Format](guides/evid-format.md)
