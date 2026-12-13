# Evidence

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](#license)

**Knowledge goes stale. Evidence keeps it current.**

Evidence is the dependency system for knowledge. It produces and maintains knowledge from what that knowledge rests on: the command that generated it, or the sources it cites. Change a source, and Evidence knows exactly which knowledge just went stale. It rebuilds what it can, and flags the rest.



## Use Cases

- **Requirements traceability**: find requirements that nothing satisfies, and claims that nothing supports
- **Specification drift**: catch the moment a formal model and its implementation part ways
- **Decision records**: reopen a decision, or a rejected alternative, when its assumptions change
- **Living wikis**: refresh every page whose sources changed, and nothing else
- **Vulnerability triage**: keep triage reports in step with the advisories, scans, and analyses they rest on
- **Negative results**: keep watching a "nothing found" finding until something turns up
- **Evaluation datasets**: tie each expected answer to the facts that make it correct
- **Conclusion debugging**: swap the sources and methods behind two conflicting conclusions to see which one made the difference
- **Forecast review**: keep each prediction with the evidence it was made on, and score it against what happened
- **Continuity drills**: see what can no longer be rebuilt when a source, a subscription, or an access right goes away
- And many other use cases

## Requirements

- Rust 1.92 or later

## Installation

```sh
cargo install --git https://github.com/k-kinzal/evidence --locked evidence-cli
```

## Getting Started

See [Getting Started](docs/book/getting-started/index.md).

## Evidence as a reference project

This repository uses Evidence to trace its own specification, implementation, tests, and
documentation. The `.evid` files in [`evidence/`](evidence/) connect those subjects to their
sources. The [specification](spec/README.md#how-this-specification-is-traced) shows how to
inspect the citations, review changes, and reproduce a generated subject.

## Experimental applications

- [Evidence Workbench](experimental/evidence-gui/README.md) is a desktop application for tracing, reviewing, and updating Evidence projects through the Client and registered Extensions.
- [evidence-wiki](experimental/evidence-wiki/README.md) presents an Evidence project as an agent-maintained wiki.
- [evidence-knowledge](experimental/evidence-knowledge/README.md) builds evidence-backed ontologies, knowledge graphs, and decision traces for agents to query.

Build the experimental extensions explicitly with `cargo build --manifest-path experimental/Cargo.toml -p evidence-wiki -p evidence-knowledge`.

## Development

See [Changing Evidence](CONTRIBUTING.md) for local checks, design review and CI coverage.
See [Benchmarking Core and Ledger](docs/performance.md) for performance workloads and profiling.

## License

Licensed under either of

- [Apache License, Version 2.0](LICENSE-APACHE)
- [MIT license](LICENSE-MIT)

at your option.
