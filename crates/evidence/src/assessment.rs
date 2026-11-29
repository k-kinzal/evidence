//! Versioned claim inputs and `.asse` records produced by external evaluators.

use std::collections::{BTreeMap, HashMap};
use std::io::Read as _;

use evidence_ledger::objects::{ObjectId, Storage};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::format::{RefVersion, Selector, SnapshotStorage};
use crate::layout::Layout;
use crate::snapshot::{Resolver, Version};
use crate::workspace::{Pair, Workspace};

const VERSION: u32 = 1;

/// The exact selection used in an assessment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssessmentInput {
    /// Evidence ID of the selected subject.
    pub evidence: String,
    /// Snapshot of the subject containing the selection.
    pub snapshot: ObjectId,
    /// Storage of the snapshot, if known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub storage: Option<SnapshotStorage>,
    /// File selected inside a directory subject.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Range of the file supplied to the evaluator.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub select: Option<Selector>,
    /// Hash of the exact text supplied, including whitespace.
    pub fragment: ObjectId,
}

/// A claim and the versions of its statement and citations supplied to the evaluator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssessmentTarget {
    /// Claim ID within `statement.evidence`.
    pub claim: String,
    /// Fingerprint of the claim definition used.
    pub definition: ObjectId,
    /// Subject and selected claim text.
    pub statement: AssessmentInput,
    /// Selected citation text, in claim order.
    pub citations: Vec<AssessmentInput>,
}

/// Text supplied to an external evaluator, with the versions it came from.
#[derive(Debug, Clone)]
pub struct CapturedClaim {
    /// Claim and version identifiers.
    pub target: AssessmentTarget,
    /// Exact selected claim text.
    pub statement: String,
    /// Exact selected source texts, in citation order.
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
    pub target: AssessmentTarget,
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

    pub(crate) fn read(layout: &Layout, pair: &Pair) -> Result<Option<Self>> {
        Sidecar::read(pair)?
            .map(|record| {
                let runs = record
                    .runs
                    .iter()
                    .filter_map(|run| run.open(layout, pair).transpose())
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
    fn open(&self, layout: &Layout, pair: &Pair) -> Result<Option<AssessmentRun>> {
        match self {
            Self::Plain(run) => Ok(Some(run.clone())),
            Self::Sealed { key, sealed } => {
                let Some(owner) = layout.key().filter(|owner| owner.id() == *key) else {
                    return Ok(None);
                };
                let path = AssessmentFile::path(pair);
                let sealed =
                    hex::decode(sealed).map_err(|error| Error::Invalid(error.to_string()))?;
                let bytes = owner
                    .open(&sidecar_context(pair), &sealed)
                    .map_err(|error| Error::io(&path, error))?;
                serde_json::from_slice(&bytes)
                    .map(Some)
                    .map_err(|error| Error::Invalid(format!("{}: {error}", path.display())))
            }
        }
    }

    fn seal(layout: &Layout, pair: &Pair, run: AssessmentRun) -> Result<Self> {
        if run.storage == SnapshotStorage::Plain {
            return Ok(Self::Plain(run));
        }
        let key = layout
            .key()
            .ok_or_else(|| Error::Invalid("project key unavailable".into()))?;
        let bytes = zeroize::Zeroizing::new(
            serde_json::to_vec(&run).map_err(|error| Error::Invalid(error.to_string()))?,
        );
        let sealed = key
            .seal(&sidecar_context(pair), &bytes)
            .map_err(|error| Error::io(AssessmentFile::path(pair), error))?;
        Ok(Self::Sealed {
            key: key.id(),
            sealed: hex::encode(sealed),
        })
    }
}

impl Sidecar {
    fn migrate(&mut self, layout: &Layout, pair: &Pair) -> Result<usize> {
        let mut count = 0;
        for entry in &mut self.runs {
            if let SidecarRun::Plain(run) = entry
                && run.storage == SnapshotStorage::Encrypted
            {
                *entry = SidecarRun::seal(layout, pair, run.clone())?;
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
            Err(e) => return Err(Error::io(&path, e)),
        }
        let bytes = std::fs::read(&path).map_err(|e| Error::io(&path, e))?;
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

pub(crate) fn capture(layout: &Layout, targets: &[(String, String)]) -> Result<Vec<CapturedClaim>> {
    let _lock = layout.lock()?;
    let layout = &layout.writable()?;
    layout.journal().recover()?;
    let ws = Workspace::load(layout)?;
    let resolver = Resolver::new(&ws);
    let mut versions = HashMap::new();
    let mut version = |evidence: &str, revision: RefVersion| -> Result<Version> {
        let key = (evidence.to_owned(), revision);
        if let Some(saved) = versions.get(&key) {
            return Ok(Version::clone(saved));
        }
        let pair = ws.get(evidence);
        let resolved = match revision {
            RefVersion::Current => {
                resolver.current(pair.ok_or_else(|| Error::NotFound(evidence.to_owned()))?)
            }
            RefVersion::Revision(id) => resolver.fixed(pair, id),
        }
        .map_err(|e| Error::Invalid(format!("{evidence}: {e}")))?;
        let frozen = resolver.keep(&resolved)?;
        versions.insert(key, frozen.clone());
        Ok(frozen)
    };

    let mut captures = Vec::with_capacity(targets.len());
    for (id, claim_id) in targets {
        let pair = ws.get(id).ok_or_else(|| Error::NotFound(id.clone()))?;
        check_path(&ws, pair)?;
        AssessmentFile::read(layout, pair)?;
        let (claim, _) = pair
            .file
            .claim(claim_id)
            .ok_or_else(|| Error::NotFound(format!("{id}#{claim_id}")))?;
        let subject = version(id, RefVersion::Current)?;
        let (statement, statement_text) =
            excerpt(&resolver, id, &subject, None, Some(&claim.select))?;
        let mut citations = Vec::with_capacity(claim.evidence.len());
        let mut citation_texts = Vec::with_capacity(claim.evidence.len());
        for reference in &claim.evidence {
            let source = version(reference.id(), reference.version())?;
            let (input, text) = excerpt(
                &resolver,
                reference.id(),
                &source,
                reference.path(),
                reference.selector(),
            )?;
            citations.push(input);
            citation_texts.push(text);
        }
        captures.push(CapturedClaim {
            target: AssessmentTarget {
                claim: claim.id.clone(),
                definition: crate::fingerprint::claim(claim),
                statement,
                citations,
            },
            statement: statement_text,
            citations: citation_texts,
        });
    }
    Ok(captures)
}

fn excerpt(
    resolver: &Resolver<'_>,
    evidence: &str,
    version: &Version,
    path: Option<&str>,
    select: Option<&Selector>,
) -> Result<(AssessmentInput, String)> {
    let text = resolver
        .text(version, path)
        .map_err(|e| Error::Invalid(format!("{evidence}: {e}")))?;
    let text = match select {
        Some(selector) => selector
            .extract(&text)
            .map_err(|e| Error::Invalid(format!("{evidence}: {e}")))?
            .to_owned(),
        None => text,
    };
    Ok((
        AssessmentInput {
            evidence: evidence.to_owned(),
            snapshot: version.snapshot(),
            storage: version.storage(),
            path: path.map(str::to_owned),
            select: select.cloned(),
            fragment: ObjectId::of(text.as_bytes()),
        },
        text,
    ))
}

fn check_path(ws: &Workspace, pair: &Pair) -> Result<()> {
    let path = AssessmentFile::path(pair);
    if ws.pairs().iter().any(|other| other.subject_path == path) {
        return Err(Error::Invalid(format!(
            "{} is already an Evidence subject",
            path.display()
        )));
    }
    Ok(())
}

pub(crate) fn record(
    layout: &Layout,
    at: Timestamp,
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
    let _lock = layout.lock()?;
    let layout = &layout.writable()?;
    layout.journal().recover()?;
    let ws = Workspace::load(layout)?;
    if let Some((id, source)) = replay {
        let pair = ws.get(id).ok_or_else(|| Error::NotFound(id.to_owned()))?;
        let original = read_archive(layout, &ws, pair, source)?;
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
    }
    let store = ws.store();
    let storage = if results.iter().all(|result| {
        std::iter::once(&result.target.statement)
            .chain(&result.target.citations)
            .all(|input| input.storage == Some(SnapshotStorage::Plain))
    }) {
        SnapshotStorage::Plain
    } else {
        SnapshotStorage::Encrypted
    };
    let stored = |id: &ObjectId, class: Option<SnapshotStorage>| match class {
        Some(class) => store.scoped(class.into()).contains(id),
        None => store.contains(id),
    };
    let mut per_pair = BTreeMap::<_, Vec<_>>::new();
    for result in &results {
        let target = &result.target;
        for input in std::iter::once(&target.statement).chain(&target.citations) {
            if replay.is_none() && !stored(&input.snapshot, input.storage) {
                return Err(Error::Conflict(format!(
                    "{}: snapshot {} is no longer available",
                    input.evidence, input.snapshot
                )));
            }
        }
        per_pair
            .entry(target.statement.evidence.clone())
            .or_default()
            .push(result.clone());
    }
    let archive = AssessmentArchive {
        version: VERSION,
        at,
        method,
        results,
        exchange,
    };
    let bytes = serde_json::to_vec(&archive).map_err(|e| Error::Invalid(e.to_string()))?;
    let id = ObjectId::of(&bytes);
    let mut files = Vec::with_capacity(per_pair.len());
    for (evidence, results) in per_pair {
        let pair = ws
            .get(&evidence)
            .ok_or_else(|| Error::NotFound(evidence.clone()))?;
        check_path(&ws, pair)?;
        let mut sidecar = Sidecar::read(pair)?.unwrap_or(Sidecar {
            version: VERSION,
            evidence,
            runs: Vec::new(),
        });
        let migrated = sidecar.migrate(layout, pair)?;
        let mut existing = false;
        for entry in &sidecar.runs {
            existing |= entry.open(layout, pair)?.is_some_and(|run| run.id == id);
        }
        if !existing {
            sidecar.runs.push(SidecarRun::seal(
                layout,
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
        files.push((AssessmentFile::path(pair), sidecar.encode()?));
    }
    store.scoped(storage.into()).put_bytes(&bytes)?;
    if storage == SnapshotStorage::Plain {
        let path = public_archive(layout, id);
        evidence_ledger::fs::write_once(&path, &bytes)?;
    }
    write_sidecars(layout, files)?;
    Ok(id)
}

fn write_sidecars(layout: &Layout, files: Vec<(std::path::PathBuf, Vec<u8>)>) -> Result<()> {
    if !files.is_empty() {
        let mut tx = layout.journal().begin("assess")?;
        for (path, bytes) in files {
            if let Err(e) = tx.stage_bytes(&path, &bytes) {
                tx.abort();
                return Err(e.into());
            }
        }
        tx.commit()?;
    }
    Ok(())
}

pub(crate) fn migrate(layout: &Layout) -> Result<usize> {
    let _lock = layout.lock()?;
    let layout = &layout.writable()?;
    layout.journal().recover()?;
    let ws = Workspace::load(layout)?;
    let mut count = 0;
    let mut files = Vec::new();
    for pair in ws.pairs() {
        let Some(mut sidecar) = Sidecar::read(pair)? else {
            continue;
        };
        let migrated = sidecar.migrate(layout, pair)?;
        if migrated != 0 {
            check_path(&ws, pair)?;
            count += migrated;
            files.push((AssessmentFile::path(pair), sidecar.encode()?));
        }
    }
    write_sidecars(layout, files)?;
    Ok(count)
}

fn public_archive(layout: &Layout, id: ObjectId) -> std::path::PathBuf {
    layout.meta_dir().join("assessments").join(id.to_hex())
}

pub(crate) fn read_archive(
    layout: &Layout,
    ws: &Workspace,
    pair: &Pair,
    id: ObjectId,
) -> Result<AssessmentArchive> {
    let file = AssessmentFile::read(layout, pair)?;
    if let Some(run) = file
        .as_ref()
        .and_then(|file| file.runs.iter().find(|run| run.id == id))
    {
        return read_local_archive(layout, ws, pair, run).map(|(_, archive)| archive);
    }
    let manifests = crate::distributed::assessment_manifests(layout, &pair.id)?;
    if let Some(&manifest) = manifests.get(&id) {
        return read_peer_archive(layout, pair, id, manifest).map(|(_, archive)| archive);
    }
    Err(Error::NotFound(format!("{} assessment {id}", pair.id)))
}

fn read_local_archive(
    layout: &Layout,
    ws: &Workspace,
    pair: &Pair,
    run: &AssessmentRun,
) -> Result<(Vec<u8>, AssessmentArchive)> {
    let id = run.id;
    let bytes = ws
        .store()
        .scoped(run.storage.into())
        .read_blob(&id)
        .or_else(|error| {
            if run.storage == SnapshotStorage::Plain
                && matches!(error, evidence_ledger::objects::Error::NotFound(_))
            {
                let path = public_archive(layout, id);
                let bytes =
                    std::fs::read(&path).map_err(|error| evidence_ledger::objects::Error::Io {
                        path,
                        source: error,
                    })?;
                if ObjectId::of(&bytes) != id {
                    return Err(evidence_ledger::objects::Error::DigestMismatch(id));
                }
                return Ok(bytes);
            }
            Err(error)
        })
        .map_err(|error| match error {
            evidence_ledger::objects::Error::DigestMismatch(_) => {
                Error::Invalid(format!("assessment archive {id} does not match its digest"))
            }
            other => other.into(),
        })?;
    let archive = decode_archive(&bytes, id)?;
    if archive.at != run.at
        || archive.method != run.method
        || run.results.is_empty()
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

fn public_inputs(archive: &AssessmentArchive) -> bool {
    archive.results.iter().all(|result| {
        std::iter::once(&result.target.statement)
            .chain(&result.target.citations)
            .all(|input| input.storage == Some(SnapshotStorage::Plain))
    })
}

pub(crate) fn publishable(
    layout: &Layout,
    ws: &Workspace,
    pair: &Pair,
    known: &BTreeMap<ObjectId, ObjectId>,
    objects: &evidence_ledger::SharedObjects,
) -> Result<BTreeMap<ObjectId, ObjectId>> {
    if let Err(error) = check_path(ws, pair) {
        tracing::debug!(%error, id = %pair.id, "assessment sidecar unavailable");
        return Ok(BTreeMap::new());
    }
    let file = match Sidecar::read(pair) {
        Ok(Some(file)) => file,
        Ok(None) => return Ok(BTreeMap::new()),
        Err(error) => {
            tracing::debug!(%error, id = %pair.id, "assessment sidecar unavailable");
            return Ok(BTreeMap::new());
        }
    };
    let mut published = BTreeMap::new();
    for entry in file.runs {
        let SidecarRun::Plain(run) = entry else {
            continue;
        };
        if run.storage != SnapshotStorage::Plain || known.contains_key(&run.id) {
            continue;
        }
        match read_local_archive(layout, ws, pair, &run) {
            Ok((bytes, archive)) if public_inputs(&archive) => {
                published.insert(
                    run.id,
                    objects.put(evidence_ledger::Domain::Plain, &*bytes)?,
                );
            }
            Ok(_) => {}
            Err(error) => tracing::debug!(%error, id = %pair.id, "assessment archive unavailable"),
        }
    }
    Ok(published)
}

fn read_peer_archive(
    layout: &Layout,
    pair: &Pair,
    id: ObjectId,
    manifest: ObjectId,
) -> Result<(AssessmentRun, AssessmentArchive)> {
    let objects = Layout::ledger_at(layout.root()).object_store();
    let mut reader = objects.open(evidence_ledger::Domain::Plain, &manifest)?;
    if reader.digest() != id {
        return Err(Error::Invalid(format!(
            "assessment archive {id} does not match its digest"
        )));
    }
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .map_err(|error| match error.into_inner() {
            Some(inner) => match inner.downcast::<evidence_ledger::objects::Error>() {
                Ok(error) => Error::from(*error),
                Err(inner) => Error::io("assessment archive", std::io::Error::other(inner)),
            },
            None => Error::Invalid(format!("could not read assessment archive {id}")),
        })?;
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
    ))
}

pub(crate) fn linked_file(layout: &Layout, pair: &Pair) -> Result<Option<AssessmentFile>> {
    let mut file = AssessmentFile::read(layout, pair)?;
    for (id, manifest) in crate::distributed::assessment_manifests(layout, &pair.id)? {
        if file
            .as_ref()
            .is_some_and(|file| file.runs.iter().any(|run| run.id == id))
        {
            continue;
        }
        let (run, _) = match read_peer_archive(layout, pair, id, manifest) {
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

pub(crate) fn roots(layout: &Layout, pair: &Pair) -> Result<Vec<(ObjectId, Option<Storage>)>> {
    let mut roots = Vec::new();
    if let Some(file) = AssessmentFile::read(layout, pair)? {
        for run in file.runs {
            roots.push((run.id, Some(run.storage.into())));
            for result in run.results {
                let target = result.target;
                roots.extend(
                    std::iter::once(target.statement)
                        .chain(target.citations)
                        .map(|input| (input.snapshot, input.storage.map(Into::into))),
                );
            }
        }
    }
    Ok(roots)
}
