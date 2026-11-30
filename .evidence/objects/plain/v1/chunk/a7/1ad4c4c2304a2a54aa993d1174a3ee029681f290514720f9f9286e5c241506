mod coverage;

use std::io::{self, Write as _};
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Result;
use clap::{Parser, Subcommand, value_parser};
use evidence::format::ObjectId;
use evidence::{Extension, Project};
use evidence_assess::{
    Assess, AssessReport, AssessRequest, AssessmentOutcome, AssessmentResult, Assessments, Provider,
};
use serde_json::json;

#[derive(Debug, Parser)]
#[command(
    version,
    about = "Measure Evidence coverage and assess citation support"
)]
struct Args {
    /// Directory in an Evidence project.
    #[arg(short = 'C', long, default_value = ".", global = true)]
    directory: PathBuf,
    /// Decision API to use (default: jev for new evaluations).
    #[arg(long, env = "ASSESS_PROVIDER", global = true)]
    provider: Option<Provider>,
    /// Full Decision API URL, including the operation path.
    #[arg(long, env = "ASSESS_ENDPOINT", global = true)]
    endpoint: Option<String>,
    /// Model ID or provider deployment name.
    #[arg(long, env = "ASSESS_MODEL", global = true)]
    model: Option<String>,
    /// Read the credential from this environment variable instead of the provider default.
    #[arg(long, env = "ASSESS_API_KEY_ENV", global = true)]
    api_key_env: Option<String>,
    /// Maximum number of independent requests in flight.
    #[arg(long, default_value_t = 4, value_parser = value_parser!(u16).range(1..=64), global = true)]
    jobs: u16,
    /// Deadline in seconds for each HTTP request.
    #[arg(long, default_value_t = 120, value_parser = value_parser!(u32).range(1..), global = true)]
    timeout: u32,
    /// Print the run ID and results as structured output.
    #[arg(long, env = "EVIDENCE_JSON", global = true)]
    json: bool,
    /// Allow confidential excerpts to be sent to an evaluator outside this machine.
    #[arg(long, global = true)]
    allow_confidential: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Report claim, usage, or requirement coverage.
    Coverage(coverage::CoverageArgs),
    /// Assess how well each claim is supported by its citations.
    CitationCorrectness {
        /// Evidence IDs or paths, optionally restricted to a claim with `#claim`.
        #[arg(required = true)]
        targets: Vec<String>,
        /// Maximum number of questions sharing the same citations in one request.
        #[arg(long, default_value_t = 16, value_parser = value_parser!(u16).range(1..=64))]
        questions_per_request: u16,
    },
    /// Read a pair's runs or one complete evaluation archive.
    Show {
        /// Evidence ID or path linked to the run.
        target: String,
        /// A run ID. Omit it to list the pair's runs.
        run: Option<ObjectId>,
    },
    /// Index legacy runs for retention and synchronization and seal confidential sidecars.
    MigrateSidecars,
    /// Resend the original requests for an entire recorded run.
    Replay {
        /// Any Evidence ID or path linked to that run.
        target: String,
        /// Run ID from the assessment record.
        run: ObjectId,
    },
}

fn main() -> ExitCode {
    match run(Args::parse()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            let _ = writeln!(io::stderr().lock(), "evidence-assess: {error:#}");
            ExitCode::from(2)
        }
    }
}

fn run(args: Args) -> Result<bool> {
    let request = match args.command {
        Command::Coverage(coverage) => {
            let project = Project::open(&args.directory)?;
            return Ok(self::coverage::run(&project, &coverage, args.json)? == 0);
        }
        Command::Show { target, run } => {
            let project = Project::open(&args.directory)?;
            let pair = project.find(&target)?;
            let assessments = Assessments::new(&project);
            let mut out = io::stdout().lock();
            if let Some(id) = run {
                serde_json::to_writer_pretty(&mut out, &assessments.archive(pair, id)?)?;
                writeln!(out)?;
            } else {
                let file = assessments.file(pair)?;
                if args.json {
                    serde_json::to_writer_pretty(&mut out, &file)?;
                    writeln!(out)?;
                } else if let Some(file) = file {
                    for run in file.runs {
                        writeln!(
                            out,
                            "{}  {}  {}  {}",
                            run.id, run.at, run.method.kind, run.method.evaluator
                        )?;
                    }
                } else {
                    writeln!(out, "No assessment runs for {}", pair.id)?;
                }
            }
            return Ok(true);
        }
        Command::CitationCorrectness {
            targets,
            questions_per_request,
        } => AssessRequest::CitationCorrectness {
            targets,
            questions_per_request,
        },
        Command::MigrateSidecars => AssessRequest::MigrateSidecars,
        Command::Replay { target, run } => AssessRequest::Replay { target, run },
    };
    let assess = Assess {
        provider: args.provider,
        endpoint: args.endpoint,
        model: args.model,
        api_key_env: args.api_key_env,
        jobs: args.jobs,
        timeout: args.timeout,
        allow_confidential: args.allow_confidential,
    };
    match assess.call(&args.directory, request)? {
        AssessReport::Migrated { sealed } => {
            let mut out = io::stdout().lock();
            if args.json {
                writeln!(out, "{}", json!({ "sealed": sealed }))?;
            } else {
                writeln!(out, "Sealed {sealed} legacy assessment runs")?;
            }
            Ok(true)
        }
        AssessReport::Evaluation { id, results } => {
            print_run(id, &results, args.json)?;
            Ok(results
                .iter()
                .all(|result| matches!(result.outcome, AssessmentOutcome::Assessed { .. })))
        }
    }
}

fn print_run(id: ObjectId, results: &[AssessmentResult], json_output: bool) -> Result<()> {
    let mut stdout = io::stdout().lock();
    if json_output {
        serde_json::to_writer_pretty(&mut stdout, &json!({ "id": id, "results": results }))?;
        writeln!(stdout)?;
        return Ok(());
    }
    writeln!(stdout, "Assessment {id}")?;
    for result in results {
        let answer = match &result.outcome {
            AssessmentOutcome::Assessed { value } => {
                let label = value["label"].as_str().unwrap_or("assessed");
                format!(
                    "{label}  P(supported)={}",
                    value["probabilities"]["supported"]
                )
            }
            AssessmentOutcome::Refused => "refused".into(),
            AssessmentOutcome::Failed { error } => format!("failed ({error})"),
        };
        writeln!(
            stdout,
            "{}#{}  {}",
            result.target.statement.evidence, result.target.claim, answer
        )?;
    }
    Ok(())
}

/// Prints a line to stdout (ignoring broken pipes).
#[macro_export]
macro_rules! say {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout().lock(), $($arg)*);
    }};
}

/// Prints a line to stderr.
#[macro_export]
macro_rules! warn_line {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr().lock(), $($arg)*);
    }};
}
