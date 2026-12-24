mod coverage;

use std::io::{self, Write as _};
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Result;
use clap::{Parser, Subcommand, value_parser};
use evidence::{Extension, Project};
use evidence_assess::{
    Assess, AssessReport, AssessRequest, DecisionResult, DecisionStatus, EvaluatedEvidence,
    Provider, VerifiedKnowledge,
};

#[derive(Debug, Parser)]
#[command(
    version,
    about = "Verify Evidence coverage and citation support and issue .asse evaluation reports"
)]
struct Args {
    /// Directory in an Evidence project.
    #[arg(short = 'C', long, default_value = ".", global = true)]
    directory: PathBuf,
    /// Decision API provider override (defaults to `[extensions.assess.decision]` or `jev`).
    #[arg(long, env = "ASSESS_PROVIDER", global = true)]
    provider: Option<Provider>,
    /// Full Decision API URL override, including the operation path.
    #[arg(long, env = "ASSESS_ENDPOINT", global = true)]
    endpoint: Option<String>,
    /// Model ID or provider deployment name override.
    #[arg(long, env = "ASSESS_MODEL", global = true)]
    model: Option<String>,
    /// Read the credential from this environment variable instead of the provider default.
    #[arg(long, env = "ASSESS_API_KEY_ENV", global = true)]
    api_key_env: Option<String>,
    /// Maximum number of concurrent HTTP requests in flight.
    #[arg(long, value_parser = value_parser!(u16).range(1..=64), global = true)]
    jobs: Option<u16>,
    /// Per-request HTTP deadline in seconds.
    #[arg(long, value_parser = value_parser!(u32).range(1..), global = true)]
    timeout: Option<u32>,
    /// Print structured JSON output.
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
    /// Verify targets according to policy and optionally issue `.asse` evaluation reports.
    Verify {
        /// Evidence IDs, paths, or directories (omit to verify all knowledge in the project).
        targets: Vec<String>,
        /// Record one `.asse` sidecar per subject and retain its named snapshots.
        #[arg(long)]
        record: bool,
        /// Write `.asse` output to a file (single target) or directory.
        #[arg(short = 'o', long, value_name = "PATH")]
        output: Option<PathBuf>,
        /// Skip structural coverage evaluation.
        #[arg(long)]
        no_coverage: bool,
        /// Skip Decision semantic evaluation.
        #[arg(long)]
        no_decision: bool,
        /// Fail if matched coverage is below this percentage (`0..=100`).
        #[arg(long, value_name = "PERCENT")]
        min: Option<f64>,
        /// Fail if narrow matched coverage is below this percentage (`0..=100`).
        #[arg(long, value_name = "PERCENT")]
        narrow_min: Option<f64>,
        /// Fail if any broad selection exists.
        #[arg(long)]
        disallow_broad: bool,
        /// Maximum entries sharing identical citations grouped in one request (`1..=64`).
        #[arg(long, value_parser = value_parser!(u16).range(1..=64))]
        questions_per_request: Option<u16>,
    },
    /// Report subject, usage, or broad-range coverage without writing `.asse` files.
    Coverage(coverage::CoverageArgs),
    /// Evaluate claims with direct citations without writing `.asse` files.
    Decision {
        /// Evidence IDs, paths, or directories, optionally narrowed to `#<entry>`.
        #[arg(required = true)]
        targets: Vec<String>,
        /// Maximum entries sharing identical citations grouped in one request (`1..=64`).
        #[arg(long, value_parser = value_parser!(u16).range(1..=64))]
        questions_per_request: Option<u16>,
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
        Command::Verify {
            targets,
            record,
            output,
            no_coverage,
            no_decision,
            min,
            narrow_min,
            disallow_broad,
            questions_per_request,
        } => AssessRequest::Verify {
            targets,
            record,
            output,
            no_coverage,
            no_decision,
            min_coverage: min,
            narrow_min,
            disallow_broad,
            questions_per_request,
        },
        Command::Decision {
            targets,
            questions_per_request,
        } => AssessRequest::Decision {
            targets,
            questions_per_request,
        },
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
    let report = assess.call(&args.directory, request)?;
    match &report {
        AssessReport::Verify { passed, knowledge } => {
            print_verify(&report, knowledge, args.json)?;
            Ok(*passed)
        }
        AssessReport::Decision { passed, results } => {
            print_decision(&report, results, args.json)?;
            Ok(*passed)
        }
        AssessReport::Coverage { .. } | AssessReport::Report(_) => {
            let mut stdout = io::stdout().lock();
            serde_json::to_writer_pretty(&mut stdout, &report)?;
            writeln!(stdout)?;
            Ok(true)
        }
    }
}

fn print_verify(
    report: &AssessReport,
    knowledge: &[VerifiedKnowledge],
    json_output: bool,
) -> Result<()> {
    let mut stdout = io::stdout().lock();
    if json_output {
        serde_json::to_writer_pretty(&mut stdout, report)?;
        writeln!(stdout)?;
        return Ok(());
    }
    for knowledge in knowledge {
        let unchecked = !knowledge.report.has_observations();
        let status = if unchecked {
            "skip"
        } else if knowledge.passed {
            "ok"
        } else {
            "fail"
        };
        let cov_summary = knowledge.report.coverage.as_ref().map_or_else(
            || {
                if unchecked {
                    "no checks performed"
                } else {
                    "coverage n/a"
                }
                .into()
            },
            |c| {
                format!(
                    "backed {:.1}% (narrow {:.1}%, broad {})",
                    c.ratio() * 100.0,
                    c.narrow_ratio() * 100.0,
                    c.broad.len()
                )
            },
        );
        writeln!(stdout, "{status:<4}  {}  {cov_summary}", knowledge.id)?;
        if !knowledge.report.unreliable.is_empty() {
            writeln!(
                stdout,
                "      unreliable {}",
                knowledge.report.unreliable.join(", ")
            )?;
        }
        for dec in &knowledge.report.decision {
            for entry in &dec.evidence {
                let verdict = answer_text(entry);
                writeln!(stdout, "      {}#{}  {verdict}", knowledge.id, entry.key())?;
            }
        }
        if let Some(path) = &knowledge.recorded {
            writeln!(stdout, "      recorded {}", path.display())?;
        }
        if let Some(path) = &knowledge.output {
            writeln!(stdout, "      wrote {}", path.display())?;
        }
        for reason in &knowledge.reasons {
            writeln!(stdout, "      reason: {reason}")?;
        }
    }
    Ok(())
}

fn answer_text(claim: &EvaluatedEvidence) -> String {
    match (claim.status, claim.label, claim.probabilities) {
        (DecisionStatus::Assessed, Some(label), Some(probs)) => {
            format!("{label}  P(supported)={}", probs.supported)
        }
        _ => "refused".into(),
    }
}

fn print_decision(
    report: &AssessReport,
    results: &[DecisionResult],
    json_output: bool,
) -> Result<()> {
    let mut stdout = io::stdout().lock();
    if json_output {
        serde_json::to_writer_pretty(&mut stdout, report)?;
        writeln!(stdout)?;
        return Ok(());
    }
    for res in results {
        let answer = answer_text(&res.entry);
        writeln!(stdout, "{}#{}  {answer}", res.evidence_id, res.entry.key())?;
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
