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

- **`verify`**: Evaluates whole pieces of knowledge according to `[extensions.assess]` (in
  `config.toml` / `config.local.toml`) and `[meta.assess]` (in `<subject>.evid`), combining
  structural `[coverage]` and semantic `[decision]` checks. Writes nothing by default; pass
  `--record` to issue `<subject>.asse` sidecars in the project (retaining the evaluated snapshots
  in the store), or `--output <PATH>` to write `.asse` report(s) to a file or directory.
- **`coverage`**: Stateless structural inspection of subject claim coverage, inbound usage
  coverage (`--used`), and broad selections (`--broad`). Never writes `.asse` files.
- **`decision`**: Stateless Decision API evaluation of knowledge, directories, or individual entries
  (`<id>#<entry>`). Never writes `.asse` files.

`evidence-assess` does not include `replay` or `.asse` verification subcommands: `.asse` reports
exist so external auditors and independent tools can verify fragment digests, recompute coverage,
and re-examine evaluations without trusting `evidence-assess`. Rust callers can parse and
serialize `.asse` files via `evidence_assess::AssessmentFile`.

## `.asse` Evaluation Reports

An `.asse` file is a TOML evaluation report, not an HTTP or execution log. Raw requests, raw
responses, prose excerpts, storage classes, and endpoint URLs are omitted. Instead, `.asse`
records:

- `"$schema" = "https://evidence-cli.github.io/schemas/v1/asse.schema.json"`
- `snapshot` and `definition` (`sha256:...` digests of the evaluated subject and normalized
  `.evid` declaration)
- `[coverage]`: exact non-blank line counts (`matched`, `suspect`, `stale`, `broken`, `uncovered`,
  `narrow_matched`), `uncovered_lines`, and `[[coverage.broad]]` findings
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
