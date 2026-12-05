use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use evidence::distributed::SyncOptions;
use evidence::format::{RunStatus, Severity};
use evidence::{ClaimHealth, Error, Health, Project, UpdateOptions};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::registry::Store;

/// Result of one controller pass over a working tree.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    /// The Core reports current knowledge.
    Current,
    /// Some evidence still needs attention.
    NeedsAttention,
    /// The project lock was held by another writer.
    Busy,
    /// Core could not complete the update, or reported a failed run or adoption.
    Failed,
}

impl Outcome {
    /// The outcome as shown by the control CLI.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Current => "current",
            Self::NeedsAttention => "needs-attention",
            Self::Busy => "busy",
            Self::Failed => "failed",
        }
    }
}

/// A pair that needs attention according to Core after an update.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding {
    /// Evidence ID.
    pub id: String,
    /// Core's pair health.
    pub health: String,
    /// Claim IDs whose citations need review.
    pub claims: Vec<String>,
    /// Schema diagnostics and failed production messages.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reasons: Vec<String>,
}

/// Local summary of an update attempt.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pass {
    /// Time when the pass finished.
    pub finished_at: Timestamp,
    /// Result of the pass.
    pub outcome: Outcome,
    /// Number of productions attempted.
    pub runs: usize,
    /// Number of failed productions.
    pub failed_runs: usize,
    /// Count of records received from peers.
    pub fetched: usize,
    /// Count of accepted snapshots materialized locally.
    pub restored: usize,
    /// Count of errors while loading definitions.
    pub definition_errors: usize,
    /// Pairs and citations still needing attention.
    pub findings: Vec<Finding>,
    /// Error of the update as a whole, if it stopped early.
    pub error: Option<String>,
}

impl Pass {
    fn error(outcome: Outcome, error: impl std::fmt::Display) -> Self {
        Self {
            finished_at: Timestamp::now(),
            outcome,
            runs: 0,
            failed_runs: 0,
            fetched: 0,
            restored: 0,
            definition_errors: 0,
            findings: Vec::new(),
            error: Some(error.to_string()),
        }
    }
}

fn reconcile(root: &Path, sync: bool) -> Pass {
    match update(root, sync) {
        Ok(pass) => pass,
        Err(error @ Error::Locked(_)) => Pass::error(Outcome::Busy, error),
        Err(error) => Pass::error(Outcome::Failed, error),
    }
}

fn update(root: &Path, sync: bool) -> evidence::Result<Pass> {
    let mut project = Project::open(root)?;
    if project.root() != root || project.is_bare() {
        return Err(Error::Invalid(format!(
            "{} no longer identifies the registered working tree",
            root.display()
        )));
    }
    let report = project.update_with_sync(
        &UpdateOptions::default(),
        &SyncOptions {
            offline: !sync,
            ..SyncOptions::default()
        },
    )?;
    let findings: BTreeMap<_, _> = project
        .statuses()
        .into_iter()
        .filter(|pair| pair.health != Health::Ok)
        .map(|pair| {
            let finding = Finding {
                id: pair.id.clone(),
                health: pair.health.as_str().to_owned(),
                claims: pair
                    .claims
                    .into_iter()
                    .filter(|claim| claim.health != ClaimHealth::Matched)
                    .map(|claim| claim.id)
                    .collect(),
                reasons: pair
                    .reasons
                    .into_iter()
                    .filter(|reason| reason.code == "run-failed")
                    .map(|reason| reason.message)
                    .collect(),
            };
            (pair.id, finding)
        })
        .collect();
    let definition_errors = project
        .problems()
        .iter()
        .filter(|problem| problem.severity == Severity::Error)
        .count();
    let outcome = if report.has_failures() {
        Outcome::Failed
    } else if definition_errors != 0 || !findings.is_empty() {
        Outcome::NeedsAttention
    } else {
        Outcome::Current
    };

    Ok(Pass {
        finished_at: Timestamp::now(),
        outcome,
        runs: report.runs.len(),
        failed_runs: report
            .runs
            .iter()
            .filter(|run| run.status == Some(RunStatus::Failed))
            .count(),
        fetched: report.fetched,
        restored: report.restored.len(),
        definition_errors,
        findings: findings.into_values().collect(),
        error: None,
    })
}

enum Job {
    Running {
        revision: u64,
        worker: JoinHandle<Pass>,
    },
    Idle {
        revision: u64,
        finished: Instant,
    },
}

const MAX_CONCURRENT_PASSES: usize = 8;

pub(crate) fn serve(store: &Store, interval: Duration) -> Result<()> {
    if interval.is_zero() {
        bail!("the reconcile interval must be positive");
    }
    let _lock = store
        .daemon_lock()?
        .context("reconciled is already running for this state directory")?;
    let mut jobs = BTreeMap::new();
    loop {
        finish_passes(store, &mut jobs)?;
        let active = jobs
            .values()
            .filter(|job| matches!(job, Job::Running { .. }))
            .count();
        let slots = MAX_CONCURRENT_PASSES.saturating_sub(active);
        let ready = store.edit(|registry| {
            jobs.retain(|path, job| match job {
                Job::Running { .. } => true,
                Job::Idle { revision, .. } => registry
                    .projects
                    .get(path)
                    .is_some_and(|entry| entry.revision == *revision),
            });
            let mut ready = Vec::new();
            for (path, entry) in &mut registry.projects {
                if ready.len() >= slots {
                    break;
                }
                let due = match jobs.get(path) {
                    Some(Job::Running { .. }) => false,
                    Some(Job::Idle { finished, .. }) => {
                        entry.queued || finished.elapsed() >= interval
                    }
                    None => true,
                };
                if due {
                    entry.queued = false;
                    entry.running = true;
                    ready.push((path.clone(), entry.revision, entry.sync));
                }
            }
            let changed = !ready.is_empty();
            Ok((ready, changed))
        })?;

        for (path, revision, sync) in ready {
            let root = path.clone();
            // Use a worker per active project so a slow command cannot delay other projects.
            match thread::Builder::new().spawn(move || reconcile(&root, sync)) {
                Ok(worker) => {
                    jobs.insert(path, Job::Running { revision, worker });
                }
                Err(error) => {
                    let pass = Pass::error(Outcome::Failed, format!("starting worker: {error}"));
                    jobs.insert(path.clone(), finish(store, &path, revision, pass)?);
                }
            }
        }
        let poll = poll_interval(interval);
        thread::sleep(poll);
    }
}

fn poll_interval(interval: Duration) -> Duration {
    #[cfg(debug_assertions)]
    if let Some(ms) = std::env::var("EVIDENCE_TEST_RECONCILE_POLL_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|&ms| ms > 0)
    {
        return interval.min(Duration::from_millis(ms));
    }
    interval.min(Duration::from_secs(1))
}

fn finish_passes(store: &Store, jobs: &mut BTreeMap<PathBuf, Job>) -> Result<()> {
    let finished: Vec<_> = jobs
        .iter()
        .filter(|(_, job)| matches!(job, Job::Running { worker, .. } if worker.is_finished()))
        .map(|(path, _)| path.clone())
        .collect();
    for path in finished {
        if let Some(Job::Running { revision, worker }) = jobs.remove(&path) {
            let pass = worker
                .join()
                .unwrap_or_else(|_| Pass::error(Outcome::Failed, "worker panicked"));
            jobs.insert(path.clone(), finish(store, &path, revision, pass)?);
        }
    }
    Ok(())
}

fn finish(store: &Store, path: &Path, revision: u64, pass: Pass) -> Result<Job> {
    store.edit(|registry| {
        let entry = registry
            .projects
            .get_mut(path)
            .filter(|entry| entry.revision == revision);
        if let Some(entry) = entry {
            entry.running = false;
            entry.last = Some(pass);
            return Ok(((), true));
        }
        Ok(((), false))
    })?;
    Ok(Job::Idle {
        revision,
        finished: Instant::now(),
    })
}
