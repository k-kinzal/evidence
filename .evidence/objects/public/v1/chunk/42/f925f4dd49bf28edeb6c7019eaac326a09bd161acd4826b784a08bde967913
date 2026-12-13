# fuzz

[cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) exercises parsers and the Ledger
peer protocol. Fuzzing uses a separate Cargo workspace with nightly Rust and libFuzzer.

## Targets

| Target | Checks |
|--------|--------|
| `evid_parse` | `evidence::format::parse` never panics on arbitrary text. Parsing a rendered definition yields the same definition |
| `selectors` | `span_select` never panics on any selector or document, including `find_unique`. A resolved span stays within the text and on character boundaries |
| `ledger_parse` | Ledger parsers handle arbitrary bytes and preserve canonical representations on round trips |
| `ledger_protocol` | Client and server handle arbitrary and structured peer messages while preserving store invariants |

## Running

The nightly toolchain must be at least the MSRV (1.92):

```sh
cargo +nightly fuzz run evid_parse   -- -max_total_time=60
cargo +nightly fuzz run selectors    -- -max_total_time=60
cargo +nightly fuzz run ledger_parse -- -max_total_time=60
cargo +nightly fuzz run ledger_protocol -- -max_total_time=60
```

On macOS, add `-s none` (`cargo +nightly fuzz run -s none …`): AddressSanitizer deadlocks
at startup there. Every crate forbids `unsafe`, so little is lost.

Seed inputs can go into `corpus/<target>/`; the evidence files in
`crates/evidence/tests/fixtures/` are good seeds. `corpus/`, `artifacts/`, and
`target/` are git-ignored. A crash is saved under `artifacts/<target>/`; reproduce it with
`cargo +nightly fuzz run <target> <file>`.
