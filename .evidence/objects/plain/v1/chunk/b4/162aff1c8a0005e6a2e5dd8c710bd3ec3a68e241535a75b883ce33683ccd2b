//! Versioned claim inputs and `.asse` records produced by external evaluators.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use evidence::format::{ObjectId, SnapshotStorage};
use evidence::{
    CapturedClaim, ClaimVersion, Error, Pair, Project, RecordTransaction, Result, SelectedText,
};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const VERSION: u32 = 1;
const NAMESPACE: &str = "assess";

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
    /// Content address of the complete run, shared by its sidecars.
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

/// Evaluation history in a `.asse` sidecar next to an Evidence definition.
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
    /// All of the run's results, including results linked from other sidecars.
    pub results: Vec<AssessmentResult>,
    /// Opaque evaluator metadata and the original requests and responses.
    pub exchange: Value,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sidecar {
    version: u32,
    evidence: String,
    runs: Vec<SidecarRun>,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum SidecarRun {
    Sealed { key: ObjectId, sealed: String },
    Plain(AssessmentRun),
}

fn sidecar_context(pair: &Pair) -> Vec<u8> {
    let mut context = b"evidence-assessment-sidecar/v1\0".to_vec();
    context.extend(pair.id.as_bytes());
    context
}

impl AssessmentFile {
    pub(crate) fn path(pair: &Pair) -> std::path::PathBuf {
        pair.evid_path.with_extension("asse")
    }

    fn read(project: &Project, pair: &Pair) -> Result<Option<Self>> {
        Sidecar::read(pair)?
            .map(|record| {
                let runs = record
                    .runs
                    .iter()
                    .filter_map(|run| {
                        run.open(pair, |key, context, sealed| {
                            project.open_local(key, context, sealed)
                        })
                        .transpose()
                    })
                    .collect::<Result<_>>()?;
                Ok(Self {
                    version: record.version,
                    evidence: record.evidence,
                    runs,
                })
            })
            .transpose()
    }
}

impl SidecarRun {
    fn open(
        &self,
        pair: &Pair,
        open: impl FnOnce(ObjectId, &[u8], &[u8]) -> Result<Option<zeroize::Zeroizing<Vec<u8>>>>,
    ) -> Result<Option<AssessmentRun>> {
        match self {
            Self::Plain(run) => Ok(Some(run.clone())),
            Self::Sealed { key, sealed } => {
                let path = AssessmentFile::path(pair);
                let sealed =
                    hex::decode(sealed).map_err(|error| Error::Invalid(error.to_string()))?;
                let Some(bytes) = open(*key, &sidecar_context(pair), &sealed)? else {
                    return Ok(None);
                };
                serde_json::from_slice(&bytes)
                    .map(Some)
                    .map_err(|error| Error::Invalid(format!("{}: {error}", path.display())))
            }
        }
    }

    fn seal(tx: &RecordTransaction<'_>, pair: &Pair, run: AssessmentRun) -> Result<Self> {
        if run.storage == SnapshotStorage::Plain {
            return Ok(Self::Plain(run));
        }
        let bytes = zeroize::Zeroizing::new(
            serde_json::to_vec(&run).map_err(|error| Error::Invalid(error.to_string()))?,
        );
        let (key, sealed) = tx.seal_local(&sidecar_context(pair), &bytes)?;
        Ok(Self::Sealed {
            key,
            sealed: hex::encode(sealed),
        })
    }
}

impl Sidecar {
    fn migrate(&mut self, tx: &RecordTransaction<'_>, pair: &Pair) -> Result<usize> {
        let mut count = 0;
        for entry in &mut self.runs {
            if let SidecarRun::Plain(run) = entry
                && run.storage == SnapshotStorage::Encrypted
            {
                *entry = SidecarRun::seal(tx, pair, run.clone())?;
                count += 1;
            }
        }
        Ok(count)
    }

    fn encode(&self) -> Result<Vec<u8>> {
        let mut bytes =
            serde_json::to_vec_pretty(self).map_err(|error| Error::Invalid(error.to_string()))?;
        bytes.push(b'\n');
        Ok(bytes)
    }

    fn read(pair: &Pair) -> Result<Option<Self>> {
        let path = AssessmentFile::path(pair);
        match std::fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_file() => {}
            Ok(_) => {
                return Err(Error::Invalid(format!(
                    "{} is not a regular file",
                    path.display()
                )));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(Error::Io { path, source: e }),
        }
        let bytes = std::fs::read(&path).map_err(|source| Error::Io {
            path: path.clone(),
            source,
        })?;
        let record: Self = serde_json::from_slice(&bytes)
            .map_err(|e| Error::Invalid(format!("{}: {e}", path.display())))?;
        if record.version != VERSION || record.evidence != pair.id {
            return Err(Error::Invalid(format!(
                "{} has an unsupported version or belongs to a different Evidence ID",
                path.display()
            )));
        }
        Ok(Some(record))
    }
}

fn check_path(tx: &RecordTransaction<'_>, pair: &Pair) -> Result<()> {
    let path = AssessmentFile::path(pair);
    if tx.pairs().iter().any(|other| other.subject_path == path) {
        return Err(Error::Invalid(format!(
            "{} is already an Evidence subject",
            path.display()
        )));
    }
    Ok(())
}

/// Reads and writes the assessment extension's records for one project.
#[derive(Debug)]
pub struct Assessments<'a> {
    project: &'a Project,
}

impl<'a> Assessments<'a> {
    /// Uses the given project's evidence graph and object store.
    pub fn new(project: &'a Project) -> Self {
        Self { project }
    }

    /// Freezes the selected claims and checks that their companion files are usable.
    pub fn capture(&self, targets: &[(String, String)]) -> Result<Vec<CapturedClaim>> {
        self.project.record(|tx| {
            for (id, _) in targets {
                let pair = tx.pair(id).ok_or_else(|| Error::NotFound(id.clone()))?;
                check_path(tx, pair)?;
                if let Some(sidecar) = Sidecar::read(pair)? {
                    for run in sidecar.runs {
                        run.open(pair, |key, context, sealed| {
                            tx.open_local(key, context, sealed)
                        })?;
                    }
                }
            }
            tx.capture_claims(targets)
        })
    }

    /// Records an evaluator exchange and its results.
    pub fn record(
        &self,
        method: AssessmentMethod,
        exchange: Value,
        results: Vec<AssessmentResult>,
    ) -> Result<ObjectId> {
        self.record_run(method, exchange, results, None)
    }

    /// Records another evaluation of the exact inputs and requests of a previous run.
    pub fn record_replay(
        &self,
        target: &str,
        source: ObjectId,
        method: AssessmentMethod,
        exchange: Value,
        results: Vec<AssessmentResult>,
    ) -> Result<ObjectId> {
        self.record_run(
            method,
            exchange,
            results,
            Some((&self.project.find(target)?.id, source)),
        )
    }

    fn record_run(
        &self,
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
        let at = self.project.timestamp();
        self.project.record(|tx| {
            let archive = AssessmentArchive {
                version: VERSION,
                at,
                method,
                results,
                exchange,
            };
            let archive_bytes =
                serde_json::to_vec(&archive).map_err(|e| Error::Invalid(e.to_string()))?;
            let mut per_pair = BTreeMap::<_, Vec<_>>::new();
            for result in &archive.results {
                per_pair
                    .entry(result.target.statement.evidence.clone())
                    .or_default()
                    .push(result.clone());
            }
            let owners = per_pair.keys().cloned().collect();
            let mut inputs: Vec<_> = inputs(&archive).map(SelectedText::version).collect();
            let object = if let Some((id, source)) = replay {
                let pair = tx.pair(id).ok_or_else(|| Error::NotFound(id.to_owned()))?;
                let (bytes, original, storage) = self.read_archive(pair, source)?;
                if original.results.len() != archive.results.len()
                    || original
                        .results
                        .iter()
                        .zip(&archive.results)
                        .any(|(old, next)| {
                            old.target != next.target
                                || old.request != next.request
                                || old.question != next.question
                        })
                {
                    return Err(Error::Invalid(format!(
                        "replay inputs do not match assessment {source}"
                    )));
                }
                inputs.push(tx.restore_blob(&bytes, storage)?);
                tx.recover_attachment(NAMESPACE, owners, &archive_bytes, inputs, storage)?
            } else {
                tx.record_attachment(NAMESPACE, owners, &archive_bytes, inputs)?
            };
            let id = object.snapshot;
            let storage = object
                .storage
                .ok_or_else(|| Error::Invalid("record storage unavailable".into()))?;
            for (evidence, results) in per_pair {
                let pair = tx
                    .pair(&evidence)
                    .ok_or_else(|| Error::NotFound(evidence.clone()))?;
                check_path(tx, pair)?;
                let mut sidecar = Sidecar::read(pair)?.unwrap_or(Sidecar {
                    version: VERSION,
                    evidence,
                    runs: Vec::new(),
                });
                let migrated = sidecar.migrate(tx, pair)?;
                let mut existing = false;
                for entry in &sidecar.runs {
                    existing |= entry
                        .open(pair, |key, context, sealed| {
                            tx.open_local(key, context, sealed)
                        })?
                        .is_some_and(|run| run.id == id);
                }
                if !existing {
                    sidecar.runs.push(SidecarRun::seal(
                        tx,
                        pair,
                        AssessmentRun {
                            id,
                            storage,
                            at,
                            method: archive.method.clone(),
                            results,
                        },
                    )?);
                } else if migrated == 0 {
                    continue;
                }
                let path = AssessmentFile::path(pair);
                tx.stage_file(&path, sidecar.encode()?)?;
            }
            if storage == SnapshotStorage::Plain {
                evidence_ledger::fs::write_once(&public_archive(self.project, id), &archive_bytes)?;
            }
            Ok(id)
        })
    }

    /// Seals legacy sidecars and registers their existing archives for retention and synchronization.
    pub fn migrate(&self) -> Result<usize> {
        self.project.record(|tx| {
            let mut files = Vec::new();
            let mut archives = BTreeMap::new();
            let mut count = 0;
            for pair in tx.pairs() {
                let Some(mut sidecar) = Sidecar::read(pair)? else {
                    continue;
                };
                check_path(tx, pair)?;
                let migrated = sidecar.migrate(tx, pair)?;
                for entry in &sidecar.runs {
                    let Some(run) = entry.open(pair, |key, context, sealed| {
                        tx.open_local(key, context, sealed)
                    })?
                    else {
                        continue;
                    };
                    let (bytes, archive) = read_local_archive(self.project, pair, &run)?;
                    let (_, _, _, owners) = archives
                        .entry(run.id)
                        .or_insert_with(|| (bytes, archive, run.storage, BTreeSet::new()));
                    owners.insert(pair.id.clone());
                }
                if migrated != 0 {
                    count += migrated;
                    files.push((AssessmentFile::path(pair), sidecar.encode()?));
                }
            }
            for (bytes, archive, storage, owners) in archives.into_values() {
                tx.recover_attachment(
                    NAMESPACE,
                    owners,
                    &bytes,
                    inputs(&archive).map(SelectedText::version).collect(),
                    storage,
                )?;
            }
            for (path, bytes) in files {
                tx.stage_file(&path, bytes)?;
            }
            Ok(count)
        })
    }

    fn manifests(&self, pair: &Pair) -> Result<BTreeMap<ObjectId, ObjectId>> {
        let mut manifests = self.project.linked_objects(&pair.id, None)?;
        manifests.extend(self.project.linked_objects(&pair.id, Some(NAMESPACE))?);
        Ok(manifests)
    }

    /// Reads local and linked public assessment runs for a pair.
    pub fn file(&self, pair: &Pair) -> Result<Option<AssessmentFile>> {
        let mut file = AssessmentFile::read(self.project, pair)?;
        for (id, manifest) in self.manifests(pair)? {
            if file
                .as_ref()
                .is_some_and(|file| file.runs.iter().any(|run| run.id == id))
            {
                continue;
            }
            let (run, _, _) = match self.read_peer_archive(pair, id, manifest) {
                Ok(record) => record,
                Err(Error::Store(evidence_ledger::objects::Error::NotFound(_))) => continue,
                Err(error) => return Err(error),
            };
            file.get_or_insert_with(|| AssessmentFile {
                version: VERSION,
                evidence: pair.id.clone(),
                runs: Vec::new(),
            })
            .runs
            .push(run);
        }
        Ok(file)
    }

    /// Opens the original exchange and results, verifying the recorded identity.
    pub fn archive(&self, pair: &Pair, id: ObjectId) -> Result<AssessmentArchive> {
        self.read_archive(pair, id).map(|(_, archive, _)| archive)
    }

    fn read_archive(
        &self,
        pair: &Pair,
        id: ObjectId,
    ) -> Result<(Vec<u8>, AssessmentArchive, SnapshotStorage)> {
        let file = AssessmentFile::read(self.project, pair)?;
        if let Some(run) = file
            .as_ref()
            .and_then(|file| file.runs.iter().find(|run| run.id == id))
        {
            return read_local_archive(self.project, pair, run)
                .map(|(bytes, archive)| (bytes, archive, run.storage));
        }
        if let Some(&manifest) = self.manifests(pair)?.get(&id) {
            return self
                .read_peer_archive(pair, id, manifest)
                .map(|(_, archive, bytes)| (bytes, archive, SnapshotStorage::Plain));
        }
        Err(Error::NotFound(format!("{} assessment {id}", pair.id)))
    }

    fn read_peer_archive(
        &self,
        pair: &Pair,
        id: ObjectId,
        manifest: ObjectId,
    ) -> Result<(AssessmentRun, AssessmentArchive, Vec<u8>)> {
        let bytes = self
            .project
            .linked_blob(id, manifest)
            .map_err(|error| digest_error(error, id))?;
        let archive = decode_archive(&bytes, id)?;
        let results: Vec<_> = archive
            .results
            .iter()
            .filter(|result| result.target.statement.evidence == pair.id)
            .cloned()
            .collect();
        if results.is_empty() || !public_inputs(&archive) {
            return Err(Error::Invalid(format!(
                "{}: invalid public assessment archive {id}",
                pair.id
            )));
        }
        Ok((
            AssessmentRun {
                id,
                at: archive.at,
                method: archive.method.clone(),
                storage: SnapshotStorage::Plain,
                results,
            },
            archive,
            bytes,
        ))
    }
}

fn public_archive(project: &Project, id: ObjectId) -> PathBuf {
    project
        .root()
        .join(".evidence")
        .join("assessments")
        .join(id.to_hex())
}

fn digest_error(error: Error, id: ObjectId) -> Error {
    match error {
        Error::Store(evidence_ledger::objects::Error::DigestMismatch(_)) => {
            Error::Invalid(format!("assessment archive {id} does not match its digest"))
        }
        other => other,
    }
}

fn read_local_archive(
    project: &Project,
    pair: &Pair,
    run: &AssessmentRun,
) -> Result<(Vec<u8>, AssessmentArchive)> {
    let id = run.id;
    let bytes = match project.stored_blob(id, run.storage) {
        Ok(bytes) => bytes,
        Err(Error::Store(evidence_ledger::objects::Error::NotFound(_)))
            if run.storage == SnapshotStorage::Plain =>
        {
            let path = public_archive(project, id);
            let bytes = std::fs::read(&path).map_err(|source| Error::Io { path, source })?;
            if ObjectId::of(&bytes) != id {
                return Err(Error::Invalid(format!(
                    "assessment archive {id} does not match its digest"
                )));
            }
            bytes
        }
        Err(error) => return Err(digest_error(error, id)),
    };
    let archive = decode_archive(&bytes, id)?;
    if archive.at != run.at
        || archive.method != run.method
        || run.results.is_empty()
        || run.storage == SnapshotStorage::Plain && !public_inputs(&archive)
        || !archive
            .results
            .iter()
            .filter(|result| result.target.statement.evidence == pair.id)
            .eq(&run.results)
    {
        return Err(Error::Invalid(format!(
            "{}: assessment sidecar does not match archive {id}",
            pair.id
        )));
    }
    Ok((bytes, archive))
}

fn decode_archive(bytes: &[u8], id: ObjectId) -> Result<AssessmentArchive> {
    let archive: AssessmentArchive = serde_json::from_slice(bytes)
        .map_err(|e| Error::Invalid(format!("assessment archive {id}: {e}")))?;
    if archive.version != VERSION {
        return Err(Error::Invalid(format!(
            "unsupported assessment archive version in {id}"
        )));
    }
    Ok(archive)
}

fn inputs(archive: &AssessmentArchive) -> impl Iterator<Item = &SelectedText> {
    archive.results.iter().flat_map(|result| {
        std::iter::once(&result.target.statement).chain(&result.target.citations)
    })
}

fn public_inputs(archive: &AssessmentArchive) -> bool {
    inputs(archive).all(|input| input.storage == Some(SnapshotStorage::Plain))
}
