//! Shell completion scripts as a Core extension.

use std::convert::Infallible;
use std::path::Path;

use clap::ValueEnum;
use evidence::Extension;

/// Shell for which a completion script is requested.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Shell {
    /// Bash.
    Bash,
    /// Zsh.
    Zsh,
    /// Fish.
    Fish,
}

/// Returns scripts that query the installed `evidence` CLI for completion candidates.
#[derive(Debug, Default)]
pub struct Completions;

impl Extension for Completions {
    type Request = Shell;
    type Response = &'static str;
    type Error = Infallible;

    fn call(&self, _directory: &Path, shell: Shell) -> Result<&'static str, Infallible> {
        Ok(match shell {
            Shell::Bash => include_str!("evidence.bash"),
            Shell::Zsh => include_str!("_evidence"),
            Shell::Fish => include_str!("evidence.fish"),
        })
    }
}
