# Benchmarking Core and Ledger

Run the optimized benchmark from the repository root. The Core workload requires
`cp` on PATH for the production and clone cases.

```sh
cargo bench --locked -p evidence --bench core-ledger
cargo bench --locked -p evidence --bench core-ledger -- --knowledge 512 --versions 128 --samples 15
cargo bench --locked -p evidence --bench core-ledger -- --filter ledger.history
cargo bench --locked -p evidence --bench core-ledger -- --project . --target agents
```

## Workloads

| Cases | Workload and scale |
|---|---|
| `core.open`, `core.status`, `core.validate`, `core.coverage` | Discover or inspect an editable source and a set of reports. Each report cites four ranges of the common source and, after the first report, also cites its predecessor. The project also declares one production. |
| `core.usage`, `core.downstream` | Compute citation coverage of the shared source, or reach all reports from it through live dependencies. |
| `core.update.*`, `core.pin`, `core.verify`, `core.clone.local` | Plan, update an already current project, propagate a changed source through a real production and adoption, pin a report, verify the store, and clone into an empty directory from a filesystem peer. |
| `ledger.history.*` | Load and verify records, find branch heads, fetch into an empty ledger, and fetch again with the same records and receipts. For every eight reports, there is one record history with `--versions` versions. |
| `ledger.objects.*`, `ledger.journal.adopt` | Read and verify a plaintext or encrypted 9 MiB blob, store a duplicate, copy a multi-chunk shared object, and adopt 32 staged files atomically. |
| `project.*` | Run the Core read workloads against an existing project. Use `--target` to choose which piece of knowledge to use for usage and downstream. These cases only read project data. |

The synthetic cases use disposable directories. The defaults are 256 reports, 64 versions per
history, and nine measured samples per case. The benchmark writes CSV to stdout. Each row records
the case, number of input pieces of knowledge, claims, records, files, or bytes, sample number,
and elapsed wall-clock nanoseconds. Fixture creation and cleanup are outside the timed interval.
Each case has one unreported warm-up, so the readings represent a warm OS cache. Cases that need
a new destination still make a fresh one for every sample.

## Comparing Revisions

Run the same command on both revisions on the same machine and filesystem. For real-project
reads, use the same project snapshot for both binaries and prefer knowledge with many
dependents. Keep configuration and parallelism fixed. Set `EVIDENCE_CONFIG_DIR` to an empty
directory to exclude your global configuration when benchmarking fixtures and unset other
Evidence config overrides. Benchmark against a trusted checkout with ordinary project
configuration. Compare medians and inspect the individual samples for variance. The elapsed
times include filesystem and subprocess latency where the operation uses them.

For profiling, first build with `cargo bench --locked -p evidence --bench core-ledger --no-run`.
Run the executable printed by Cargo with a case filter and enough samples to capture repeated
calls. For example, on macOS:

```sh
path/to/core_ledger-BUILD_ID --filter core.status --samples 200 > status.csv &
bench_pid=$!
sample "$bench_pid" 3 -file status.sample.txt
wait "$bench_pid"
```

Measure release-build paths again after a change. Sampling attributes time to code and system
calls, while the CSV captures the wall-clock effect seen by callers.

## Recorded Results

The [2026-11-29 performance report](performance-2026-11-29.md) compares the baseline
and optimized revisions and links to the measurements behind each median.
