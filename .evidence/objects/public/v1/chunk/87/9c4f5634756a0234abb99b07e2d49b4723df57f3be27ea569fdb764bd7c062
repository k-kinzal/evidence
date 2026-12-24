# Citation Assessment

A pinned citation records that someone checked a passage against particular versions of its
sources. Coverage tells you which parts of a document have such citations and whether they are
narrow enough to say what rests on what. Neither tells you whether the cited excerpts actually
*support* the statements. `evidence assess` combines structural coverage with semantic
*Decision* evaluation and, when asked, issues an `.asse` evaluation report for each subject so
anyone outside can re-examine how the knowledge was evaluated.

## Stateless Checks vs. Evaluation Reports

Not every check needs to leave a file behind:

- `evidence assess coverage` inspects line coverage, inbound usage (`--used`), and broad
  selections (`--broad`) without writing anything.
- `evidence assess decision` evaluates knowledge or individual entries (`summary#leader`)
  against a Decision API without writing anything.
- `evidence assess verify` evaluates whole pieces of knowledge according to
  `[extensions.assess]` (in `config.toml` / `config.local.toml`) and `[meta.assess]` (in
  `<subject>.evid`). Add `--record` to issue `<subject>.asse` sidecars in the project, or
  `--output <PATH>` to write `.asse` report(s) elsewhere.

```mermaid
flowchart LR
    stmt["statement text<br/>(summary#leader)"] --> req["request"]
    cites["cited text<br/>(top, scores line 5)"] --> req
    req --> api["Decision API"]
    api --> dist["label + 4 probabilities"]
    cov["structural coverage<br/>(matched / narrow / broad)"] --> asse["<subject>.asse<br/>(minimal evaluation report)"]
    dist --> asse
```

*Figure: `verify --record` combines structural coverage with Decision probability
distributions into a minimal `<subject>.asse` evaluation report.*

Keep two things in mind:

**It is an observation, not a proof.** Even if a Decision model returns `supported`, the model
may be wrong, probabilities may be close, or the rest of the document may be `uncovered` or
`broad`. That is why `.asse` records both structural coverage and the full four-class
probability distribution (`supported`, `partial`, `insufficient`, `contradicted`) rather than
a boolean pass stamp.

**It sends excerpts to the chosen service.** Confidential excerpts require
`--allow-confidential` for non-loopback endpoints. Local loopback providers (`ollama`, `vllm`,
`llama-cpp`) keep requests on your machine.

## Running Spot Checks and Issuing `.asse` Reports

Check a single citation while editing without writing `.asse`:

```sh
evidence assess decision --provider ollama --model nimble 'summary#leader'
```

Verify every piece of knowledge under `reports/` and issue `<subject>.asse` sidecars:

```sh
evidence assess verify --record --provider ollama --model nimble reports/
```

Configure project or per-subject evaluation rules in `.evidence/config.toml` and
`<subject>.evid`:

```toml
# .evidence/config.toml
[extensions.assess.coverage]
min = 90.0
allow_broad = false

[extensions.assess.decision]
provider = "ollama"
model = "nimble"
allow_labels = ["supported"]
```

```toml
# raw-notes.md.evid (primary source: skip coverage & decision gates)
[meta.assess]
coverage = false
decision = false
```

## What `.asse` Records (and Leaves Out)

An `.asse` file (`"$schema" = "https://evidence-cli.github.io/schemas/v1/asse.schema.json"`,
published at `schemas/asse.schema.json`) is **not a log**. It never stores raw HTTP requests,
raw HTTP responses, prose excerpts, storage classes, or endpoint URLs. Instead, it stores:

- `snapshot` and `definition` (`sha256:...` digests of the evaluated subject and normalized
  `.evid` declaration)
- `[coverage]` counts, `uncovered_lines`, and `[[coverage.broad]]` findings; `unreliable` lists the keys of unreliable entries
- `[decision]` (`kind`, `provider`, `model`, `timestamp`, optional `questions_per_request`)
  and `[[decision.evidence]]` entries (`id`, `at`, `definition`, `fragment`, `from` references
  fixed with `@sha256:...` and `fragment` digests, plus `label` and `probabilities` or
  `refused`)

With the referenced snapshots you can extract the selections, check each `fragment`
digest and send the same excerpts to another evaluator. To recompute historical coverage,
you also need the definitions, pins and query selection state from that time. For example,
pinning a previously unpinned claim can change its lines from `stale` to `matched` while
the document and its sources stay byte for byte the same.

A dedicated `defs/summary.evid` gets a sibling `defs/summary.asse` that uses the same
`subject` path. If a template renders `alice.md` and `bob.md`, each member gets its own
report, `alice.md.asse` and `bob.md.asse`. A project recording keeps the subject version
and fixed snapshots named in those reports. An exported copy alone keeps no snapshots.

## Exit Status

`decision` and `verify` exit with `0` when all active policy gates pass and no entry is
refused, `1` when an entry is refused or a policy gate fails (after writing `.asse` when
`--record` or `--output` was requested), and `2` on input, configuration, credential, network,
or malformed-response errors (writing nothing).
