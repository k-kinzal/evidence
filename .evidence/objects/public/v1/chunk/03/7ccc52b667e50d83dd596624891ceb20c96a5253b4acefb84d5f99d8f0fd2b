//! Versioned claim inputs and evaluation records produced by external evaluators.

use std::collections::{BTreeMap, BTreeSet};

use evidence::format::{ObjectId, RefVersion, SnapshotStorage};
use evidence::{Error, Pair, Project, Result, SelectedSpan};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const VERSION: u32 = 1;
const NAMESPACE: &str = "assess";

/// Exact claim definition, statement span, and cited spans frozen together for assessment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimVersion {
    /// Claim identifier within `statement.evidence`.
    pub claim: String,
    /// Canonical fingerprint of the claim definition.
    pub definition: ObjectId,
    /// Frozen statement span of the claim.
    pub statement: SelectedSpan,
    /// Frozen cited evidence spans in definition order.
    pub citations: Vec<SelectedSpan>,
}

/// Frozen text and identity of one claim ready to be sent to an external evaluator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturedClaim {
    /// Exact claim and input versions.
    pub target: ClaimVersion,
    /// Resolved claim statement text.
    pub statement: String,
    /// Resolved cited text excerpts, matching `target.citations`.
    pub citations: Vec<String>,
}

/// The outcome of asking an evaluator about a claim.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum AssessmentOutcome {
    /// The evaluator supplied a value.
    Assessed {
        /// Value in the evaluator's chosen format.
        value: Value,
    },
    /// The evaluator declined to answer.
    Refused,
    /// No usable answer could be obtained.
    Failed {
        /// Description of the failure.
        error: String,
    },
}

/// A single result and its location in the external run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssessmentResult {
    /// Assessed claim and its inputs.
    pub target: ClaimVersion,
    /// Zero-based position of the request in the external record.
    pub request: usize,
    /// Name of the question in that request.
    pub question: String,
    /// Value or execution status.
    #[serde(flatten)]
    pub outcome: AssessmentOutcome,
}

/// Evaluator and type of assessment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssessmentMethod {
    /// What was assessed.
    pub kind: String,
    /// Name of the external evaluator or service.
    pub evaluator: String,
    /// Model or deployment requested by the evaluator.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

/// A recorded run, restricted to the results for one Evidence subject.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssessmentRun {
    /// Content address of the complete run.
    pub id: ObjectId,
    /// Storage class of the archive.
    pub storage: SnapshotStorage,
    /// When the run was recorded.
    pub at: Timestamp,
    /// Evaluator and assessment kind.
    #[serde(flatten)]
    pub method: AssessmentMethod,
    /// Results for this Evidence subject.
    pub results: Vec<AssessmentResult>,
}

/// Evaluation history reconstructed from Core's managed evaluation records for one subject.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssessmentFile {
    /// Format version.
    pub version: u32,
    /// Evidence ID the record belongs to.
    pub evidence: String,
    /// Runs in publication order.
    pub runs: Vec<AssessmentRun>,
}

/// The complete record of an external run, stored under the project storage policy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssessmentArchive {
    /// Archive format version.
    pub version: u32,
    /// When the run was recorded.
    pub at: Timestamp,
    /// Evaluator and assessment kind.
    #[serde(flatten)]
    pub method: AssessmentMethod,
    /// All of the run's results across participating subjects.
    pub results: Vec<AssessmentResult>,
    /// Opaque evaluator metadata and the original requests and responses.
    pub exchange: Value,
}

/// Reads and writes the assessment extension's records through Core's managed evaluation store.
#[derive(Debug)]
pub struct Assessments<'a> {
    project: &'a Project,
}

impl<'a> Assessments<'a> {
    /// Uses the given project's evidence graph and object store for read-only inspection.
    pub fn new(project: &'a Project) -> Self {
        Self { project }
    }

    /// Freezes the selected claims and their citations in a single Core transaction.
    pub fn capture(
        project: &mut Project,
        targets: &[(String, String)],
    ) -> Result<Vec<CapturedClaim>> {
        project.record(|tx| {
            let mut captured = Vec::with_capacity(targets.len());
            for (evidence_id, claim_id) in targets {
                let pair = tx
                    .pair(evidence_id)
                    .ok_or_else(|| Error::NotFound(evidence_id.clone()))?;
                let claim = pair
                    .file
                    .citation(claim_id)
                    .ok_or_else(|| Error::NotFound(format!("{evidence_id}#{claim_id}")))?
                    .clone();
                let resolved_refs: Vec<_> = claim
                    .from
                    .refs()
                    .into_iter()
                    .map(|reference| {
                        let target = pair
                            .resolve_target(reference.target())
                            .unwrap_or_else(|| reference.target())
                            .to_owned();
                        (
                            target,
                            reference.version(),
                            reference.path().map(str::to_owned),
                            reference.selector().cloned(),
                        )
                    })
                    .collect();
                let definition = tx.claim_fingerprint(&claim);
                let (statement_span, statement) = tx.select_span(
                    evidence_id,
                    RefVersion::Current,
                    None,
                    claim.at.as_ref(),
                )?;
                let mut citation_spans = Vec::with_capacity(resolved_refs.len());
                let mut citations = Vec::with_capacity(resolved_refs.len());
                for (target, version, path, selector) in resolved_refs {
                    let (span, text) =
                        tx.select_span(&target, version, path.as_deref(), selector.as_ref())?;
                    citation_spans.push(span);
                    citations.push(text);
                }
                captured.push(CapturedClaim {
                    target: ClaimVersion {
                        claim: claim.key(),
                        definition,
                        statement: statement_span,
                        citations: citation_spans,
                    },
                    statement,
                    citations,
                });
            }
            Ok(captured)
        })
    }

    /// Records an evaluator exchange and its results through Core's evaluation API.
    pub fn record(
        project: &mut Project,
        method: AssessmentMethod,
        exchange: Value,
        results: Vec<AssessmentResult>,
    ) -> Result<ObjectId> {
        record_run(project, method, exchange, results, None)
    }

    /// Records another evaluation of the exact inputs and requests of a previous run.
    pub fn record_replay(
        project: &mut Project,
        target: &str,
        source: ObjectId,
        method: AssessmentMethod,
        exchange: Value,
        results: Vec<AssessmentResult>,
    ) -> Result<ObjectId> {
        let target_id = project.find(target)?.id.clone();
        record_run(
            project,
            method,
            exchange,
            results,
            Some((&target_id, source)),
        )
    }

    /// Reads local and ledger-linked evaluation runs for a pair.
    pub fn file(&self, pair: &Pair) -> Result<Option<AssessmentFile>> {
        let records = self.project.evaluations(&pair.id, NAMESPACE)?;
        let mut runs_by_id = BTreeMap::new();
        for record in records {
            let id = record.object.snapshot;
            let storage = record.object.storage.unwrap_or(SnapshotStorage::Encrypted);
            let archive = decode_archive(&record.bytes, id)?;
            let results: Vec<_> = archive
                .results
                .iter()
                .filter(|result| result.target.statement.evidence == pair.id)
                .cloned()
                .collect();
            if results.is_empty() || (storage == SnapshotStorage::Plain && !public_inputs(&archive))
            {
                return Err(Error::Invalid(format!(
                    "{}: invalid assessment archive {id}",
                    pair.id
                )));
            }
            runs_by_id.entry(id).or_insert(AssessmentRun {
                id,
                storage,
                at: archive.at,
                method: archive.method,
                results,
            });
        }
        if runs_by_id.is_empty() {
            return Ok(None);
        }
        let mut runs: Vec<_> = runs_by_id.into_values().collect();
        runs.sort_by(|left, right| left.at.cmp(&right.at).then_with(|| left.id.cmp(&right.id)));
        Ok(Some(AssessmentFile {
            version: VERSION,
            evidence: pair.id.clone(),
            runs,
        }))
    }

    /// Opens the original exchange and results, verifying the recorded identity.
    pub fn archive(&self, pair: &Pair, id: ObjectId) -> Result<AssessmentArchive> {
        read_archive(self.project, pair, id).map(|(_, archive, _)| archive)
    }
}

fn record_run(
    project: &mut Project,
    method: AssessmentMethod,
    exchange: Value,
    results: Vec<AssessmentResult>,
    replay: Option<(&str, ObjectId)>,
) -> Result<ObjectId> {
    if results.is_empty() {
        return Err(Error::Invalid(
            "an assessment must have at least one result".into(),
        ));
    }
    let replay_source = if let Some((id, source)) = replay {
        let pair = project
            .pair(id)
            .ok_or_else(|| Error::NotFound(id.to_owned()))?;
        let (bytes, original, storage) = read_archive(project, pair, source)?;
        if original.results.len() != results.len()
            || original.results.iter().zip(&results).any(|(old, next)| {
                old.target != next.target
                    || old.request != next.request
                    || old.question != next.question
            })
        {
            return Err(Error::Invalid(format!(
                "replay inputs do not match assessment {source}"
            )));
        }
        Some((bytes, storage))
    } else {
        None
    };

    let at = project.timestamp();
    project.record(|tx| {
        let archive = AssessmentArchive {
            version: VERSION,
            at,
            method,
            results,
            exchange,
        };
        let archive_bytes =
            serde_json::to_vec(&archive).map_err(|e| Error::Invalid(e.to_string()))?;
        let owners: BTreeSet<String> = archive
            .results
            .iter()
            .map(|result| result.target.statement.evidence.clone())
            .collect();
        for owner in &owners {
            if tx.pair(owner).is_none() {
                return Err(Error::NotFound(owner.clone()));
            }
        }
        let mut inputs: Vec<_> = inputs(&archive).map(SelectedSpan::version).collect();
        let object = if let Some((bytes, storage)) = replay_source {
            inputs.push(tx.restore_blob(&bytes, storage)?);
            tx.recover_attachment(NAMESPACE, owners, &archive_bytes, inputs, storage)?
        } else {
            tx.record_evaluation(NAMESPACE, owners, &archive_bytes, inputs)?
        };
        Ok(object.snapshot)
    })
}

fn read_archive(
    project: &Project,
    pair: &Pair,
    id: ObjectId,
) -> Result<(Vec<u8>, AssessmentArchive, SnapshotStorage)> {
    for record in project.evaluations(&pair.id, NAMESPACE)? {
        if record.object.snapshot != id {
            continue;
        }
        let storage = record.object.storage.unwrap_or(SnapshotStorage::Encrypted);
        let archive = decode_archive(&record.bytes, id)?;
        let has_pair = archive
            .results
            .iter()
            .any(|result| result.target.statement.evidence == pair.id);
        if !has_pair || (storage == SnapshotStorage::Plain && !public_inputs(&archive)) {
            return Err(Error::Invalid(format!(
                "{}: invalid assessment archive {id}",
                pair.id
            )));
        }
        return Ok((record.bytes, archive, storage));
    }
    Err(Error::NotFound(format!("{} assessment {id}", pair.id)))
}

fn decode_archive(bytes: &[u8], id: ObjectId) -> Result<AssessmentArchive> {
    if ObjectId::of(bytes) != id {
        return Err(Error::Invalid(format!(
            "assessment archive {id} does not match its digest"
        )));
    }
    let archive: AssessmentArchive = serde_json::from_slice(bytes)
        .map_err(|e| Error::Invalid(format!("assessment archive {id}: {e}")))?;
    if archive.version != VERSION {
        return Err(Error::Invalid(format!(
            "unsupported assessment archive version in {id}"
        )));
    }
    Ok(archive)
}

fn inputs(archive: &AssessmentArchive) -> impl Iterator<Item = &SelectedSpan> {
    archive.results.iter().flat_map(|result| {
        std::iter::once(&result.target.statement).chain(&result.target.citations)
    })
}

fn public_inputs(archive: &AssessmentArchive) -> bool {
    inputs(archive).all(|input| input.storage == Some(SnapshotStorage::Plain))
}
