# Install

Evidence is distributed as Rust source code and installed with Cargo. The `evidence` CLI is
a single executable, and extensions are separate executables that you can install only when
you need them.

## Requirements

You need a Rust toolchain, version 1.92 or later. If you don't have Rust installed, get it
with [rustup](https://rustup.rs/), then check your version:

```sh
rustc --version
```

If your version is older than 1.92, update it with `rustup update`.

## Installing the CLI

Install the `evidence` command directly from GitHub:

```sh
cargo install --git https://github.com/k-kinzal/evidence --locked evidence-cli
```

You need to include `evidence-cli` at the end because the repository is a Cargo workspace
containing multiple binaries (the CLI and its extensions). Without a package name, Cargo
exits with `multiple packages with binaries found`. Passing `--locked` ensures Cargo
builds with the exact dependency versions in `Cargo.lock` rather than resolving newer ones.

Cargo installs the binary into `~/.cargo/bin`, which `rustup` adds to your `PATH`.

### From a Local Checkout

If you want to contribute to Evidence or build a specific commit, clone the repository and
install from your local copy:

```sh
git clone https://github.com/k-kinzal/evidence.git
cd evidence
cargo install --path crates/evidence-cli --locked
```

## Checking the Installation

Verify that `evidence` is on your `PATH`:

```sh
evidence --version
```

```text
evidence 0.1.0
```

Run `evidence --help` to list all built-in commands. Every subcommand also supports
`--help` (for example, `evidence update --help`).

## Installing Extensions

Extensions add subcommands to `evidence`. Whenever you run `evidence <name>` and `<name>`
isn't a built-in command, Evidence looks for an executable named `evidence-<name>` on your
`PATH` and runs it. Installing an extension is as simple as installing that binary:

| Extension | Adds | Install |
|---|---|---|
| `evidence-assess` | `evidence assess`: coverage reports and citation assessment | `cargo install --git https://github.com/k-kinzal/evidence --locked evidence-assess` |
| `evidence-wiki` | `evidence wiki`: a wiki server and static site for a project | `cargo install --git https://github.com/k-kinzal/evidence --locked evidence-wiki` |
| `evidence-daemon` | `evidence daemon`: serves a peer over TCP | `cargo install --git https://github.com/k-kinzal/evidence --locked evidence-daemon` |
| `evidence-reconcile` | `evidence reconcile` and `reconciled`: maintain registered working trees | `cargo install --git https://github.com/k-kinzal/evidence --locked evidence-reconcile` |
| `evidence-completions` | `evidence completions`: shell completion scripts | `cargo install --git https://github.com/k-kinzal/evidence --locked evidence-completions` |

From a local checkout, run `cargo install --path crates/<extension> --locked` instead
(`--path experimental/evidence-wiki` for the wiki).

To list every available command—including extensions discovered on your `PATH`—run:

```sh
evidence --list-cmds
```

## Shell Completion

Once `evidence-completions` is installed, you can set up tab completion for your shell.

**Bash**—add this line to `~/.bashrc`:

```sh
eval "$(evidence completions bash)"
```

**Zsh**—save the completion script as `_evidence` in a directory on your `fpath` (for
example, `~/.zsh/completions`):

```sh
mkdir -p ~/.zsh/completions
evidence completions zsh > ~/.zsh/completions/_evidence
```

Make sure `~/.zshrc` adds that directory to `fpath` before initializing completion:

```sh
fpath=(~/.zsh/completions $fpath)
autoload -U compinit && compinit
```

**Fish**—save the completion script to your Fish completions directory:

```sh
evidence completions fish > ~/.config/fish/completions/evidence.fish
```

Each completion script queries `evidence` dynamically for its current commands and options,
so completions stay up to date automatically when you upgrade Evidence or install new
extensions.

## Upgrading and Uninstalling

To upgrade, re-run the `cargo install` command with `--force` to rebuild and replace the
existing binary:

```sh
cargo install --git https://github.com/k-kinzal/evidence --locked --force evidence-cli
```

To uninstall Evidence, remove each package you installed:

```sh
cargo uninstall evidence-cli
```

Uninstalling the CLI leaves your projects untouched. All of your knowledge and history stay
safely stored in each project's `.evidence/` directory and evidence files.

## Next Steps

Head to [Getting Started](book/getting-started/index.md) for an overview of how Evidence
works, or jump straight into [Evidence Basics](book/basics/index.md) to create your first
project.
