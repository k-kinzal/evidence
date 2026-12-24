# evidence-assess

`evidence-assess` verifies structural coverage and semantic citation support in an Evidence
project, and issues minimal `.asse` evaluation reports (`schemas/asse.schema.json`) optimized for
independent external re-examination. Install it from the workspace with
`cargo install --path crates/evidence-assess`.

```sh
evidence assess verify --record --provider ollama --model nimble report
evidence assess verify --output out/ --provider jev --jobs 8 reports/
evidence assess coverage report --lines
evidence assess decision --provider ollama --model nimble 'notes#release-date'
```

## Subcommands

- **`verify`** evaluates whole subjects using `[extensions.assess]` and `[meta.assess]`.
  It reports the observations and whether they satisfy the active policy. Use `--record`
  to keep project reports and their named snapshots, or `--output PATH` to export files.
- **`coverage`** measures claims on a subject, citations of it (`--used`), or broad
  selections (`--broad`). The subject's breadth settings apply to each measurement.
- **`decision`** evaluates claims with direct citations. A whole path wins over a possible
  `#claim` suffix. Queries alone supply no text. Both standalone checks are read-only.

`AssessmentFile::sidecar_path` and `AssessmentFile::read_knowledge` use the same layout.
A dedicated `defs/a.evid` declaring `subject = "../a.md"` has a `defs/a.asse` report
with the same `subject`. A template that renders `a.md` and `b.md` has a separate report
beside each member, `a.md.asse` and `b.md.asse`. A directory export mirrors these paths.

With the referenced snapshots, external tools can verify fragment digests and evaluate the
same excerpts again. Recomputing coverage also needs the matching definitions, pins,
query selections and graph at evaluation time. Applying `AssessPolicy::failures` to a
parsed `AssessmentFile` tests new acceptance rules against the recorded observations
without another evaluator call.

## `.asse` Evaluation Reports

An `.asse` file is a TOML evaluation report, not an HTTP or execution log. Raw requests, raw
responses, prose excerpts, storage classes, and endpoint URLs are omitted. Instead, `.asse`
records:

- `"$schema" = "https://evidence-cli.github.io/schemas/v1/asse.schema.json"`
- `snapshot` and `definition` (`sha256:...` digests of the evaluated subject and normalized
  `.evid` declaration)
- `[coverage]`: exact non-blank line counts (`matched`, `suspect`, `stale`, `broken`, `uncovered`,
  `narrow_matched`), `uncovered_lines`, and `[[coverage.broad]]` findings; `unreliable` lists the keys of unreliable entries
- `[decision]` / `[[decision]]`: `kind`, `provider`, `model`, `timestamp`, optional
  `questions_per_request`, and `[[decision.evidence]]` entries binding each statement (`id`,
  `at`, `definition`, `fragment`) and its fixed `from` references (`ref` with `@sha256:...` +
  `fragment`) to the observed classification (`supported`, `partial`, `insufficient`,
  `contradicted` with all four probabilities, or `refused`).

## Decision API Providers

Use `--provider`, `--model`, and `--endpoint` (or `ASSESS_PROVIDER`, `ASSESS_MODEL`,
`ASSESS_ENDPOINT`, or `[extensions.assess.decision]` in `config.toml`) to select the Decision
API. Credentials are read from environment variables and sent only in HTTP headers.

| Provider | Default model | Default endpoint | Credential environment variable |
|---|---|---|---|
| `jev` | `jev-1.14.0` | `https://api.typesafe.ai/v1/systemone` | `TYPESAFE_API_KEY` |
| `openai` | `gpt-6-luna` | `https://api.openai.com/v1/decisions` | `OPENAI_API_KEY` |
| `gemini` | `gemini-decision-1` | `https://generativelanguage.googleapis.com/v1beta/decisions` | `GEMINI_API_KEY` |
| `foundry` | Deployment name | Required, ending in `/providers/microsoft/v1/systemone` | `AZURE_API_KEY` |
| `azure-openai` | Deployment name | Required, ending in `/openai/v1/decisions` | `AZURE_API_KEY` |
| `cloudflare` | Taken from `/run/<model>` | Required | `CLOUDFLARE_API_TOKEN` |
| `ollama` | `nimble` | `http://localhost:11434/v1/systemone` | Optional |
| `vllm` | Required | `http://localhost:8000/v1/systemone` | Optional |
| `llama-cpp` | Required | `http://localhost:8080/v1/systemone` | Optional |
| `system-one` | Required | Required | Optional |
