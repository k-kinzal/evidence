//! Maintain registered Evidence working trees in the foreground.

use std::num::NonZeroU64;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::Result;
use clap::Parser;
use evidence_reconcile::{Reconcile, default_state_dir};

#[derive(Debug, Parser)]
#[command(version, about)]
struct Args {
    /// Shared state directory (defaults to the user's local state directory).
    #[arg(long, env = evidence_reconcile::STATE_DIR_ENV)]
    state_dir: Option<PathBuf>,
    /// Seconds between passes over each working tree.
    #[arg(long, default_value = "30")]
    interval: NonZeroU64,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let state = args.state_dir.map_or_else(default_state_dir, Ok)?;
    Reconcile::new(&state)?.serve(Duration::from_secs(args.interval.get()))
}
