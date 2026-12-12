# evidence assess

> An extension, installed separately with `cargo install --path crates/evidence-assess`.
> `evidence assess ARGS` runs `evidence-assess ARGS`; see [Extensions](extensions.md).

## Name

evidence-assess - Verify Evidence coverage and citation support and issue `.asse` evaluation reports

## Synopsis

```text
evidence assess [<options>] verify [--record] [--output <PATH>] [--no-coverage] [--no-decision]
                [--min <PERCENT>] [--narrow-min <PERCENT>] [--disallow-broad]
                [--questions-per-request <N>] [<target>...]
evidence assess [<options>] coverage [--lines] [--min <PERCENT>] [<target>...]
evidence assess [<options>] coverage --used [--from <target>]... [--files] [--lines]
                [--min <PERCENT>] [<target>...]
evidence assess [<options>] coverage --broad [<target>...]
evidence assess [<options>] decision [--questions-per-request <N>] <target>...
```

where `<options>` are `-C <DIRECTORY>`, `--provider <PROVIDER>`, `--endpoint <URL>`,
`--model <MODEL>`, `--api-key-env <VARIABLE>`, `--allow-confidential`, `--jobs <N>`,
`--timeout <SECONDS>`, and `--json`. They are accepted before or after the subcommand.

## Description

`evidence assess` evaluates how well knowledge in an Evidence project is backed by its
grounds, combining deterministic structural coverage with probabilistic Decision evaluation.
It separates **issuing an evaluation report** (`verify --record` / `--output`) from
**individual stateless checks** (`coverage`, `decision`, and plain `verify`).

Evidence never decides whether knowledge is true, and a Decision model returning `supported`
is not a proof. Instead, `verify --record` (or `--output`) issues a minimal, self-contained
TOML evaluation report (`<subject>.asse`, validated by `schemas/asse.schema.json`) shaped like
a formal certificate's audit counterpart: it omits raw HTTP logs, prose excerpts, storage
classes, and endpoint URLs, and records only **what was evaluated** and **the minimal
specification required for an external party to verify digests, recompute coverage, and
re-examine the evaluation independently**.

### verify

Evaluates whole pieces of knowledge (all knowledge when `<target>...` is omitted) according to project
policy (`[extensions.assess]` in `config.toml` / `config.local.toml`), per-subject overrides
(`[meta.assess]` in `<subject>.evid`), and command-line flags:

1. Resolves the present version (`snapshot`) and canonical `.evid` declaration fingerprint
   (`definition`, excluding `[meta]`) of each target.
2. Evaluates structural `[coverage]` on text subjects (unless disabled by `--no-coverage` or
   `coverage = false`), recording `matched`, `suspect`, `stale`, `broken`, `uncovered`, and
   `narrow_matched` non-blank line counts, `uncovered_lines`, and any `broad` selections on
   the subject or its cited `from` references.
3. Evaluates manual citation entries (`[[evidence]]` without `by`) with the configured
   Decision API (unless disabled by `--no-decision`, `decision = false`, or the absence of
   manual citations). Entries are grouped only within the same piece of knowledge when their cited
   excerpts match in order, so each `<subject>.asse` file is completely self-contained.
4. Checks active policy gates (`min`, `narrow_min`, `allow_broad = false`, `allow_labels`, and
   evaluator refusals).
5. Writes nothing by default. With `--record`, stages `<subject>.asse` sidecars atomically
   through Core's journal and retains all evaluated snapshots in the local object store
   without adding synthetic commits to the subject's Ledger history. With `--output <PATH>`,
   writes `.asse` output to `<PATH>` (a file for one target, or a directory for multiple
   targets).

### coverage

Stateless structural inspection of subject claim coverage, inbound usage coverage (`--used`),
or broad selections (`--broad`). It reads evidence files, pins, and snapshots, writes nothing,
and never contacts a peer or a Decision API.

Each counted (non-blank) line of a text subject receives one status: `matched`, `suspect`,
`stale`, `broken`, or `uncovered` (with `broken > stale > suspect > matched > uncovered` when ranges overlap).
The *backed* share is `matched` divided by counted lines; the *narrow* share excludes broad
entries. `--used` reverses the question to measure which lines of a source are selected by
manual citations across the project (`--from` narrows citing knowledge, `--files` expands
directory subjects). `--broad` lists claim ranges and references exceeding
`broad_share` in files with at least `broad_min_lines` counted lines, exiting with `1` if any
exist.

### decision

Stateless Decision API evaluation of evidence IDs, paths, directories, or individual entries narrowed
with `#<entry>` (`summary#alice`). Sends the extracted statement and cited excerpts in
separate `claims` and `citations` fields and prints the classification (`supported`,
`partial`, `insufficient`, `contradicted` with `P(supported)`, or `refused`) without writing
or modifying any `.asse` file.

### Decision API Providers

| Provider | Default model | Default endpoint | Credential variable | Header |
|----------|---------------|------------------|---------------------|--------|
| `jev` | `jev-1.14.0` | `https://api.typesafe.ai/v1/systemone` | `TYPESAFE_API_KEY` | `Authorization: Bearer` |
| `openai` | `gpt-6-luna` | `https://api.openai.com/v1/decisions` | `OPENAI_API_KEY` | `Authorization: Bearer` |
| `gemini` | `gemini-decision-1` | `https://generativelanguage.googleapis.com/v1beta/decisions` | `GEMINI_API_KEY` | `x-goog-api-key` |
| `foundry` | none: give deployment name | none: ends in `/providers/microsoft/v1/systemone` | `AZURE_API_KEY` | `api-key` |
| `azure-openai` | none: give deployment name | none: ends in `/openai/v1/decisions` | `AZURE_API_KEY` | `api-key` |
| `cloudflare` | taken from `/run/MODEL` in URL | none | `CLOUDFLARE_API_TOKEN` | `Authorization: Bearer` |
| `ollama` | `nimble` | `http://localhost:11434/v1/systemone` | none | |
| `vllm` | none | `http://localhost:8000/v1/systemone` | none | |
| `llama-cpp` | none | `http://localhost:8080/v1/systemone` | none | |
| `system-one` | none | none | none | |

HTTPS endpoints are verified against the system's trusted root certificates, and HTTP
redirects are not followed. Credentials are sent only in HTTP headers and never written to
disk.

## Options

### Common Options

`-C <DIRECTORY>`, `--directory <DIRECTORY>`
: Work in the Evidence project containing `DIRECTORY`.

`--provider <PROVIDER>`, `--endpoint <URL>`, `--model <MODEL>`, `--api-key-env <VARIABLE>`
: Override `[extensions.assess.decision]` and `ASSESS_*` environment defaults. Ignored by
  `coverage`.

`--allow-confidential`
: Authorize sending confidential excerpts to a non-loopback evaluator. Loopback endpoints can
  receive them without this flag.

`--jobs <N>`
: Maximum concurrent HTTP requests in flight (`1..=64`, default `4`).

`--timeout <SECONDS>`
: Per-request HTTP deadline in seconds (`>= 1`, default `120`).

`--json`
: Print structured JSON output instead of text.

### verify

`<target>...`
: Whole-subject Evidence IDs, paths, or directories (omit to verify all knowledge). Use `decision`
  for `#<entry>` selections.

`--record`
: Issue `<subject>.asse` sidecars in the project and retain evaluated snapshots.

`-o <PATH>`, `--output <PATH>`
: Write `.asse` report(s) to `<PATH>` (a file for a single target, or a directory).

`--no-coverage`, `--no-decision`
: Disable coverage or Decision evaluation for this invocation.

`--min <PERCENT>`, `--narrow-min <PERCENT>`, `--disallow-broad`
: Fail verification (status `1`) if matched coverage, narrow coverage, or broad-range count
  violates the gate.

`--questions-per-request <N>`
: Maximum entries sharing identical citations grouped in one request (`1..=64`, default `16`).

## Configuration

Under `[extensions.assess]` in `config.toml` / `config.local.toml`, and per-subject under
`[meta.assess]` in `<subject>.evid` (`coverage = false`, `decision = false`, or sub-tables):

- `coverage.enabled` (boolean, default `true`)
- `coverage.broad_share` (`0.0..=1.0`, default `0.5`)
- `coverage.broad_min_lines` (integer, default `40`)
- `coverage.min`, `coverage.narrow_min` (`0.0..=100.0`, optional thresholds for `verify`)
- `coverage.allow_broad` (boolean, default `true`)
- `decision.enabled` (boolean, default `true`)
- `decision.provider`, `decision.endpoint`, `decision.model`, `decision.api_key_env`
- `decision.questions_per_request` (`1..=64`, default `16`), `decision.jobs` (`1..=64`,
  default `4`), `decision.timeout` (`>= 1`, default `120`)
- `decision.allow_labels` (array of `"supported"`, `"partial"`, `"insufficient"`,
  `"contradicted"`; when omitted, any assessed label passes)

## Exit Status

`0`
: Every check succeeded and all evaluated entries passed active policy gates.

`1`
: A threshold, breadth gate, label policy, or evaluator refusal failed (after `.asse` was
  written when `--record` or `--output` was requested on `verify`).

`2`
: An input, configuration, credential, network transport, malformed response, or storage
  error; no `.asse` file is written.

## See Also

[Coverage](../book/tools/coverage.md), [Citation Assessment](../book/tools/citation-assessment.md),
[Snapshot Encryption](../book/internals/encryption.md), [evidence status](evidence-status.md),
[evidence update](evidence-update.md), [evidence config](evidence-config.md),
[Evidence File Format](guides/evid-format.md)
