//! Worktree runtime state for a piece of knowledge.
//!
//! Records adopted content, successful command runs, failed attempts, and manual evidence pins.
//! Kept separate from the declarative `.evid` format ([`crate::format::EvidenceFile`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use evidence_ledger::objects::{ObjectId, ObjectKind, ObjectRef};
use jiff::Timestamp;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::format::{SnapshotIdSchema, TimestampSchema};

/// Local observation about how the adopted subject was obtained.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SubjectObservation {
    /// Materialized and verified the public snapshot.
    RestoredPlain,
    /// Authenticated a subject with the project key.
    RestoredProjectKey,
    /// Authenticated a subject by possessing its exact confidential dependency snapshots.
    RestoredFromInputs,
    /// Reacquired the recorded source and verified its content.
    Reacquired,
    /// Executed the command without a comparable earlier observation.
    Executed,
    /// Executed the same declared method and inputs and observed the same typed output.
    RerunMatched,
    /// Executed the same declared method and inputs and observed a different typed output.
    RerunDiffered,
}

/// Worktree state recorded for a piece of knowledge after runs and pins.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct State {
    /// Definition source used when this state was adopted, including its exact storage class.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition_source: Option<crate::Derivation>,
    /// Last local observation of the adopted subject.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observation: Option<SubjectObservation>,
    /// Shared snapshot awaiting restoration in this worktree.
    #[serde(skip)]
    pub pending: Option<PendingSnapshot>,
    /// Only the publicly shared snapshot was recovered; local execution metadata is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<SnapshotIdSchema>")]
    pub shared_baseline: Option<ObjectId>,
    /// Generated subjects: the version adopted by the last successful run that wrote it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<ContentRecord>,
    /// Subject available to the command immediately before its last adoption.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_subject: Option<ContentRecord>,
    /// Locator values available as previous context when the last run began.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_locator: Option<BTreeMap<String, String>>,
    /// The last successful run of each command, by command name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub runs: BTreeMap<String, RunRecord>,
    /// The last failed attempt of each command (kept apart from its run record).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub failures: BTreeMap<String, FailedAttempt>,
    /// The pin of each manual evidence entry, by entry key.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pins: BTreeMap<String, PinRecord>,
    /// Whether the shared pin record cannot yet be opened in this worktree.
    #[serde(skip)]
    #[schemars(skip)]
    pub pins_locked: bool,
}

/// How a pending snapshot can be restored into the local worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingSource {
    /// Public plaintext snapshot, with optional public command inputs.
    Public {
        /// Public manifest of a shareable plaintext snapshot.
        snapshot: PublicSnapshot,
        /// Input versions used to produce this public snapshot, if any.
        run: Option<RunRecord>,
    },
    /// Confidential snapshot recoverable with the project key or exact dependency snapshots.
    Confidential(ConfidentialSnapshot),
}

/// A shared adoption record whose snapshot has yet to be restored locally.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingSnapshot {
    /// Worktree state identity derived from the evidence ID and adoption entry.
    pub lock_revision: ObjectId,
    /// Shared snapshot awaiting restoration.
    pub source: PendingSource,
}

/// A shared plaintext snapshot, with the kind needed to reconstruct it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PublicSnapshot {
    /// Digest of the root chunk manifest.
    #[schemars(with = "SnapshotIdSchema")]
    pub object: ObjectId,
    /// Digest of the public declaration that adopted the snapshot.
    #[schemars(with = "SnapshotIdSchema")]
    pub definition: ObjectId,
    /// The snapshot is a Merkle directory tree.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub directory: bool,
}

/// A confidential snapshot encrypted under a random DEK, wrapped for both project-key
/// holders and holders of the exact confidential dependency snapshots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConfidentialSnapshot {
    /// SHA-256 of the encrypted snapshot manifest (encrypted under a random DEK).
    #[schemars(with = "SnapshotIdSchema")]
    pub object: ObjectId,
    /// DEK wrapped under the project key (`ScopedKey::grant_body`), hex-encoded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_key_wrap: Option<String>,
    /// Salt + DEK wrapped under `dependency_key(salt, inputs)`, hex-encoded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inputs_wrap: Option<String>,
    /// Evidence IDs whose exact snapshots unlock `inputs_wrap` (sorted, unique).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<String>,
}

impl ConfidentialSnapshot {
    pub(crate) fn valid(&self) -> bool {
        let has_wrap = self.project_key_wrap.is_some() || self.inputs_wrap.is_some();
        let inputs_ok = match &self.inputs_wrap {
            Some(_) => {
                !self.inputs.is_empty()
                    && self.inputs.len() <= 256
                    && self.inputs.windows(2).all(|p| p[0] < p[1])
            }
            None => self.inputs.is_empty(),
        };
        has_wrap && inputs_ok
    }
}

impl State {
    /// Install only the producer observation that arrived with these bytes.
    /// Context left behind by a displaced local run belongs to that other version.
    pub(crate) fn restore_producer(&mut self, mut content: ContentRecord, run: Option<&RunRecord>) {
        self.previous_subject = run.and_then(|r| r.execution.as_ref()?.previous.clone());
        self.previous_locator = None;
        self.runs.clear();
        self.failures.clear();
        if let Some(run) = run {
            if let Some(execution) = &run.execution {
                content.command = Some(execution.command.clone());
            }
            if let Some(name) = &content.command {
                self.runs.insert(name.clone(), run.clone());
            }
        }
        self.content = Some(content);
    }

    /// The success that produced the adopted subject. Restored records can omit local run IDs.
    /// Other successes remain useful for command-specific context such as previous locators.
    pub(crate) fn adopted_run(&self, name: &str) -> Option<&RunRecord> {
        let content = self.content.as_ref()?;
        let run = self.runs.get(name)?;
        if content
            .command
            .as_deref()
            .is_some_and(|writer| writer != name)
            || content
                .run
                .as_ref()
                .zip(run.run.as_ref())
                .is_some_and(|(a, b)| a != b)
            || run.subject.is_some_and(|id| id != content.snapshot)
            || run
                .subject_storage
                .is_some_and(|storage| storage != content.storage)
            || run.execution.as_ref().is_some_and(|execution| {
                execution.command != name || execution.directory != content.directory
            })
        {
            return None;
        }
        Some(run)
    }

    /// Whether nothing has been recorded yet.
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

/// The storage class of a recorded version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotStorage {
    /// A plaintext snapshot.
    Plain,
    /// A snapshot encrypted by the local store.
    Encrypted,
}

impl From<SnapshotStorage> for evidence_ledger::objects::Storage {
    fn from(storage: SnapshotStorage) -> Self {
        match storage {
            SnapshotStorage::Plain => Self::Plain,
            SnapshotStorage::Encrypted => Self::Encrypted,
        }
    }
}

/// The adopted version of a generated subject.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContentRecord {
    /// Snapshot of the adopted content.
    #[schemars(with = "SnapshotIdSchema")]
    pub snapshot: ObjectId,
    /// Whether the adopted snapshot is a Merkle directory tree.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub directory: bool,
    /// Storage class of this snapshot.
    pub storage: SnapshotStorage,
    /// When the adopted content last changed.
    #[schemars(with = "TimestampSchema")]
    pub updated_at: Timestamp,
    /// The command that wrote it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// The run id that wrote it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
}

impl ContentRecord {
    pub(crate) fn object(&self) -> ObjectRef {
        snapshot_ref(self.snapshot, self.directory)
    }
}

/// Reconstitute the typed address from the two fields in the v1 encoding.
pub(crate) fn snapshot_ref(digest: ObjectId, directory: bool) -> ObjectRef {
    ObjectRef {
        digest,
        kind: if directory {
            ObjectKind::Tree
        } else {
            ObjectKind::Blob
        },
    }
}

/// Source and result of one execution. A later edit or pin can carry this
/// observation even when its own definition and parents have changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Execution {
    /// Digest of the exact definition text used at execution.
    #[schemars(with = "SnapshotIdSchema")]
    pub definition: ObjectId,
    /// Definition path used to resolve the subject and command directory.
    pub path: String,
    /// Producer that ran, independently of the current declaration.
    pub command: String,
    /// Kind of the result recorded in `RunRecord::subject`.
    pub directory: bool,
    /// Previous subject made available to this execution, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<ContentRecord>,
}

/// The last successful run of a command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunRecord {
    /// Run id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// When the run finished (the last successful check, even if nothing changed).
    #[schemars(with = "TimestampSchema")]
    pub at: Timestamp,
    /// Fingerprint of the command definition the run used.
    #[schemars(with = "SnapshotIdSchema")]
    pub fingerprint: ObjectId,
    /// Absent on older observations. Never inferred from the current declaration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution: Option<Box<Execution>>,
    /// The subject version the run wrote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<SnapshotIdSchema>")]
    pub subject: Option<ObjectId>,
    /// Storage class of the subject version written by the run, when recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject_storage: Option<SnapshotStorage>,
    /// The version of each input actually used, by input name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub inputs: BTreeMap<String, InputVersion>,
    /// Where the content came from (the evaluated `reproduce.locate` table).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub locator: BTreeMap<String, String>,
    /// Which parts of the subject rest on which parts of the inputs, when the command reports it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lineage: Option<Lineage>,
}

impl RunRecord {
    /// Historical objects needed to replay this execution after a later adoption.
    pub(crate) fn grounds(&self) -> impl Iterator<Item = ObjectRef> + '_ {
        self.inputs
            .values()
            .map(|v| snapshot_ref(v.snapshot, v.directory))
            .chain(
                self.execution
                    .iter()
                    .filter_map(|e| e.previous.as_ref().map(ContentRecord::object)),
            )
    }
}

/// The version of an input used by a run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InputVersion {
    /// Whether the captured subject is a Merkle directory tree.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub directory: bool,
    /// Resolved Ledger evidence id.
    pub id: String,
    /// Basename supplied in the input directory, independent of later moves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_name: Option<String>,
    /// Snapshot used.
    #[schemars(with = "SnapshotIdSchema")]
    pub snapshot: ObjectId,
    /// Storage class of this input snapshot (`None` means conservative/unknown).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storage: Option<SnapshotStorage>,
    /// Hash of the selected part, when the input selects one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<SnapshotIdSchema>")]
    pub fragment: Option<ObjectId>,
    /// The input names a fixed revision.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fixed: bool,
}

/// A part of one version, in bytes. Written as `START-END`, where `END` is not included.
///
/// The text form keeps a record readable through the tagged enum that shares it: `serde_json`
/// cannot buffer numbers there when `arbitrary_precision` is enabled.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String", extend("pattern" = "^[0-9]+-[0-9]+$"))]
pub struct ByteRange {
    /// First byte.
    pub start: usize,
    /// The byte after the last one.
    pub end: usize,
}

impl From<ByteRange> for String {
    fn from(range: ByteRange) -> Self {
        format!("{}-{}", range.start, range.end)
    }
}

impl TryFrom<String> for ByteRange {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        text.split_once('-')
            .and_then(|(start, end)| {
                let (start, end) = (start.parse().ok()?, end.parse().ok()?);
                (start <= end).then_some(Self { start, end })
            })
            .ok_or_else(|| format!("invalid byte range `{text}`"))
    }
}

impl From<std::ops::Range<usize>> for ByteRange {
    fn from(range: std::ops::Range<usize>) -> Self {
        Self {
            start: range.start,
            end: range.end,
        }
    }
}

/// What a command reported in `{lineage}`, located in the exact versions of the run.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Lineage {
    /// Inputs whose every influence on the subject is in `links`.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub complete: BTreeSet<String>,
    /// The parts of the subject the command described.
    pub links: Vec<LineageLink>,
}

/// A part of a subject and the parts of the inputs it rests on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LineageLink {
    /// The part of the subject (`None`: all of it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<ByteRange>,
    /// The parts of each input, by input name (`None`: all of it).
    pub from: BTreeMap<String, Option<Vec<ByteRange>>>,
}

/// A failed attempt of a command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FailedAttempt {
    /// Fingerprint of the attempted command and its resolved inputs, when recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<SnapshotIdSchema>")]
    pub basis: Option<ObjectId>,
    /// When the attempt finished.
    #[schemars(with = "TimestampSchema")]
    pub at: Timestamp,
    /// Run id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// What went wrong.
    pub message: String,
}

/// The pin of a manual evidence entry: the versions it was confirmed against.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PinRecord {
    /// When the pin was recorded.
    #[schemars(with = "TimestampSchema")]
    pub recorded_at: Timestamp,
    /// Who recorded it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recorded_by: Option<String>,
    /// Run id, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// Fingerprint of the normalized evidence entry declaration.
    #[schemars(with = "SnapshotIdSchema")]
    pub definition: ObjectId,
    /// The subject version and the hash of the covered range.
    pub content: PinnedContent,
    /// The covered text, as a hint for re-anchoring suggestions (short ranges only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<String>,
    /// The version of each referenced ground.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<PinnedReference>,
    /// What the queries of the entry selected.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub selected: BTreeSet<PinnedTarget>,
}

/// Evidence, or one of its manual entries, selected by a query.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct PinnedTarget {
    /// Ledger evidence id.
    pub id: String,
    /// Key of the manual entry (`None`: the evidence file itself).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
}

/// The subject side of a pin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PinnedContent {
    /// Whether the captured subject is a Merkle directory tree.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub directory: bool,
    /// Snapshot of the subject.
    #[schemars(with = "SnapshotIdSchema")]
    pub snapshot: ObjectId,
    /// Storage class of the subject snapshot (`None` means conservative/unknown).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storage: Option<SnapshotStorage>,
    /// Hash of the covered range.
    #[schemars(with = "SnapshotIdSchema")]
    pub fragment: ObjectId,
}

/// One pinned reference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PinnedReference {
    /// Whether the captured subject is a Merkle directory tree.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub directory: bool,
    /// Canonical reference key (`target[:path][@revision][#selector]`).
    pub key: String,
    /// Resolved Ledger evidence id of the referenced subject (when known).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_id: Option<String>,
    /// Snapshot of the referenced subject.
    #[schemars(with = "SnapshotIdSchema")]
    pub snapshot: ObjectId,
    /// Storage class of this referenced snapshot (`None` means conservative/unknown).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storage: Option<SnapshotStorage>,
    /// Hash of the selected part (when the reference has a selector or path).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<SnapshotIdSchema>")]
    pub fragment: Option<ObjectId>,
}

/// Result of a command run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    /// The run succeeded and adopted a new subject version.
    Changed,
    /// The run succeeded; the subject did not change.
    Unchanged,
    /// The run, a check, or adoption failed; previous records were kept.
    Failed,
}

impl RunStatus {
    /// Lowercase name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Changed => "changed",
            Self::Unchanged => "unchanged",
            Self::Failed => "failed",
        }
    }
}

impl fmt::Display for RunStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[test]
fn adopted_run_requires_agreement_on_every_known_fact() {
    let snapshot = ObjectId::of(b"same bytes");
    let other = ObjectId::of(b"other bytes");
    for (writer, written_by, last_run, subject, matches) in [
        ("a", Some("1"), Some("1"), snapshot, true),
        ("a", None, None, snapshot, true),
        ("a", None, Some("1"), snapshot, true),
        ("a", Some("1"), None, snapshot, true),
        ("b", None, None, snapshot, false),
        ("a", Some("1"), Some("2"), snapshot, false),
        ("a", Some("1"), Some("1"), other, false),
    ] {
        let content = ContentRecord {
            snapshot,
            directory: false,
            storage: SnapshotStorage::Plain,
            updated_at: Timestamp::UNIX_EPOCH,
            command: Some(writer.to_owned()),
            run: written_by.map(str::to_owned),
        };
        let run = RunRecord {
            run: last_run.map(str::to_owned),
            at: Timestamp::UNIX_EPOCH,
            fingerprint: ObjectId::of(b"command a"),
            execution: None,
            subject: Some(subject),
            subject_storage: Some(SnapshotStorage::Plain),
            inputs: BTreeMap::new(),
            locator: BTreeMap::new(),
            lineage: None,
        };
        let state = State {
            content: Some(content),
            runs: BTreeMap::from([("a".to_owned(), run)]),
            ..State::default()
        };
        assert_eq!(
            state.adopted_run("a").is_some(),
            matches,
            "writer={writer}, written_by={written_by:?}, last_run={last_run:?}, subject={subject}"
        );
    }
}
