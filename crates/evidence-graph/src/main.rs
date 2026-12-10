//! Show the Evidence dependency graph or query it with GQL.

use std::io::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use evidence::Extension as _;
use evidence_graph::{Graph, GraphRequest, JSON_VERSION, render_query_text};
use serde_json::json;

#[derive(Debug, Parser)]
#[command(
    name = "evidence-graph",
    version,
    about = "Show the evidence graph or query it with GQL"
)]
struct Args {
    /// Working directory of the Evidence project.
    #[arg(short = 'C', long, default_value = ".")]
    directory: PathBuf,
    /// Emit JSON output.
    #[arg(long, env = "EVIDENCE_JSON")]
    json: bool,
    /// Optional GQL query to run against the graph.
    query: Option<String>,
}

fn run(args: &Args) -> anyhow::Result<()> {
    let report = Graph.call(
        &args.directory,
        GraphRequest {
            query: args.query.clone(),
        },
    )?;
    let mut stderr = std::io::stderr().lock();
    for warning in &report.warnings {
        writeln!(stderr, "warning: {warning}")?;
    }
    let mut stdout = std::io::stdout().lock();
    if args.json {
        let envelope = json!({
            "version": JSON_VERSION,
            "graph": report,
        });
        serde_json::to_writer_pretty(&mut stdout, &envelope)?;
        writeln!(stdout)?;
    } else {
        render_query_text(&report, args.query.as_deref(), &mut stdout)?;
    }
    Ok(())
}

fn main() -> ExitCode {
    let args = Args::parse();
    let json = args.json;
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            if json {
                let body = json!({
                    "version": JSON_VERSION,
                    "error": { "message": format!("{error:#}") },
                });
                let _ = writeln!(std::io::stderr().lock(), "{body}");
            } else {
                let _ = writeln!(std::io::stderr().lock(), "error: {error:#}");
            }
            ExitCode::from(2)
        }
    }
}
