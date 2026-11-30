# Core and Ledger performance on 2026-11-29

## Environment and procedure

The measurements used an Apple M3 with 24 GiB RAM, macOS 26.4.1, APFS, Rust 1.92.0,
and the optimized Cargo bench profile. The baseline was
`9596521d8b60d2ae4ffd83a0cb29ec458f5e7ddc` and the candidate was
`6328282b212fb102ebcf26c14b479116da247f46`. The read-only project cases used
one archive of `7f4d26e161d2c9a2db7d9d4ea93150ce21fb20fa` for both binaries.
The archive contains the tracked subjects and shared objects. The runs used an empty global Evidence configuration and the
harness's default production and storage settings.

The synthetic workload used `--pairs 128 --versions 32 --samples 5`. The graph
scaling run used `--pairs 512 --filter core.downstream --samples 5`.
The reference checkout used `--project <archive> --target agents --samples 3`
for project discovery, status, and downstream traversal.
Each timing is the median of the reported samples after one warm-up. The
[raw CSV](performance-2026-11-29.csv) contains the individual wall-clock observations.
The workstation was heavily loaded during measurement. The timings for project
discovery and Ledger history loading, outside the changes, show variation
between the broad runs. The interleaved follow-up gives a closer comparison
for graph traversal and local refetch.
The runs cover warm-cache reads, local filesystem peers, and the storage and
journal operations in the [benchmark guide](performance.md).

## Bottlenecks

- During synthetic `core.status`, sampling the baseline attributed 1,508 of
  2,509 main-thread samples to hashing inside a repeated editable-source capture.
  The stack also showed repeated walks of the graph that decides confidentiality.
  Status, validation, and citation coverage now reuse the resolver within a read
  operation. Editable file captures are bounded to 16 MiB and 4,096 files per
  operation. Each subsequent inspection reads the worktree again.
- Downstream traversal rebuilt the outgoing dependency list of every pair for
  each reached pair. The traversal and update propagation now build a reverse
  index once from the current workspace. The traversal still follows
  current-version edges in discovery order.
- During a local refetch of 2,048 records, 2,567 of 2,594 main-thread samples
  were in receipt marking. The profile included temporary-file creation,
  publication attempts, cleanup, and validation of the existing receipt. The
  optimized path validates the existing empty receipt directly and still
  atomically publishes new receipts. The local transport also avoids
  preparing the inventory used by the TCP range exchange.

## Remaining cost of a local clone

In a baseline clone with 130 pairs, 2,139 of 2,153 main-thread samples were
in worktree preparation. One discovery call under per-record adoption
accounted for 1,399 samples. Large imports still repeatedly discover and parse
the partially adopted worktree while checking for local edits and path
collisions. The clone benchmark includes those checks and the journaled
adoptions.

## Synthetic workload

| Case | Units | Before, ms | After, ms | Before / after |
|---|---:|---:|---:|---:|
| `core.open` | 130 | 258.389 | 324.323 | 0.80× |
| `core.status` | 130 | 10,070.665 | 1,865.330 | 5.40× |
| `core.validate` | 130 | 12,999.583 | 2,246.778 | 5.79× |
| `core.coverage` | 130 | 18,782.772 | 7,190.492 | 2.61× |
| `core.usage` | 130 | 12,891.092 | 4,244.440 | 3.04× |
| `core.downstream` | 130 | 105.034 | 0.130 | 808.21× |
| `core.update.plan` | 130 | 475.989 | 685.290 | 0.69× |
| `core.update.noop` | 130 | 2,841.794 | 3,074.839 | 0.92× |
| `core.update.changed` | 130 | 2,776.419 | 2,658.651 | 1.04× |
| `core.pin` | 4 | 2,719.160 | 2,790.959 | 0.97× |
| `core.verify` | 130 | 536.941 | 493.904 | 1.09× |
| `core.clone.local` | 130 | 63,407.582 | 15,674.761 | 4.05× |
| `ledger.history.load` | 512 | 600.926 | 127.619 | 4.71× |
| `ledger.history.heads` | 512 | 0.180 | 0.140 | 1.28× |
| `ledger.history.fetch` | 512 | 3,278.899 | 1,914.161 | 1.71× |
| `ledger.history.refetch` | 512 | 607.723 | 218.849 | 2.78× |
| `ledger.objects.read.plain` | 9,437,184 | 538.130 | 364.750 | 1.48× |
| `ledger.objects.read.encrypted` | 9,437,184 | 1,765.655 | 1,370.648 | 1.29× |
| `ledger.objects.put.duplicate` | 9,437,184 | 847.527 | 613.941 | 1.38× |
| `ledger.objects.copy.chunks` | 9,437,184 | 2,002.008 | 831.667 | 2.41× |
| `ledger.journal.adopt` | 32 | 151.614 | 41.311 | 3.67× |

## Larger dependency graph

| Case | Units | Before, ms | After, ms | Before / after |
|---|---:|---:|---:|---:|
| `core.downstream` | 514 | 1,729.698 | 0.307 | 5638.03× |

## Reference checkout

| Case | Units | Before, ms | After, ms | Before / after |
|---|---:|---:|---:|---:|
| `project.open` | 289 | 3,701.680 | 1,153.725 | 3.21× |
| `project.status` | 289 | 118,590.428 | 9,461.197 | 12.53× |
| `project.downstream` | 289 | 4,492.648 | 7.090 | 633.70× |

## Interleaved confirmation

Each workload ran in the order baseline, candidate, candidate, baseline.
Each invocation warmed up once and recorded three samples. The table pools six
samples per revision. These invocations used `--filter ledger.history.refetch
--pairs 128 --versions 32` and `--filter core.downstream --pairs 512`.

| Case | Units | Before, ms | After, ms | Before / after |
|---|---:|---:|---:|---:|
| `ledger.history.refetch` | 512 | 587.507 | 159.797 | 3.68× |
| `core.downstream` | 514 | 295.003 | 0.300 | 982.66× |
