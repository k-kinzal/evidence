# Changing Evidence

Start with the [architecture](AGENTS.md#architecture) and the [specification](spec/README.md)
for the behavior you are changing. Add a new capability in an
[Extension](spec/extensions.md#boundary-of-the-core). For an in-tree Extension, add its
crate to the `extension` layer in [strata.toml](strata.toml). Keep the decisions and
tests for that capability in the Extension.

## During development

Install `cargo-strata` once with `cargo install --locked --version 0.5.2 cargo-strata`.
Run `cargo strata check --strict` at the repository root after changing dependencies,
module boundaries or lint policy. It checks the main, experimental and fuzz workspaces.

Keep rules about who may depend on whom in [strata.toml](strata.toml).
Use [deny.toml](deny.toml) for advisories, licenses, sources, versions and packages
that must stay out of the entire dependency graph. Run `cargo machete` at the
repository root to find unused dependencies.

Run the tests for the decision you touched. For example, these two tests exercise
how Core identifies an adopted run and what survives removal of an Extension.

```sh
cargo nextest run --locked -p evidence -p evidence-client -E 'test(adopted_run_requires) | test(removing_an_extension)'
cargo clippy --locked -p evidence -p evidence-client --all-targets --all-features -- -D warnings
```

For a faster edit cycle, set `EVIDENCE_TEST_FAST_IO=1` and `EVIDENCE_TEST_FAST_KDF=1`
for the test command. Leave both unset for durability and key derivation tests.
Run `cargo fmt --check` from the root of each workspace you changed.
For tests in the experimental workspace pass `--manifest-path experimental/Cargo.toml`.

Fix lint findings at their source. Evaluate a recurring false positive against the
workspace's lint policy in `Cargo.toml` and Clippy's settings in `clippy.toml`.
Local `allow` and `expect` attributes fail the structural check.

## Checking Core decisions

Build the CLI from this checkout with `cargo build --locked -p evidence-cli` and
use `./target/debug/evidence` for the commands below. Before exchanging new records,
upgrade participants that read them. Earlier builds reject the new `execution` and
`file_name` fields. The updated reader preserves existing record IDs in both public
encodings. It can [reproduce an older run](spec/reproduction.md#selecting-the-execution-to-reproduce)
when the historical observation identifies its method. Rust callers constructing
`RunRecord` or `InputVersion` directly must supply the new optional fields.

Start with the [required comparisons](spec/core-verification.md#required-comparisons).
Install elan, Python 3.11 or newer and `jq` alongside the Rust tools. Run the following
at the repository root with a new output directory for each measurement.

```sh
python3 formal/core/check.py target/core-pr
python3 formal/core/check.py target/core-long --nightly --seed 59165
```

The first command runs the proofs, axiom audit, case generation, public API comparisons
and a restore and reproduction in a disposable checkout. The second runs longer histories.
The report directory contains `report.json`, raw command logs and observations by test.
To replay a CI failure, use the mode and seed from that report.

When changing a rule, review its premises, both sides of the comparison and the citations
in `evidence/`. Rebuild `evidence`, then run `evidence update --offline --isolated knowledge.core-cases`
if the generator changed. Follow the [pin review procedure](spec/README.md#how-this-specification-is-traced)
for the affected claims. The check reads the [test matrix](spec/core-verification.md)
from the specification and rejects missing cases or observations.

## What to review

- For a Core or Ledger change, identify the general property or the bug in an existing
  guarantee. Can you explain it without naming an Extension? Ledger deals with record
  structure. Core gives those records meaning.
- Who owns the decision? Check new public signatures, aliases, re-exports and callbacks
  for ways to bypass that owner. Check both directions of an internal dependency.
  Consider whether the change would let an Extension bypass a Core constraint.
- Which facts can change independently? Change one in a test and assert both what
  changes and what remains true. For example, apply a different verification threshold
  to the same measurement. The verdict may change. The stored observation must survive.
- Remove the Extension from the scenario. Do the knowledge, evidence, history and
  freshness still have the same meaning? See
  [what an examination never changes](spec/verification.md#what-an-examination-never-changes).
- Follow the [citation review procedure](spec/README.md#how-this-specification-is-traced)
  when a cited passage changes. Review the selected text before pinning a claim.
  CI restores accepted records offline and checks freshness without pinning claims.

## When checks run

| When | Scope |
| --- | --- |
| [Pull requests](.github/workflows/pr.yml) | Boundaries, formatting, Clippy, unused dependencies, the main workspace's dependency policy, docs, feature combinations, Lean proofs, fast workspace tests including [published schemas](crates/evidence-schema/tests/cli.rs), production durability tests, doctests, experimental CLI tests and [self-tracing](.github/workflows/self-trace.yml). [GUI checks](.github/workflows/gui.yml) run on macOS for relevant changes. |
| [Daily](.github/workflows/nightly.yml) | Real I/O and key derivation, large transfers, MSRV, coverage, [fuzzing](fuzz/README.md), benchmarks, new advisories in the main workspace, full dependency checks for experimental and fuzz, citation usage and GUI tests. |
| Monday through Saturday (JST) | [Targeted mutations](.config/mutants-daily.toml) of adopted runs, cited snapshots and report paths. |
| [Sunday (JST)](.github/workflows/weekly.yml) | [Broader mutation tests](.config/mutants-weekly.toml) include the targeted cases and run in eight shards. |

To reproduce a missed mutation, use `cargo mutants --list --config .config/mutants-daily.toml`
to inspect the selection, then run `cargo mutants --config .config/mutants-daily.toml --test-tool nextest`.
For a weekly finding, use the weekly configuration with `--workspace` and the shard from
the job. Check the baseline first. A missed change calls for a test of observable behavior
or an explanation of why the change is equivalent. A timeout is inconclusive.
