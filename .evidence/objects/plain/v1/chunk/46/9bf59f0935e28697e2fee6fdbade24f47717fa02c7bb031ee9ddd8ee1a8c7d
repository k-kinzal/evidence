//! Citation assessment and replay through the Core extension interface.

mod adapter;
/// Configuration for assessment coverage policy.
pub mod coverage_config;
mod records;
/// Coverage of evidence ranges, citations, and requirements.
pub mod report;

pub use records::{
    AssessmentArchive, AssessmentFile, AssessmentMethod, AssessmentOutcome, AssessmentResult,
    AssessmentRun, Assessments,
};

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use clap::ValueEnum as _;
use evidence::format::ObjectId;
use evidence::{CapturedClaim, ClaimVersion, Extension, Project};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use adapter::Provider;
use adapter::{Adapter, Connection, Exchange};

const CITATION_CORRECTNESS: &str = "citation-correctness";

/// Configuration for the assessment extension. Credentials are read from the environment.
#[derive(Debug, Clone)]
pub struct Assess {
    /// Decision API for new assessments. Defaults to Jev.
    pub provider: Option<Provider>,
    /// Full Decision API URL including the operation path.
    pub endpoint: Option<String>,
    /// Model ID or provider deployment name.
    pub model: Option<String>,
    /// Alternate environment variable holding the credential.
    pub api_key_env: Option<String>,
    /// Number of independent requests in flight, from 1 to 64.
    pub jobs: u16,
    /// Deadline in seconds per HTTP request. Must be positive.
    pub timeout: u32,
    /// Allow confidential excerpts to be sent to a remote evaluator.
    pub allow_confidential: bool,
}

impl Default for Assess {
    fn default() -> Self {
        Self {
            provider: None,
            endpoint: None,
            model: None,
            api_key_env: None,
            jobs: 4,
            timeout: 120,
            allow_confidential: false,
        }
    }
}

/// An assessment operation on a project.
#[derive(Debug)]
pub enum AssessRequest {
    /// Evaluate captured claims against their citations.
    CitationCorrectness {
        /// Evidence IDs or paths, optionally narrowed with `#claim`.
        targets: Vec<String>,
        /// Number of questions sharing the same citations per request, from 1 to 64.
        questions_per_request: u16,
    },
    /// Seal legacy confidential runs referenced in assessment sidecars.
    MigrateSidecars,
    /// Resend the original requests for a recorded run.
    Replay {
        /// Evidence ID or path linked to the run.
        target: String,
        /// ID of the original run.
        run: ObjectId,
    },
}

/// A recorded assessment result or sidecar migration summary.
#[derive(Debug)]
pub enum AssessReport {
    /// An evaluation or replay was recorded, including any refusals or failures.
    Evaluation {
        /// ID of the new run.
        id: ObjectId,
        /// Result for each captured claim.
        results: Vec<AssessmentResult>,
    },
    /// Legacy assessment sidecars were migrated.
    Migrated {
        /// Number of runs sealed.
        sealed: usize,
    },
}

struct Plan {
    requests: Vec<Value>,
    bindings: Vec<Binding>,
    replay_of: Option<ObjectId>,
}

struct Binding {
    target: ClaimVersion,
    request: usize,
    question: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct RunExchange {
    assess_version: String,
    connection: Connection,
    requests: Vec<Exchange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    replay_of: Option<ObjectId>,
}

impl Assess {
    fn connection(&self) -> Result<Connection> {
        let provider = self.provider.unwrap_or(Provider::Jev);
        let endpoint = self
            .endpoint
            .clone()
            .or_else(|| provider.endpoint().map(str::to_owned))
            .context("this provider requires --endpoint")?;
        let model = if provider == Provider::Cloudflare {
            let model = endpoint
                .rsplit_once("/run/")
                .map(|(_, model)| model)
                .filter(|model| !model.is_empty())
                .context("the Workers AI endpoint must include /run/<model>")?;
            ensure!(
                self.model
                    .as_deref()
                    .is_none_or(|expected| expected == model),
                "--model does not match the Workers AI endpoint"
            );
            model.to_owned()
        } else {
            self.model
                .clone()
                .or_else(|| provider.model().map(str::to_owned))
                .context("this provider requires --model")?
        };
        Ok(Connection {
            provider,
            endpoint,
            model,
        })
    }

    fn adapter(&self, connection: Connection) -> Result<Adapter> {
        ensure!((1..=64).contains(&self.jobs), "jobs must be in 1..=64");
        ensure!(self.timeout > 0, "timeout must be positive");
        Adapter::connect(
            connection,
            self.api_key_env.as_deref(),
            Duration::from_secs(u64::from(self.timeout)),
        )
    }
}

impl Extension for Assess {
    type Request = AssessRequest;
    type Response = AssessReport;
    type Error = anyhow::Error;

    fn call(&self, directory: &Path, request: AssessRequest) -> Result<AssessReport> {
        let project = Project::open(directory)?;
        let (adapter, plan) = match &request {
            AssessRequest::CitationCorrectness {
                targets,
                questions_per_request,
            } => {
                ensure!(
                    !targets.is_empty(),
                    "at least one assessment target is required"
                );
                ensure!(
                    (1..=64).contains(questions_per_request),
                    "questions per request must be in 1..=64"
                );
                let adapter = self.adapter(self.connection()?)?;
                let targets = select(&project, targets)?;
                let captures = Assessments::new(&project).capture(&targets)?;
                let plan = prepare(&adapter, captures, usize::from(*questions_per_request));
                (adapter, plan)
            }
            AssessRequest::MigrateSidecars => {
                let sealed = Assessments::new(&project).migrate()?;
                return Ok(AssessReport::Migrated { sealed });
            }
            AssessRequest::Replay { target, run } => replay(self, &project, target, *run)?,
        };

        ensure!(
            self.allow_confidential
                || adapter.connection.is_loopback()
                || plan.bindings.iter().all(|binding| {
                    use evidence::format::SnapshotStorage;
                    std::iter::once(&binding.target.statement)
                        .chain(&binding.target.citations)
                        .all(|input| input.storage == Some(SnapshotStorage::Plain))
                }),
            "this evaluation would send confidential excerpts to {}; pass --allow-confidential to authorize it",
            adapter.connection.endpoint
        );
        let exchanges = send_requests(&adapter, &plan.requests, usize::from(self.jobs));
        let mut results = Vec::with_capacity(plan.bindings.len());
        for binding in plan.bindings {
            let exchange = exchanges
                .get(binding.request)
                .context("missing exchange for an assessment target")?;
            let outcome = adapter.outcome(exchange, &binding.question);
            results.push(AssessmentResult {
                target: binding.target,
                request: binding.request,
                question: binding.question,
                outcome,
            });
        }
        let exchange = RunExchange {
            assess_version: env!("CARGO_PKG_VERSION").into(),
            connection: adapter.connection,
            requests: exchanges,
            replay_of: plan.replay_of,
        };
        let method = AssessmentMethod {
            kind: CITATION_CORRECTNESS.into(),
            evaluator: exchange
                .connection
                .provider
                .to_possible_value()
                .context("unknown provider name")?
                .get_name()
                .to_owned(),
            model: Some(exchange.connection.model.clone()),
        };
        let exchange = serde_json::to_value(exchange)?;
        let id = match &request {
            AssessRequest::Replay { target, run } => Assessments::new(&project).record_replay(
                target,
                *run,
                method,
                exchange,
                results.clone(),
            )?,
            _ => Assessments::new(&project).record(method, exchange, results.clone())?,
        };
        Ok(AssessReport::Evaluation { id, results })
    }
}

fn select(project: &Project, targets: &[String]) -> Result<Vec<(String, String)>> {
    let mut claims = BTreeSet::new();
    for target in targets {
        if let Some((pair, claim)) = target.split_once('#') {
            let pair = project.find(pair)?;
            ensure!(
                pair.file.claim(claim).is_some(),
                "unknown claim {}#{claim}",
                pair.id
            );
            claims.insert((pair.id.clone(), claim.to_owned()));
        } else {
            for pair in project.select(std::slice::from_ref(target))? {
                claims.extend(
                    pair.file
                        .all_claims()
                        .into_iter()
                        .map(|(claim, _)| (pair.id.clone(), claim.id.clone())),
                );
            }
        }
    }
    ensure!(!claims.is_empty(), "the selected evidence has no claims");
    Ok(claims.into_iter().collect())
}

fn prepare(adapter: &Adapter, captures: Vec<CapturedClaim>, batch_size: usize) -> Plan {
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for capture in captures {
        groups
            .entry(capture.citations)
            .or_default()
            .push((capture.target, capture.statement));
    }
    let mut requests = Vec::new();
    let mut bindings = Vec::new();
    for (citations, group) in groups {
        for chunk in group.chunks(batch_size) {
            let request = requests.len();
            let statements: Vec<_> = chunk
                .iter()
                .map(|(_, statement)| statement.clone())
                .collect();
            requests.push(adapter.request(&citations, &statements));
            for (index, (target, _)) in chunk.iter().enumerate() {
                bindings.push(Binding {
                    target: target.clone(),
                    request,
                    question: format!("q{index}"),
                });
            }
        }
    }
    Plan {
        requests,
        bindings,
        replay_of: None,
    }
}

fn replay(args: &Assess, project: &Project, target: &str, id: ObjectId) -> Result<(Adapter, Plan)> {
    let old = Assessments::new(project).archive(project.find(target)?, id)?;
    ensure!(
        old.method.kind == CITATION_CORRECTNESS,
        "unsupported assessment kind {:?}",
        old.method.kind
    );
    let exchange: RunExchange = serde_json::from_value(old.exchange)
        .context("cannot read the original Decision API run")?;
    let connection = exchange.connection;
    ensure!(
        args.provider
            .is_none_or(|provider| provider == connection.provider),
        "--provider must match the recorded run"
    );
    ensure!(
        args.model
            .as_ref()
            .is_none_or(|model| *model == connection.model),
        "--model must match the recorded run"
    );
    // Replay data is project input. Credentials may only be used at the configured endpoint.
    ensure!(
        args.endpoint
            .as_deref()
            .or_else(|| connection.provider.endpoint())
            == Some(&connection.endpoint),
        "set --endpoint to the original endpoint ({}) to replay this run",
        connection.endpoint
    );
    let requests: Vec<_> = exchange
        .requests
        .into_iter()
        .map(|entry| entry.request)
        .collect();
    ensure!(
        !old.results.is_empty()
            && old
                .results
                .iter()
                .all(|result| result.request < requests.len()),
        "invalid request references in the original run"
    );
    let bindings = old
        .results
        .into_iter()
        .map(|result| Binding {
            target: result.target,
            request: result.request,
            question: result.question,
        })
        .collect();
    let plan = Plan {
        requests,
        bindings,
        replay_of: Some(id),
    };
    Ok((args.adapter(connection)?, plan))
}

fn send_requests(adapter: &Adapter, requests: &[Value], jobs: usize) -> Vec<Exchange> {
    let next = AtomicUsize::new(0);
    let mut indexed = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..jobs.min(requests.len()))
            .map(|_| {
                scope.spawn(|| {
                    let mut results = Vec::new();
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(request) = requests.get(index) else {
                            break;
                        };
                        results.push((index, adapter.send(request.clone())));
                    }
                    results
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| match worker.join() {
                Ok(values) => values,
                Err(panic) => std::panic::resume_unwind(panic),
            })
            .collect::<Vec<_>>()
    });
    indexed.sort_unstable_by_key(|(index, _)| *index);
    indexed.into_iter().map(|(_, exchange)| exchange).collect()
}
