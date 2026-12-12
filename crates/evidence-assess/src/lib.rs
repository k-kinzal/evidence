//! Verification, coverage, Decision evaluation, and `.asse` evaluation report generation.

mod adapter;
mod line_coverage;
/// Assessment policy configuration (`[extensions.assess]` and `[meta.assess]`).
pub mod policy;
mod records;
/// Coverage of evidence ranges and inbound citations.
pub mod report;

pub use adapter::Provider;
pub use records::{
    ASSE_SCHEMA_URL, AssessmentFile, BroadFinding, CitedFragment, CoverageAssessment,
    DEFAULT_QUESTIONS_PER_REQUEST, DecisionAssessment, DecisionLabel, DecisionProbabilities,
    DecisionSet, DecisionStatus, EvaluatedEvidence, asse_schema,
};

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use evidence::format::{EvidenceEntry, ObjectId, RefVersion};
use evidence::state::SnapshotStorage;
use evidence::{Error, Extension, Inspection, Knowledge, Project, SnapshotRef};
use serde::Serialize;
use serde_json::Value;

use adapter::{Adapter, Connection, DecisionAnswer};
use policy::{AssessPolicy, CoveragePolicy, DecisionPolicy};
use report::LineStatus;

/// Built-in semantic evaluation kind for citation support.
pub const CITATION_CORRECTNESS: &str = "citation-correctness";
const NAMESPACE: &str = "assess";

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
        /// Write `<subject>.asse` sidecars in the project and retain evaluated snapshots.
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
    /// Evaluate selected manual citations with a Decision API without writing `.asse` files.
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
    /// Read the recorded `<subject>.asse` evaluation report for one target, if present.
    ReadReport {
        /// Evidence ID or path selecting one subject.
        target: String,
    },
}

/// Verification outcome and generated evaluation report for one subject.
#[derive(Debug, Clone, Serialize)]
pub struct VerifiedKnowledge {
    /// Evidence ID of the verified knowledge.
    pub id: String,
    /// Project-relative subject path.
    pub subject: String,
    /// Sidecar `<subject>.asse` path written when `--record` was set.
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

/// Outcome of a standalone `decision` check on one manual citation entry.
#[derive(Debug, Clone, Serialize)]
pub struct DecisionResult {
    /// Evidence ID owning this entry.
    pub evidence_id: String,
    /// Decision API provider used.
    pub provider: Provider,
    /// Model identifier evaluated.
    pub model: String,
    /// Evaluated entry target, grounds, and outcome.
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
        /// Whether every evaluated entry was assessed without refusal.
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

struct CapturedEntry {
    id: Option<String>,
    at: Option<evidence::format::Selector>,
    definition: ObjectId,
    statement_fragment: ObjectId,
    statement_text: String,
    statement_plain: bool,
    grounds: Vec<CitedFragment>,
    citation_texts: Vec<String>,
    citations_plain: bool,
    cited_refs: Vec<(
        String,
        RefVersion,
        Option<String>,
        Option<evidence::format::Selector>,
    )>,
}

impl Assess {
    fn resolve_decision(
        &self,
        cfg: &DecisionPolicy,
        qpr_override: Option<u16>,
    ) -> Result<(Adapter, u16, usize)> {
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
        Ok((adapter, qpr, usize::from(jobs)))
    }
}

impl Extension for Assess {
    type Request = AssessRequest;
    type Response = AssessReport;
    type Error = anyhow::Error;

    fn call(&self, directory: &Path, request: AssessRequest) -> Result<AssessReport> {
        let mut project = Project::open(directory)?;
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
                &mut project,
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
                let subject = report::coverage(&project, knowledge)
                    .map(Box::new)
                    .map_err(|e| e.to_string());
                let usage = report::usage(&project, &[(knowledge, None)], None)?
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
                    AssessmentFile::read_knowledge(knowledge)?.map(Box::new),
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

impl Assess {
    fn run_verify(&self, project: &mut Project, params: VerifyParams<'_>) -> Result<AssessReport> {
        let VerifyParams {
            targets,
            record,
            output,
            no_coverage,
            no_decision,
            min_coverage,
            narrow_min,
            disallow_broad,
            questions_per_request,
        } = params;
        for target in targets {
            ensure!(
                !target.contains('#') || project.select(std::slice::from_ref(target)).is_ok(),
                "verify operates on whole subjects; use `evidence assess decision {target}` for a single entry"
            );
        }
        if let Some(m) = min_coverage {
            ensure!(
                (0.0..=100.0).contains(&m),
                "--min must be between 0 and 100"
            );
        }
        if let Some(m) = narrow_min {
            ensure!(
                (0.0..=100.0).contains(&m),
                "--narrow-min must be between 0 and 100"
            );
        }

        let base_cfg = policy::load_assess(project)?;
        let selected_ids: Vec<String> = project
            .select(targets)?
            .into_iter()
            .map(|p| p.id.clone())
            .collect();
        ensure!(!selected_ids.is_empty(), "no evidence matched");
        if let Some(out) = output
            && selected_ids.len() > 1
        {
            ensure!(
                !out.is_file(),
                "--output must name a directory when verifying multiple subjects"
            );
        }

        // Phase 1: Validate all per-knowledge policies, adapters, excerpts, and confidentiality guards
        // BEFORE sending any network request.
        let mut prepared = Vec::with_capacity(selected_ids.len());
        {
            let inspect = project.inspect();
            for knowledge_id in &selected_ids {
                let knowledge = project
                    .get(knowledge_id)
                    .ok_or_else(|| Error::NotFound(knowledge_id.clone()))?;
                let mut cfg = policy::load_for_knowledge(&base_cfg, knowledge)?;
                if no_coverage {
                    cfg.coverage.enabled = Some(false);
                }
                if no_decision {
                    cfg.decision.enabled = Some(false);
                }
                if min_coverage.is_some() {
                    cfg.coverage.min = min_coverage;
                }
                if narrow_min.is_some() {
                    cfg.coverage.narrow_min = narrow_min;
                }
                if disallow_broad {
                    cfg.coverage.allow_broad = Some(false);
                }

                let subject_ver = inspect.subject(&knowledge.id, RefVersion::Current)?;
                let snapshot = subject_ver.snapshot();
                let definition = knowledge.definition.definition_fingerprint();

                let coverage = if cfg.coverage.enabled.unwrap_or(true) {
                    compute_coverage_assessment(project, &inspect, knowledge, &cfg.coverage)?
                } else {
                    None
                };

                let citations = assessable(knowledge);
                let decision_plan = if cfg.decision.enabled.unwrap_or(true) && !citations.is_empty()
                {
                    let (adapter, qpr, jobs) =
                        self.resolve_decision(&cfg.decision, questions_per_request)?;
                    let entries = capture_entries(&inspect, knowledge, &citations)?;
                    check_confidentiality(self.allow_confidential, &adapter, &entries)?;
                    Some((adapter, qpr, jobs, entries))
                } else {
                    None
                };

                prepared.push((
                    knowledge.clone(),
                    cfg,
                    snapshot,
                    definition,
                    coverage,
                    decision_plan,
                ));
            }
        }

        // Phase 2: Execute Decision API evaluations per piece of knowledge (never batching across them).
        let now = project.timestamp();
        let mut evaluated = Vec::with_capacity(prepared.len());
        for (knowledge, cfg, snapshot, definition, coverage, decision_plan) in prepared {
            let (decision_set, captured_refs) = if let Some((adapter, qpr, jobs, entries)) =
                decision_plan
            {
                let refs: Vec<_> = entries
                    .iter()
                    .flat_map(|e| e.cited_refs.iter().cloned())
                    .collect();
                let evaluated_entries = evaluate_knowledge_entries(&adapter, entries, qpr, jobs)?;
                let effective_qpr = (evaluated_entries.len() > 1
                    && qpr != DEFAULT_QUESTIONS_PER_REQUEST)
                    .then_some(qpr);
                let dec = DecisionAssessment {
                    kind: CITATION_CORRECTNESS.into(),
                    provider: adapter.connection.provider,
                    model: adapter.connection.model,
                    timestamp: now,
                    questions_per_request: effective_qpr,
                    evidence: evaluated_entries,
                };
                (DecisionSet(vec![dec]), refs)
            } else {
                (DecisionSet::default(), Vec::new())
            };

            let file = AssessmentFile {
                schema_url: ASSE_SCHEMA_URL.into(),
                subject: knowledge.definition.subject.clone(),
                snapshot,
                definition,
                coverage,
                decision: decision_set,
            };
            let toml_text = file.to_toml()?;
            let reasons = policy_failures(&cfg, &file);
            evaluated.push((knowledge, file, toml_text, reasons, captured_refs));
        }

        // Phase 3: Write sidecar `<subject>.asse` (when `--record`) and/or `--output <PATH>`.
        let mut recorded_paths: BTreeMap<String, PathBuf> = BTreeMap::new();
        if record {
            project.record(|tx| {
                for (knowledge, file, toml_text, _, captured_refs) in &evaluated {
                    let current = tx
                        .get(&knowledge.id)
                        .ok_or_else(|| Error::NotFound(knowledge.id.clone()))?;
                    if current.definition.definition_fingerprint() != file.definition {
                        return Err(Error::Conflict(format!(
                            "{}: evidence definition changed during verification",
                            knowledge.id
                        )));
                    }
                    let subject_ref = tx.freeze_subject(&knowledge.id)?;
                    if subject_ref.snapshot != file.snapshot {
                        return Err(Error::Conflict(format!(
                            "{}: subject changed during verification",
                            knowledge.id
                        )));
                    }
                    let mut retained: Vec<SnapshotRef> = vec![subject_ref];
                    for (target, version, path, selector) in captured_refs {
                        let (span, _) =
                            tx.select_span(target, *version, path.as_deref(), selector.as_ref())?;
                        retained.push(span.version());
                    }
                    // Also retain any snapshots cited by broad-range findings when decision was off.
                    if let Some(cov) = &file.coverage {
                        for finding in &cov.broad {
                            if let Some(reference) = &finding.from
                                && let Some(rev) = reference.revision()
                            {
                                let target = current
                                    .resolve_target(reference.target())
                                    .unwrap_or_else(|| reference.target());
                                let select = |version| {
                                    tx.select_span(
                                        target,
                                        version,
                                        reference.path(),
                                        reference.selector(),
                                    )
                                };
                                let (span, _) =
                                    select(RefVersion::Revision(rev)).or_else(|error| {
                                        let current = select(RefVersion::Current)?;
                                        if current.0.snapshot == rev {
                                            Ok(current)
                                        } else {
                                            Err(error)
                                        }
                                    })?;
                                retained.push(span.version());
                            }
                        }
                    }
                    let sidecar = AssessmentFile::sidecar_path(current);
                    tx.retain_snapshots(NAMESPACE, &knowledge.id, retained)?;
                    tx.stage_file(&sidecar, toml_text.as_bytes().to_vec())?;
                    recorded_paths.insert(knowledge.id.clone(), sidecar);
                }
                Ok(())
            })?;
        }

        let mut output_paths: BTreeMap<String, PathBuf> = BTreeMap::new();
        if let Some(out) = output {
            let single_file = evaluated.len() == 1 && !out.is_dir();
            for (knowledge, report, _, _, _) in &evaluated {
                let dest = if single_file {
                    out.to_path_buf()
                } else {
                    let rel_asse = Path::new(&knowledge.evid_rel).with_extension("asse");
                    out.join(rel_asse)
                };
                let mut exported = report.clone();
                let absolute = std::path::absolute(&dest)?;
                let parent = absolute.parent().context("missing assessment directory")?;
                std::fs::create_dir_all(parent)?;
                let parent = parent.canonicalize()?;
                let subject = &knowledge.subject_path;
                exported.subject = if parent
                    .join(absolute.file_stem().context("missing report name")?)
                    == *subject
                    && absolute.extension().is_some_and(|ext| ext == "asse")
                {
                    None
                } else {
                    let relative = parent
                        .ancestors()
                        .find_map(|base| {
                            let tail = subject.strip_prefix(base).ok()?;
                            let mut path: PathBuf = parent
                                .strip_prefix(base)
                                .ok()?
                                .components()
                                .map(|_| "..")
                                .collect();
                            path.push(tail);
                            Some(path)
                        })
                        .unwrap_or_else(|| subject.clone());
                    Some(relative.to_string_lossy().into_owned())
                };
                write_atomic(&dest, exported.to_toml()?.as_bytes())?;
                output_paths.insert(knowledge.id.clone(), dest);
            }
        }

        let mut all_passed = true;
        let mut verified = Vec::with_capacity(evaluated.len());
        for (knowledge, file, _, reasons, _) in evaluated {
            let passed = reasons.is_empty();
            all_passed &= passed;
            verified.push(VerifiedKnowledge {
                recorded: recorded_paths.remove(&knowledge.id),
                output: output_paths.remove(&knowledge.id),
                id: knowledge.id,
                subject: knowledge.subject_rel,
                passed,
                reasons,
                report: file,
            });
        }
        Ok(AssessReport::Verify {
            passed: all_passed,
            knowledge: verified,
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
        let selected = select_entries(project, targets)?;
        let inspect = project.inspect();

        let mut per_knowledge_plans = Vec::new();
        for (knowledge_id, entry_keys) in selected {
            let knowledge = project
                .get(&knowledge_id)
                .ok_or_else(|| Error::NotFound(knowledge_id.clone()))?;
            let cfg = policy::load_for_knowledge(&base_cfg, knowledge)?;
            let (adapter, qpr, jobs) =
                self.resolve_decision(&cfg.decision, questions_per_request)?;
            let entries_in_order: Vec<_> = assessable(knowledge)
                .into_iter()
                .filter(|e| entry_keys.contains(&e.key()))
                .collect();
            let captured = capture_entries(&inspect, knowledge, &entries_in_order)?;
            check_confidentiality(self.allow_confidential, &adapter, &captured)?;
            per_knowledge_plans.push((knowledge_id, cfg, adapter, qpr, jobs, captured));
        }

        let mut all_passed = true;
        let mut results = Vec::new();
        for (knowledge_id, cfg, adapter, qpr, jobs, captured) in per_knowledge_plans {
            let provider = adapter.connection.provider;
            let model = adapter.connection.model.clone();
            let evaluated = evaluate_knowledge_entries(&adapter, captured, qpr, jobs)?;
            for entry in evaluated {
                let ok =
                    entry.status == DecisionStatus::Assessed
                        && cfg.decision.allow_labels.as_ref().is_none_or(|allowed| {
                            entry.label.is_some_and(|l| allowed.contains(&l))
                        });
                all_passed &= ok;
                results.push(DecisionResult {
                    evidence_id: knowledge_id.clone(),
                    provider,
                    model: model.clone(),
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

fn select_entries(
    project: &Project,
    targets: &[String],
) -> Result<BTreeMap<String, BTreeSet<String>>> {
    let mut by_knowledge: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for target in targets {
        if let Some((knowledge_target, entry_key)) = target.split_once('#') {
            let knowledge = project.find(knowledge_target)?;
            ensure!(
                knowledge.definition.citation(entry_key).is_some(),
                "unknown claim {}#{entry_key}",
                knowledge.id
            );
            ensure!(
                assessable(knowledge).iter().any(|e| e.key() == entry_key),
                "claim {}#{entry_key} cites no text to assess",
                knowledge.id
            );
            by_knowledge
                .entry(knowledge.id.clone())
                .or_default()
                .insert(entry_key.to_owned());
        } else {
            for knowledge in project.select(std::slice::from_ref(target))? {
                for entry in assessable(knowledge) {
                    by_knowledge
                        .entry(knowledge.id.clone())
                        .or_default()
                        .insert(entry.key());
                }
            }
        }
    }
    ensure!(
        !by_knowledge.is_empty(),
        "the selected evidence has no claims"
    );
    Ok(by_knowledge)
}

fn capture_entries(
    inspect: &Inspection<'_>,
    knowledge: &Knowledge,
    entries: &[&EvidenceEntry],
) -> Result<Vec<CapturedEntry>> {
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
        let mut cited_refs = Vec::with_capacity(refs.len());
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
            cited_refs.push((
                resolved_target,
                reference.version(),
                reference.path().map(str::to_owned),
                reference.selector().cloned(),
            ));
        }
        out.push(CapturedEntry {
            id: entry.id.clone(),
            at: entry.at.clone(),
            definition,
            statement_fragment,
            statement_text,
            statement_plain,
            grounds,
            citation_texts,
            citations_plain,
            cited_refs,
        });
    }
    Ok(out)
}

/// The entries whose statement can be compared with cited text. A query cites no text.
fn assessable(knowledge: &Knowledge) -> Vec<&EvidenceEntry> {
    let mut entries = knowledge.definition.citations();
    entries.retain(|entry| !entry.from.refs().is_empty());
    entries
}

fn check_confidentiality(
    allow_confidential: bool,
    adapter: &Adapter,
    entries: &[CapturedEntry],
) -> Result<()> {
    ensure!(
        allow_confidential
            || adapter.connection.is_loopback()
            || entries
                .iter()
                .all(|e| e.statement_plain && e.citations_plain),
        "this evaluation would send confidential excerpts to {}; pass --allow-confidential to authorize it",
        adapter.connection.endpoint
    );
    Ok(())
}

fn evaluate_knowledge_entries(
    adapter: &Adapter,
    entries: Vec<CapturedEntry>,
    batch_size: u16,
    jobs: usize,
) -> Result<Vec<EvaluatedEvidence>> {
    let batch_size = usize::from(batch_size);
    // Group entries sharing identical citation text excerpts while preserving each entry's
    // original index so `.asse` keeps `.evid` declaration order.
    let mut groups: BTreeMap<Vec<String>, Vec<(usize, CapturedEntry)>> = BTreeMap::new();
    for (idx, entry) in entries.into_iter().enumerate() {
        groups
            .entry(entry.citation_texts.clone())
            .or_default()
            .push((idx, entry));
    }

    let mut requests = Vec::new();
    let mut bindings: Vec<(usize, CapturedEntry, usize, String)> = Vec::new();
    for (citations, group) in groups {
        for chunk in group.chunks(batch_size) {
            let req_idx = requests.len();
            let statements: Vec<String> = chunk
                .iter()
                .map(|(_, e)| e.statement_text.clone())
                .collect();
            requests.push(adapter.request(&citations, &statements));
            for (q_idx, (orig_idx, entry)) in chunk.iter().enumerate() {
                bindings.push((
                    *orig_idx,
                    entry_without_texts(entry),
                    req_idx,
                    format!("q{q_idx}"),
                ));
            }
        }
    }

    let responses = send_requests(adapter, &requests, jobs)?;
    let mut indexed_results = Vec::with_capacity(bindings.len());
    for (orig_idx, entry, req_idx, question) in bindings {
        let response = responses
            .get(req_idx)
            .context("missing response for an evaluation request")?;
        let answer = adapter.outcome(response, &question)?;
        let evaluated = match answer {
            DecisionAnswer::Assessed {
                label,
                probabilities,
                confidence,
            } => EvaluatedEvidence {
                id: entry.id,
                at: entry.at,
                definition: entry.definition,
                fragment: entry.statement_fragment,
                status: DecisionStatus::Assessed,
                label: Some(label),
                confidence,
                probabilities: Some(probabilities),
                from: entry.grounds,
            },
            DecisionAnswer::Refused => EvaluatedEvidence {
                id: entry.id,
                at: entry.at,
                definition: entry.definition,
                fragment: entry.statement_fragment,
                status: DecisionStatus::Refused,
                label: None,
                confidence: None,
                probabilities: None,
                from: entry.grounds,
            },
        };
        indexed_results.push((orig_idx, evaluated));
    }
    indexed_results.sort_unstable_by_key(|(idx, _)| *idx);
    Ok(indexed_results.into_iter().map(|(_, e)| e).collect())
}

fn entry_without_texts(entry: &CapturedEntry) -> CapturedEntry {
    CapturedEntry {
        id: entry.id.clone(),
        at: entry.at.clone(),
        definition: entry.definition,
        statement_fragment: entry.statement_fragment,
        statement_text: String::new(),
        statement_plain: entry.statement_plain,
        grounds: entry.grounds.clone(),
        citation_texts: Vec::new(),
        citations_plain: entry.citations_plain,
        cited_refs: Vec::new(),
    }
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

fn compute_coverage_assessment(
    project: &Project,
    inspect: &Inspection<'_>,
    knowledge: &Knowledge,
    config: &CoveragePolicy,
) -> Result<Option<CoverageAssessment>> {
    let cov = match report::coverage_with_config(project, knowledge, config) {
        Ok(report) => report,
        Err(Error::NonTextSubject(_)) => return Ok(None),
        Err(other) => return Err(other.into()),
    };
    let subject_ver = inspect.subject(&knowledge.id, RefVersion::Current)?;
    let text = subject_ver.text(None)?;
    let blank: Vec<bool> = text.lines().map(|l| l.trim().is_empty()).collect();

    let uncovered_lines: Vec<String> = cov
        .segments
        .iter()
        .filter(|seg| {
            seg.status == LineStatus::Uncovered
                && (seg.start..=seg.end).any(|l| !blank.get(l - 1).copied().unwrap_or(true))
        })
        .map(|seg| format_line_range(seg.start, seg.end))
        .collect();

    let evals = report::claim_selections(inspect, knowledge);
    let citations = knowledge.definition.citations();
    let mut broad_findings = Vec::new();
    let mut narrow_spans = Vec::new();
    let subject_total = cov.counts.total();

    for (entry, eval) in citations.iter().zip(&evals) {
        if let Some(span) = &eval.span {
            let selected = (span.lines.clone())
                .filter(|l| !blank.get(l - 1).copied().unwrap_or(true))
                .count();
            if config.is_broad(selected, subject_total) {
                broad_findings.push(BroadFinding {
                    id: entry.id.clone(),
                    at: entry.at.clone(),
                    from: None,
                    lines: format_line_range(*span.lines.start(), *span.lines.end()),
                    selected,
                    total: subject_total,
                });
            } else {
                narrow_spans.push((span.clone(), LineStatus::from(eval.status.state)));
            }
        }
        // Also detect broad `from` references made by this entry.
        for r in entry.from.refs() {
            let target = knowledge
                .resolve_target(r.target())
                .unwrap_or_else(|| r.target());
            let Ok(cited_ver) = inspect.subject(target, r.version()) else {
                continue;
            };
            let Ok(files) = cited_ver.files() else {
                continue;
            };
            for file in files {
                if !path_matches(r.path(), file.as_deref()) {
                    continue;
                }
                let Ok(file_text) = cited_ver.text(file.as_deref()) else {
                    continue;
                };
                let n = file_text.lines().count();
                let span = match r.selector() {
                    None => evidence::format::Span {
                        bytes: 0..file_text.len(),
                        lines: 1..=n.max(1),
                    },
                    Some(sel) => {
                        let Ok(s) = sel.resolve(&file_text) else {
                            continue;
                        };
                        s
                    }
                };
                let file_blank: Vec<bool> =
                    file_text.lines().map(|l| l.trim().is_empty()).collect();
                let file_total = file_blank.iter().filter(|&&b| !b).count();
                let selected = (span.lines.clone())
                    .filter(|l| !file_blank.get(l - 1).copied().unwrap_or(true))
                    .count();
                if config.is_broad(selected, file_total) {
                    let mut fixed_ref = r.clone();
                    if let Some(inner) = file {
                        fixed_ref.path = Some(inner);
                    }
                    fixed_ref.revision = Some(cited_ver.snapshot());
                    broad_findings.push(BroadFinding {
                        id: entry.id.clone(),
                        at: entry.at.clone(),
                        from: Some(fixed_ref),
                        lines: format_line_range(*span.lines.start(), *span.lines.end()),
                        selected,
                        total: file_total,
                    });
                }
            }
        }
    }

    let ncov = crate::line_coverage::LineCoverage::new(&text, narrow_spans);
    let narrow_matched = ncov
        .lines()
        .iter()
        .filter(|l| !l.blank && l.status == Some(LineStatus::Matched))
        .count();

    Ok(Some(CoverageAssessment {
        broad_share: config.effective_broad_share(),
        broad_min_lines: config.effective_broad_min_lines(),
        matched: cov.counts.matched,
        suspect: cov.counts.suspect,
        stale: cov.counts.stale,
        broken: cov.counts.broken,
        uncovered: cov.counts.uncovered,
        narrow_matched,
        uncovered_lines,
        broad: broad_findings,
    }))
}

fn path_matches(filter: Option<&str>, file: Option<&str>) -> bool {
    match (
        filter
            .map(|p| p.trim_matches('/'))
            .filter(|p| !p.is_empty()),
        file,
    ) {
        (None, _) => true,
        (Some(_), None) => false,
        (Some(p), Some(f)) => f == p || f.starts_with(&format!("{p}/")),
    }
}

fn format_line_range(start: usize, end: usize) -> String {
    if start == end {
        start.to_string()
    } else {
        format!("{start}-{end}")
    }
}

fn policy_failures(cfg: &AssessPolicy, file: &AssessmentFile) -> Vec<String> {
    let mut reasons = Vec::new();
    if let Some(cov) = &file.coverage {
        if let Some(min) = cfg.coverage.min {
            let pct = cov.ratio() * 100.0;
            if pct + 1e-9 < min {
                reasons.push(format!("coverage {pct:.1}% is below minimum {min:.1}%"));
            }
        }
        if let Some(narrow_min) = cfg.coverage.narrow_min {
            let pct = cov.narrow_ratio() * 100.0;
            if pct + 1e-9 < narrow_min {
                reasons.push(format!(
                    "narrow coverage {pct:.1}% is below minimum {narrow_min:.1}%"
                ));
            }
        }
        if cfg.coverage.allow_broad == Some(false) && !cov.broad.is_empty() {
            reasons.push(format!("{} broad range(s) detected", cov.broad.len()));
        }
    }
    for dec in &file.decision {
        for entry in &dec.evidence {
            match entry.status {
                DecisionStatus::Refused => {
                    reasons.push(format!("entry `{}` was refused", entry.key()));
                }
                DecisionStatus::Assessed => {
                    if let (Some(allowed), Some(label)) = (&cfg.decision.allow_labels, entry.label)
                        && !allowed.contains(&label)
                    {
                        reasons.push(format!(
                            "entry `{}` received disallowed label `{label}`",
                            entry.key()
                        ));
                    }
                }
            }
        }
    }
    reasons
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)
        .with_context(|| format!("creating directory {}", parent.display()))?;
    if let Ok(meta) = std::fs::symlink_metadata(path)
        && !meta.is_file()
    {
        bail!("{} is not a regular file", path.display());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(parent)
        .with_context(|| format!("staging {}", path.display()))?;
    std::io::Write::write_all(&mut tmp, bytes)
        .with_context(|| format!("writing {}", path.display()))?;
    tmp.persist(path)
        .map_err(|e| e.error)
        .with_context(|| format!("persisting {}", path.display()))?;
    Ok(())
}
