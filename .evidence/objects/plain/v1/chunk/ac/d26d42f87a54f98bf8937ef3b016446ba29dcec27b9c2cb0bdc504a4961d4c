use std::io::{self, Write as _};
use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand, ValueEnum};
use evidence::Extension as _;
use evidence_knownledge::{Generator, Knownledge, Read, Request};
use jiff::civil::Date;

#[derive(Debug, Parser)]
#[command(version, about)]
struct Args {
    /// Directory anywhere inside the Evidence project.
    #[arg(short = 'C', long, global = true, default_value = ".")]
    directory: PathBuf,
    /// Emit JSON (the default, also accepted by the Evidence process adapter).
    #[arg(long, global = true, env = "EVIDENCE_JSON")]
    json: bool,
    /// Include graph content restricted to the local project.
    #[arg(long, global = true)]
    local: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Schema {
    Graph,
    Ontology,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Print a JSON Schema for use in an Evidence definition.
    Schema { kind: Schema },
    /// Validate the candidate graph supplied to an Evidence verification action.
    Verify { path: PathBuf },
    /// Run a model and emit a graph and claims into Evidence's staging area.
    Generate(Generator),
    /// Read the graph's vocabulary and its evidence.
    Ontology { graph: String },
    /// Check links and citation coverage, and report Evidence health.
    Check { graph: String },
    /// Read the immutable versions of the graph.
    History {
        graph: String,
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
    /// Search graph entities by ID, label, alias or definition.
    Search {
        graph: String,
        topic: String,
        #[arg(long)]
        as_of: Option<Date>,
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
    /// Read the neighborhood of a topic with source citations and decision dates.
    Context {
        graph: String,
        topic: String,
        #[arg(long)]
        as_of: Option<Date>,
        #[arg(long, default_value_t = 1)]
        depth: usize,
        #[arg(long, default_value_t = 25)]
        limit: usize,
    },
}

fn today() -> Date {
    jiff::Timestamp::now()
        .to_zoned_datetime(jiff::tz::TimeZone::UTC)
        .date()
}

fn main() -> Result<()> {
    let args = Args::parse();
    let (graph, read) = match args.command {
        Command::Schema { kind } => {
            return match kind {
                Schema::Graph => emit(&evidence_knownledge::graph_schema()),
                Schema::Ontology => emit(&evidence_knownledge::ontology_schema()),
            };
        }
        Command::Verify { path } => return evidence_knownledge::verify(&args.directory.join(path)),
        Command::Generate(mut generator) => {
            generator.context = args.directory.join(generator.context);
            return evidence_knownledge::generate(&generator);
        }
        Command::Ontology { graph } => (graph, Read::Ontology),
        Command::Check { graph } => (graph, Read::Check),
        Command::History { graph, limit } => (graph, Read::History { limit }),
        Command::Search {
            graph,
            topic,
            as_of,
            limit,
        } => (
            graph,
            Read::Search {
                topic,
                as_of: as_of.unwrap_or_else(today),
                limit,
            },
        ),
        Command::Context {
            graph,
            topic,
            as_of,
            depth,
            limit,
        } => (
            graph,
            Read::Context {
                topic,
                as_of: as_of.unwrap_or_else(today),
                depth,
                limit,
            },
        ),
    };
    emit(&Knownledge.call(
        &args.directory,
        Request {
            graph,
            read,
            local: args.local,
        },
    )?)
}

fn emit(value: &impl serde::Serialize) -> Result<()> {
    let mut out = io::stdout().lock();
    serde_json::to_writer_pretty(&mut out, value)?;
    writeln!(out)?;
    Ok(())
}
