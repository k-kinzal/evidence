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

Each `.asse` report records an evaluation of one version. With the referenced snapshots
you can check the digests of the exact excerpts the evaluator saw. To recompute historical
coverage you also need the corresponding definitions, pins, query selections, graph and
measurement settings. An allowed answer records a policy decision about the response.
It cannot establish the truth of a statement.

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
3. Sends claims with direct citations to the configured Decision API unless disabled
   by `--no-decision` or `decision = false`. Claims with only queries still count for
   structural coverage. Claims that cite identical texts in the same order can share a
   request within one subject.
4. Checks thresholds, breadth, allowed labels, refusals and `allow_unreliable`. If neither check
   produced an observation and no entry is unreliable, text output says `skip`. With no policy failure the exit status remains 0.
5. Writes only on request. `--record` stages all project sidecars with the subject and
   fixed snapshots named in the reports. A change during evaluation cannot substitute a
   newer citation. If the evaluated version is unavailable, the old records remain.

For a dedicated `defs/note.evid` declaring `subject = "../note.md"`, look for
`defs/note.asse` with the same `subject`. For members of a template, look beside each
subject (`pages/a.md.asse`, `pages/b.md.asse`). The template itself has no report.
Assess rejects conflicting destinations and reports for another subject. Adopt a new
anonymous definition or template with `evidence update` before recording.

`--output PATH` exports one file for a single subject, or mirrors the report paths under a
directory. Reserve project report paths for `--record`. Exports adjust `subject` for
their location and retain no snapshots. When both options are used, the project
transaction commits first and each export follows individually.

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
exist. The thresholds include each measured subject's `[meta.assess.coverage]` settings.
`coverage --broad X` checks claims on X and incoming citations of X. `verify X` checks
claims on X and the citations they make.

### decision

Stateless Decision API evaluation of evidence IDs, paths, directories, or individual entries narrowed
with `#<entry>` (`summary#alice`). A complete path takes precedence over a suffix. For one
claim, name one subject. Give the claim an explicit ID if two splits are possible.
The request sends separate `claims` and `citations` fields. The command prints `supported`,
`partial`, `insufficient` or `contradicted` with `P(supported)`, or `refused` for a refusal.
The command leaves `.asse` files untouched.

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
: Issue project reports and retain the snapshots named in them.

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

- `allow_unreliable` (boolean, default `true`): with `false`, `verify` fails for each entry that is
  marked [`unreliable`](guides/evid-format.md#unreliable-evidence-unreliable) or rests on one that is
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
: A threshold, breadth gate, label policy, unreliable-entry policy, or evaluator refusal failed (after `.asse` was
  written when `--record` or `--output` was requested on `verify`).

`2`
: An input, configuration, credential, network transport, malformed response, or storage
  error. Those failures occur before any report is written. A later export error can leave earlier writes in place.

## See Also

[Coverage](../book/tools/coverage.md), [Citation Assessment](../book/tools/citation-assessment.md),
[Snapshot Encryption](../book/internals/encryption.md), [evidence status](evidence-status.md),
[evidence update](evidence-update.md), [evidence config](evidence-config.md),
[Evidence File Format](guides/evid-format.md)
