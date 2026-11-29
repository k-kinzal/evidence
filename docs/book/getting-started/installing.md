# Installing Evidence

Before you can use Evidence, you need to install it. Evidence is built from source with
Cargo (Rust's package manager), so the only prerequisite is a Rust toolchain, version 1.92
or later. If you don't already have Rust, install it through [rustup](https://rustup.rs/).

Install the `evidence` CLI:

```sh
cargo install --git https://github.com/k-kinzal/evidence --locked evidence-cli
```

Because the repository is a Cargo workspace with multiple binaries (the CLI and its
extensions), you need to pass the `evidence-cli` package name so Cargo knows which binary
to build. The `--locked` flag compiles against the exact dependency versions recorded in
the repository's `Cargo.lock`.

Verify that the installation succeeded:

```sh
evidence --version
```

```text
evidence 0.1.0
```

That's everything you need to follow this book. Whenever a later chapter uses an extension
such as `evidence-assess`, you can install it the same way by specifying its package name.
For full installation details—including building from a local checkout, installing
extensions, setting up shell completion, and upgrading—see [Install](../../install.md).
