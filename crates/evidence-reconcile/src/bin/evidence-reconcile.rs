//! Control registered projects maintained by reconciled.

use std::io::{self, Write as _};
use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};
use evidence::Extension as _;
use evidence_reconcile::{ProjectStatus, Reconcile, Request, Response, default_state_dir};

#[derive(Debug, Parser)]
#[command(version, about)]
struct Args {
    /// Shared state directory (defaults to the user's local state directory).
    #[arg(long, global = true, env = evidence_reconcile::STATE_DIR_ENV)]
    state_dir: Option<PathBuf>,
    /// Use this directory to resolve relative paths.
    #[arg(short = 'C', long, global = true, default_value = ".")]
    directory: PathBuf,
    /// Print the response as JSON.
    #[arg(long, global = true, env = "EVIDENCE_JSON")]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Register a working tree for continuous updates.
    Register {
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Allow updates to fetch and adopt records from configured peers.
        #[arg(long)]
        sync: bool,
    },
    /// Stop scheduling a working tree.
    Unregister {
        #[arg(default_value = ".")]
        path: PathBuf,
    },
    /// List working trees and show whether reconciled is running.
    List,
    /// Show the working tree's most recent update result.
    Status {
        #[arg(default_value = ".")]
        path: PathBuf,
    },
    /// Queue an immediate pass over the working tree.
    Trigger {
        #[arg(default_value = ".")]
        path: PathBuf,
    },
}

fn main() -> Result<()> {
    let args = Args::parse();
    let state = args.state_dir.map_or_else(default_state_dir, Ok)?;
    let control = Reconcile::new(&state)?;
    let request = match args.command {
        Command::Register { path, sync } => Request::Register { path, sync },
        Command::Unregister { path } => Request::Unregister(path),
        Command::List => Request::List,
        Command::Status { path } => Request::Status(path),
        Command::Trigger { path } => Request::Trigger(path),
    };
    let response = control.call(&args.directory, request)?;
    let mut out = io::stdout().lock();
    if args.json {
        serde_json::to_writer_pretty(&mut out, &response)?;
        writeln!(out)?;
    } else {
        match response {
            Response::Project(project) => write_project(&mut out, &project, true)?,
            Response::List { running, projects } => {
                writeln!(
                    out,
                    "reconciled {}",
                    if running { "running" } else { "stopped" }
                )?;
                for project in projects {
                    write_project(&mut out, &project, false)?;
                }
            }
            Response::Unregistered { removed } => {
                writeln!(out, "Unregistered {}", removed.display())?;
            }
        }
    }
    Ok(())
}

fn write_project(
    out: &mut impl io::Write,
    project: &ProjectStatus,
    detailed: bool,
) -> io::Result<()> {
    let status = if project.running {
        "running"
    } else if project.queued {
        "queued"
    } else {
        project
            .last
            .as_ref()
            .map_or("pending", |pass| pass.outcome.as_str())
    };
    writeln!(
        out,
        "{}  {}  {}",
        project.path.display(),
        status,
        if project.sync { "peer sync" } else { "local" }
    )?;
    if let Some(pass) = project.last.as_ref().filter(|_| detailed) {
        writeln!(out, "  {} at {}", pass.outcome.as_str(), pass.finished_at)?;
        writeln!(
            out,
            "  {} run(s), {} failed, {} fetched, {} restored, {} definition error(s)",
            pass.runs, pass.failed_runs, pass.fetched, pass.restored, pass.definition_errors
        )?;
        if let Some(error) = &pass.error {
            writeln!(out, "  {error}")?;
        }
        for finding in &pass.findings {
            writeln!(out, "  {}  {}", finding.health, finding.id)?;
            for reason in &finding.reasons {
                writeln!(out, "    {reason}")?;
            }
            if !finding.claims.is_empty() {
                writeln!(
                    out,
                    "    Claims to review in {}: {}",
                    finding.id,
                    finding.claims.join(", ")
                )?;
            }
        }
    }
    Ok(())
}
