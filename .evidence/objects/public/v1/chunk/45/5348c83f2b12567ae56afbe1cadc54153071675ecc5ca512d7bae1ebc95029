//! Verification, coverage, Decision evaluation, and `.asse` evaluation report generation.

mod adapter;
mod line_coverage;
/// Assessment policy configuration (`[extensions.assess]` and `[meta.assess]`).
pub mod policy;
mod recording;
mod records;
/// Coverage of evidence ranges and inbound citations.
pub mod report;

pub use records::{
    ASSE_SCHEMA_URL, AssessmentFile, BroadFinding, CitedFragment, CoverageAssessment,
    DEFAULT_QUESTIONS_PER_REQUEST, DecisionAssessment, DecisionLabel, DecisionProbabilities,
    DecisionSet, DecisionStatus, EvaluatedEvidence, Provider, asse_schema,
};

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use evidence::format::{EvidenceEntry, ObjectId, RefVersion};
use evidence::state::SnapshotStorage;
use evidence::{Error, Extension, Inspection, Knowledge, Project};
use serde::Serialize;
use serde_json::Value;

use adapter::{Adapter, Connection, DecisionAnswer};
use policy::DecisionPolicy;

/// Built-in semantic evaluation kind for citation support.
pub const CITATION_CORRECTNESS: &str = "citation-correctness";

/// Caller overrides for the assessment extension. Credentials are read from the environment.
#[derive(Debug, Clone, Default)]
pub struct Assess {
    /// Decision API provider override.
    pub provider: Option<Provider>,
    /// Full Decision API URL override, including the operation path.
    pub endpoint: Option<String>,
    /// Model ID or provider deployment name override.
    pub model: Option<String>,
    /// Alternate environment variable holding the credential.
    pub api_key_env: Option<String>,
    /// Maximum number of concurrent HTTP requests (`1..=64`).
    pub jobs: Option<u16>,
    /// Per-request HTTP deadline in seconds (`>= 1`).
    pub timeout: Option<u32>,
    /// Allow confidential excerpts to be sent to a non-loopback evaluator.
    pub allow_confidential: bool,
}

/// An assessment operation on a project.
#[derive(Debug, Clone)]
pub enum AssessRequest {
    /// Verify targets according to policy and optionally emit `.asse` evaluation reports.
    Verify {
        /// Evidence IDs, paths, or directories (empty selects all knowledge in the project).
        targets: Vec<String>,
        /// Record a sidecar for each subject and retain the snapshots named in it.
        record: bool,
        /// Write `.asse` output to an explicit file (single target) or directory.
        output: Option<PathBuf>,
        /// Skip structural coverage evaluation.
        no_coverage: bool,
        /// Skip Decision semantic evaluation.
        no_decision: bool,
        /// Override minimum matched coverage percentage (`0..=100`).
        min_coverage: Option<f64>,
        /// Override minimum narrow matched coverage percentage (`0..=100`).
        narrow_min: Option<f64>,
        /// Fail verification when any broad selection exists.
        disallow_broad: bool,
        /// Override maximum entries sharing identical citations per request (`1..=64`).
        questions_per_request: Option<u16>,
    },
    /// Evaluate claims with direct citations through a Decision API without writing files.
    Decision {
        /// Evidence IDs, paths, or directories, optionally narrowed with `#<entry>`.
        targets: Vec<String>,
        /// Override maximum entries sharing identical citations per request (`1..=64`).
        questions_per_request: Option<u16>,
    },
    /// Compute subject claim coverage and inbound usage coverage for one target.
    Coverage {
        /// Evidence ID or path selecting one subject.
        target: String,
    },
    /// Read the recorded evaluation report for one subject, if present.
    ReadReport {
        /// Evidence ID or path selecting one subject.
        target: String,
    },
}

/// Verification and policy checks for one subject.
#[derive(Debug, Clone, Serialize)]
pub struct VerifiedKnowledge {
    /// Evidence ID of the verified knowledge.
    pub id: String,
    /// Project-relative subject path.
    pub subject: String,
    /// Sidecar path written when `--record` was set. See [`AssessmentFile::sidecar_path`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recorded: Option<PathBuf>,
    /// Explicit output `.asse` path written when `--output` was set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<PathBuf>,
    /// Whether this knowledge satisfied all active policy checks and had no refusals.
    pub passed: bool,
    /// Policy failure or refusal reasons when `!passed`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reasons: Vec<String>,
    /// Generated `.asse` evaluation report structure.
    pub report: AssessmentFile,
}

/// One claim evaluated by a standalone `decision` check.
#[derive(Debug, Clone, Serialize)]
pub struct DecisionResult {
    /// Evidence ID owning this entry.
    pub evidence_id: String,
    /// Decision API provider used.
    pub provider: Provider,
    /// Model identifier evaluated.
    pub model: String,
    /// The claim, its grounds, and the evaluator’s answer.
    #[serde(flatten)]
    pub entry: EvaluatedEvidence,
}

/// Result returned by [`Assess`].
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AssessReport {
    /// Verification results (and any written `.asse` paths).
    Verify {
        /// Whether all verified knowledge passed.
        passed: bool,
        /// Verification reports, one per piece of knowledge.
        knowledge: Vec<VerifiedKnowledge>,
    },
    /// Standalone Decision results (no `.asse` written).
    Decision {
        /// Whether every claim received a label allowed by its policy.
        passed: bool,
        /// Per-entry evaluation results.
        results: Vec<DecisionResult>,
    },
    /// Subject and inbound usage coverage reports for one subject.
    Coverage {
        /// Subject claim coverage report, or error message when not countable.
        subject: std::result::Result<Box<report::CoverageReport>, String>,
        /// Inbound usage coverage report, or error message when not countable.
        usage: std::result::Result<Box<report::UsageReport>, String>,
    },
    /// Recorded `.asse` evaluation report for one subject, if present.
    Report(Option<Box<AssessmentFile>>),
}

struct CapturedClaim {
    id: Option<String>,
    at: Option<evidence::format::Selector>,
    definition: ObjectId,
    statement_fragment: ObjectId,
    statement_text: String,
    grounds: Vec<CitedFragment>,
    citation_texts: Vec<String>,
    plain: bool,
}

/// All claims sent to one evaluator for one piece of knowledge, after preflight.
struct DecisionBatch {
    adapter: Adapter,
    questions_per_request: u16,
    jobs: usize,
    claims: Vec<CapturedClaim>,
}

impl DecisionBatch {
    fn evaluate(self, timestamp: jiff::Timestamp) -> Result<DecisionAssessment> {
        let evidence = evaluate_claims(
            &self.adapter,
            self.claims,
            self.questions_per_request,
            self.jobs,
        )?;
        let questions_per_request = (evidence.len() > 1
            && self.questions_per_request != DEFAULT_QUESTIONS_PER_REQUEST)
            .then_some(self.questions_per_request);
        Ok(DecisionAssessment {
            kind: CITATION_CORRECTNESS.into(),
            provider: self.adapter.connection.provider,
            model: self.adapter.connection.model,
            timestamp,
            questions_per_request,
            evidence,
        })
    }
}

impl Assess {
    fn prepare_decision(
        &self,
        inspect: &Inspection<'_>,
        knowledge: &Knowledge,
        claims: &[&EvidenceEntry],
        cfg: &DecisionPolicy,
        qpr_override: Option<u16>,
    ) -> Result<DecisionBatch> {
        let provider = self.provider.or(cfg.provider).unwrap_or(Provider::Jev);
        let endpoint = self
            .endpoint
            .clone()
            .or_else(|| cfg.endpoint.clone())
            .or_else(|| provider.endpoint().map(str::to_owned))
            .context("this provider requires --endpoint")?;
        let model_override = self.model.as_deref().or(cfg.model.as_deref());
        let model = if provider == Provider::Cloudflare {
            let model = endpoint
                .rsplit_once("/run/")
                .map(|(_, model)| model)
                .filter(|model| !model.is_empty())
                .context("the Workers AI endpoint must include /run/<model>")?;
            ensure!(
                model_override.is_none_or(|expected| expected == model),
                "--model does not match the Workers AI endpoint"
            );
            model.to_owned()
        } else {
            model_override
                .map(str::to_owned)
                .or_else(|| provider.model().map(str::to_owned))
                .context("this provider requires --model")?
        };
        let jobs = self.jobs.or(cfg.jobs).unwrap_or(4);
        ensure!((1..=64).contains(&jobs), "jobs must be in 1..=64");
        let timeout = self.timeout.or(cfg.timeout).unwrap_or(120);
        ensure!(timeout > 0, "timeout must be positive");
        let qpr = qpr_override
            .or(cfg.questions_per_request)
            .unwrap_or(DEFAULT_QUESTIONS_PER_REQUEST);
        ensure!(
            (1..=64).contains(&qpr),
            "questions per request must be in 1..=64"
        );
        let api_key_env = self.api_key_env.as_deref().or(cfg.api_key_env.as_deref());
        let adapter = Adapter::connect(
            Connection {
                provider,
                endpoint,
                model,
            },
            api_key_env,
            Duration::from_secs(u64::from(timeout)),
        )?;
        let claims = capture_claims(inspect, knowledge, claims)?;
        check_confidentiality(self.allow_confidential, &adapter, &claims)?;
        Ok(DecisionBatch {
            adapter,
            questions_per_request: qpr,
            jobs: usize::from(jobs),
            claims,
        })
    }
}

impl Extension for Assess {
    type Request = AssessRequest;
    type Response = AssessReport;
    type Error = anyhow::Error;

    fn call(&self, directory: &Path, request: AssessRequest) -> Result<AssessReport> {
        let project = Project::open(directory)?;
        match request {
            AssessRequest::Verify {
                targets,
                record,
                output,
                no_coverage,
                no_decision,
                min_coverage,
                narrow_min,
                disallow_broad,
                questions_per_request,
            } => self.run_verify(
                &project,
                VerifyParams {
                    targets: &targets,
                    record,
                    output: output.map(|path| directory.join(path)).as_deref(),
                    no_coverage,
                    no_decision,
                    min_coverage,
                    narrow_min,
                    disallow_broad,
                    questions_per_request,
                },
            ),
            AssessRequest::Decision {
                targets,
                questions_per_request,
            } => self.run_decision(&project, &targets, questions_per_request),
            AssessRequest::Coverage { target } => {
                let knowledge = project.find(&target)?;
                let coverage = report::Coverage::new(&project)?;
                let subject = coverage
                    .subject(knowledge)
                    .map(Box::new)
                    .map_err(|e| e.to_string());
                let usage = coverage
                    .usage(&[(knowledge, None)], None)?
                    .into_iter()
                    .next()
                    .context("no usage report")?
                    .1
                    .map(Box::new)
                    .map_err(|e| e.to_string());
                Ok(AssessReport::Coverage { subject, usage })
            }
            AssessRequest::ReadReport { target } => {
                let knowledge = project.find(&target)?;
                Ok(AssessReport::Report(
                    recording::Destinations::new(project.knowledge())
                        .sidecar(knowledge)?
                        .map(Box::new),
                ))
            }
        }
    }
}

#[derive(Clone, Copy)]
struct VerifyParams<'a> {
    targets: &'a [String],
    record: bool,
    output: Option<&'a Path>,
    no_coverage: bool,
    no_decision: bool,
    min_coverage: Option<f64>,
    narrow_min: Option<f64>,
    disallow_broad: bool,
    questions_per_request: Option<u16>,
}

impl VerifyParams<'_> {
    fn policy(
        &self,
        base: &policy::AssessPolicy,
        knowledge: &Knowledge,
    ) -> Result<policy::AssessPolicy> {
        let mut cfg = policy::load_for_knowledge(base, knowledge)?;
        cfg.coverage.min = self.min_coverage.or(cfg.coverage.min);
        cfg.coverage.narrow_min = self.narrow_min.or(cfg.coverage.narrow_min);
        if self.disallow_broad {
            cfg.coverage.allow_broad = Some(false);
        }
        Ok(cfg)
    }
}

/// All local observations and the questions still to be asked about one subject.
struct Verification<'a> {
    knowledge: &'a Knowledge,
    policy: policy::AssessPolicy,
    file: AssessmentFile,
    decision: Option<DecisionBatch>,
    recorded: Option<PathBuf>,
    output: Option<PathBuf>,
}

impl Verification<'_> {
    fn evaluate(mut self, now: jiff::Timestamp) -> Result<VerifiedKnowledge> {
        if let Some(batch) = self.decision {
            self.file.decision = DecisionSet(vec![batch.evaluate(now)?]);
        }
        self.file.validate()?;
        let reasons = self.policy.failures(&self.file);
        Ok(VerifiedKnowledge {
            id: self.knowledge.id.clone(),
            subject: self.knowledge.subject_rel.clone(),
            recorded: self.recorded,
            output: self.output,
            passed: reasons.is_empty(),
            reasons,
            report: self.file,
        })
    }
}

impl Assess {
    fn run_verify(&self, project: &Project, params: VerifyParams<'_>) -> Result<AssessReport> {
        for (flag, value) in [
            ("--min", params.min_coverage),
            ("--narrow-min", params.narrow_min),
        ] {
            ensure!(
                value.is_none_or(|n| (0.0..=100.0).contains(&n)),
                "{flag} must be between 0 and 100"
            );
        }
        let VerifyParams {
            targets,
            record,
            output,
            ..
        } = params;
        let base_cfg = policy::load_assess(project)?;
        let selected = match project.select(targets) {
            Err(Error::NotFound(target))
                if target.contains('#') && claim_target(project, &target).is_ok() =>
            {
                bail!(
                    "verify operates on whole subjects; use `evidence assess decision {target}` for a single entry"
                );
            }
            result => result?,
        };
        ensure!(!selected.is_empty(), "no evidence matched");
        let single_file = selected.len() == 1 && output.is_some_and(|out| !out.is_dir());
        if let Some(out) = output
            && !single_file
        {
            ensure!(
                !out.is_file(),
                "--output must name a directory when verifying multiple subjects"
            );
        }

        // Preflight all destinations, policies, excerpts and confidentiality checks
        // before contacting any evaluator.
        let mut prepared = Vec::with_capacity(selected.len());
        {
            let inspect = project.inspect();
            let mut paths = recording::Destinations::new(project.knowledge());
            for knowledge in selected {
                let sidecar = AssessmentFile::sidecar_path(knowledge);
                let recorded = record.then(|| sidecar.clone());
                let export = match output {
                    None => None,
                    Some(path) if single_file => Some(path.to_owned()),
                    Some(dir) => Some(dir.join(sidecar.strip_prefix(project.root())?)),
                };
                if record {
                    paths.check_owner(project, knowledge)?;
                    paths.sidecar(knowledge)?;
                }
                if let Some(path) = &export {
                    paths.export(path, knowledge)?;
                }
                let cfg = params.policy(&base_cfg, knowledge)?;
                let subject_ver = inspect.subject(&knowledge.id, RefVersion::Current)?;
                let snapshot = subject_ver.snapshot();
                let definition = knowledge.definition.definition_fingerprint();

                let coverage = if !params.no_coverage && cfg.coverage.enabled.unwrap_or(true) {
                    report::assessment(&inspect, knowledge, &cfg.coverage)?
                } else {
                    None
                };

                let mut claims = knowledge.definition.claims();
                claims.retain(|claim| cites_text(claim));
                let decision = if !params.no_decision
                    && cfg.decision.enabled.unwrap_or(true)
                    && !claims.is_empty()
                {
                    Some(self.prepare_decision(
                        &inspect,
                        knowledge,
                        &claims,
                        &cfg.decision,
                        params.questions_per_request,
                    )?)
                } else {
                    None
                };

                let file = AssessmentFile {
                    schema_url: ASSE_SCHEMA_URL.into(),
                    subject: knowledge
                        .definition_path()
                        .and_then(|_| knowledge.definition.subject.clone()),
                    snapshot,
                    definition,
                    unreliable: inspect
                        .unreliable(knowledge)
                        .into_iter()
                        .map(|entry| entry.entry)
                        .collect(),
                    coverage,
                    decision: DecisionSet::default(),
                };
                prepared.push(Verification {
                    knowledge,
                    policy: cfg,
                    file,
                    decision,
                    recorded,
                    output: export,
                });
            }
        }

        let now = project.timestamp();
        let mut evaluated = Vec::with_capacity(prepared.len());
        for plan in prepared {
            evaluated.push((plan.knowledge, plan.evaluate(now)?));
        }
        if record || output.is_some() {
            recording::issue(project.root(), &evaluated)?;
        }
        Ok(AssessReport::Verify {
            passed: evaluated.iter().all(|(_, verified)| verified.passed),
            knowledge: evaluated
                .into_iter()
                .map(|(_, verified)| verified)
                .collect(),
        })
    }

    fn run_decision(
        &self,
        project: &Project,
        targets: &[String],
        questions_per_request: Option<u16>,
    ) -> Result<AssessReport> {
        ensure!(
            !targets.is_empty(),
            "at least one assessment target is required"
        );
        let base_cfg = policy::load_assess(project)?;
        let selected = select_claims(project, targets)?;
        let inspect = project.inspect();

        let mut per_knowledge_plans = Vec::new();
        for (knowledge_id, entry_keys) in selected {
            let knowledge = project
                .get(&knowledge_id)
                .ok_or_else(|| Error::NotFound(knowledge_id.clone()))?;
            let cfg = policy::load_for_knowledge(&base_cfg, knowledge)?;
            let claims: Vec<_> = knowledge
                .definition
                .claims()
                .into_iter()
                .filter(|entry| entry_keys.contains(&entry.key()))
                .collect();
            let batch = self.prepare_decision(
                &inspect,
                knowledge,
                &claims,
                &cfg.decision,
                questions_per_request,
            )?;
            per_knowledge_plans.push((knowledge_id, cfg.decision, batch));
        }

        let mut all_passed = true;
        let mut results = Vec::new();
        for (knowledge_id, policy, batch) in per_knowledge_plans {
            let decision = batch.evaluate(project.timestamp())?;
            for entry in decision.evidence {
                all_passed &= policy.rejection(&entry).is_none();
                results.push(DecisionResult {
                    evidence_id: knowledge_id.clone(),
                    provider: decision.provider,
                    model: decision.model.clone(),
                    entry,
                });
            }
        }
        Ok(AssessReport::Decision {
            passed: all_passed,
            results,
        })
    }
}

/// A whole path wins over a fragment. Both paths and derived selector keys may contain
/// `#`. A fragment has to identify exactly one declared claim.
fn claim_target<'a>(
    project: &'a Project,
    target: &str,
) -> Result<(&'a Knowledge, &'a EvidenceEntry)> {
    let mut found = None;
    let mut known_subject = false;
    for (index, _) in target.rmatch_indices('#') {
        let key = &target[index + 1..];
        if key.is_empty() || index == 0 {
            continue;
        }
        let subjects = match project.select(&[target[..index].to_owned()]) {
            Ok(subjects) => subjects,
            Err(Error::NotFound(_)) => continue,
            Err(other) => return Err(other.into()),
        };
        known_subject = true;
        // As in pinning, a split is valid only when every selected subject has
        // the key. Only then does Decision require a single subject.
        let [subject] = subjects.as_slice() else {
            if subjects
                .iter()
                .all(|item| item.definition.claim(key).is_some())
            {
                bail!(
                    "claim `{target}` matches {} subjects. Name one ID",
                    subjects.len()
                );
            }
            continue;
        };
        let Some(claim) = subject.definition.claim(key) else {
            continue;
        };
        ensure!(
            found.is_none(),
            "ambiguous claim `{target}`; use an explicit claim ID"
        );
        found = Some((*subject, claim));
    }
    if let Some(pair) = found {
        return Ok(pair);
    }
    if known_subject {
        bail!("unknown claim {target}");
    }
    Err(Error::NotFound(target.to_owned()).into())
}

fn select_claims(
    project: &Project,
    targets: &[String],
) -> Result<BTreeMap<String, BTreeSet<String>>> {
    let mut selected: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut has_claims = false;
    for target in targets {
        match project.select(std::slice::from_ref(target)) {
            Ok(whole) => {
                for knowledge in whole {
                    for claim in knowledge.definition.claims() {
                        has_claims = true;
                        if cites_text(claim) {
                            selected
                                .entry(knowledge.id.clone())
                                .or_default()
                                .insert(claim.key());
                        }
                    }
                }
            }
            Err(Error::NotFound(_)) if target.contains('#') => {
                let (knowledge, claim) = claim_target(project, target)?;
                ensure!(cites_text(claim), "claim {target} cites no text to assess");
                has_claims = true;
                selected
                    .entry(knowledge.id.clone())
                    .or_default()
                    .insert(claim.key());
            }
            Err(error) => return Err(error.into()),
        }
    }
    ensure!(has_claims, "the selected evidence has no claims");
    ensure!(
        !selected.is_empty(),
        "the selected claims cite no text to assess"
    );
    Ok(selected)
}

fn capture_claims(
    inspect: &Inspection<'_>,
    knowledge: &Knowledge,
    entries: &[&EvidenceEntry],
) -> Result<Vec<CapturedClaim>> {
    let subject_ver = inspect.subject(&knowledge.id, RefVersion::Current)?;
    let subject_text = subject_ver
        .text(None)
        .map_err(|e| anyhow::anyhow!("{}: {e}", knowledge.id))?;
    let statement_plain = subject_ver.storage() == Some(SnapshotStorage::Plain);

    let mut out = Vec::with_capacity(entries.len());
    for entry in entries {
        let statement_text = match &entry.at {
            Some(sel) => sel
                .extract(&subject_text)
                .map_err(|e| anyhow::anyhow!("{}#{}: {e}", knowledge.id, entry.key()))?
                .to_owned(),
            None => subject_text.clone(),
        };
        let statement_fragment = ObjectId::of(statement_text.as_bytes());
        let definition = entry.definition_fingerprint();

        let refs = entry.from.refs();
        let mut grounds = Vec::with_capacity(refs.len());
        let mut citation_texts = Vec::with_capacity(refs.len());
        let mut citations_plain = true;
        for reference in refs {
            let resolved_target = knowledge
                .resolve_target(reference.target())
                .unwrap_or_else(|| reference.target())
                .to_owned();
            let cited_ver = inspect.subject(&resolved_target, reference.version())?;
            citations_plain &= cited_ver.storage() == Some(SnapshotStorage::Plain);
            let raw_text = cited_ver
                .text(reference.path())
                .map_err(|e| anyhow::anyhow!("{resolved_target}: {e}"))?;
            let excerpt = match reference.selector() {
                Some(sel) => sel
                    .extract(&raw_text)
                    .map_err(|e| anyhow::anyhow!("{resolved_target}: {e}"))?
                    .to_owned(),
                None => raw_text,
            };
            let fragment = ObjectId::of(excerpt.as_bytes());
            let mut pinned_ref = reference.clone();
            pinned_ref.revision = Some(cited_ver.snapshot());
            grounds.push(CitedFragment {
                reference: pinned_ref,
                fragment,
            });
            citation_texts.push(excerpt);
        }
        out.push(CapturedClaim {
            id: entry.id.clone(),
            at: entry.at.clone(),
            definition,
            statement_fragment,
            statement_text,
            grounds,
            citation_texts,
            plain: statement_plain && citations_plain,
        });
    }
    Ok(out)
}

/// Queries participate in freshness and coverage, but only direct citations supply text.
fn cites_text(claim: &EvidenceEntry) -> bool {
    !claim.from.refs().is_empty()
}

fn check_confidentiality(
    allow_confidential: bool,
    adapter: &Adapter,
    entries: &[CapturedClaim],
) -> Result<()> {
    ensure!(
        allow_confidential || adapter.connection.is_loopback() || entries.iter().all(|e| e.plain),
        "this evaluation would send confidential excerpts to {}; pass --allow-confidential to authorize it",
        adapter.connection.endpoint
    );
    Ok(())
}

fn evaluate_claims(
    adapter: &Adapter,
    mut claims: Vec<CapturedClaim>,
    batch_size: u16,
    jobs: usize,
) -> Result<Vec<EvaluatedEvidence>> {
    // Only the prompts are grouped. Keep claims, their fixed grounds and their
    // answers in declaration order, even if the HTTP requests finish out of order.
    let mut groups: BTreeMap<Vec<String>, Vec<usize>> = BTreeMap::new();
    for (index, claim) in claims.iter_mut().enumerate() {
        groups
            .entry(std::mem::take(&mut claim.citation_texts))
            .or_default()
            .push(index);
    }
    let mut requests = Vec::new();
    let mut questions = vec![(0, 0); claims.len()];
    for (citations, group) in groups {
        for chunk in group.chunks(usize::from(batch_size)) {
            let mut statements = Vec::with_capacity(chunk.len());
            for &index in chunk {
                questions[index] = (requests.len(), statements.len());
                statements.push(std::mem::take(&mut claims[index].statement_text));
            }
            requests.push(adapter.request(&citations, &statements));
        }
    }

    let responses = send_requests(adapter, &requests, jobs)?;
    claims
        .into_iter()
        .enumerate()
        .map(|(index, claim)| {
            let (request, question) = questions[index];
            let response = responses
                .get(request)
                .context("missing response for an evaluation request")?;
            let (status, label, probabilities, confidence) =
                match adapter.answer(response, &format!("q{question}"))? {
                    DecisionAnswer::Assessed {
                        label,
                        probabilities,
                        confidence,
                    } => (
                        DecisionStatus::Assessed,
                        Some(label),
                        Some(probabilities),
                        confidence,
                    ),
                    DecisionAnswer::Refused => (DecisionStatus::Refused, None, None, None),
                };
            Ok(EvaluatedEvidence {
                id: claim.id,
                at: claim.at,
                definition: claim.definition,
                fragment: claim.statement_fragment,
                status,
                label,
                confidence,
                probabilities,
                from: claim.grounds,
            })
        })
        .collect()
}

fn send_requests(adapter: &Adapter, requests: &[Value], jobs: usize) -> Result<Vec<Value>> {
    let next = AtomicUsize::new(0);
    let mut indexed = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..jobs.min(requests.len()))
            .map(|_| {
                scope.spawn(|| {
                    let mut out = Vec::new();
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(request) = requests.get(index) else {
                            break;
                        };
                        out.push((index, adapter.send(request)));
                    }
                    out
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
    indexed
        .into_iter()
        .map(|(_, response)| response)
        .collect::<Result<Vec<_>>>()
}
