//! Generates shell completion scripts that query the installed `evidence` binary.

use std::io::{self, Write as _};

use clap::Parser;
use evidence::Extension;
use evidence_completions::{Completions, Shell};

#[derive(Debug, Parser)]
#[command(version, about = "Generate dynamic shell completion for Evidence")]
struct Args {
    /// Shell to generate completion for.
    #[arg(value_enum)]
    shell: Shell,
}

fn main() -> io::Result<()> {
    let Ok(script) = Completions.call(std::path::Path::new("."), Args::parse().shell);
    io::stdout().lock().write_all(script.as_bytes())
}
