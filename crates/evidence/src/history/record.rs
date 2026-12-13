use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Component, Path};

use evidence_ledger::confidentiality::Envelope;
use evidence_ledger::{ObjectId, ObjectRoot, RecordLinks};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::Error;
use crate::adoption::{AcceptedSubject, SharedContent};
use crate::derived::{NamespacedLinks, ObjectLinks};
use crate::format::{self, document};
use crate::state;

pub(super) use evidence_ledger::fs::{read_bounded as read, write_once as put};
pub(super) use evidence_ledger::{MAIN, MAX_RECORD, valid_name};

/// Why a version was recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordKind {
    /// A definition was changed.
    Define,
    /// A command's result was adopted.
    Run,
    /// A hand-edited subject or its evidence entries were pinned.
    Pin,
    /// A branch or concurrent versions were combined.
    Merge,
    /// Concurrent changes require resolution.
    Conflict,
    /// A conflict was resolved.
    Resolve,
    /// An earlier version was adopted again.
    Revert,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LocatedSource {
    pub(crate) command: String,
    pub(crate) locator: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) proof: Option<crate::replay::SnapshotProof>,
}

impl LocatedSource {
    pub(crate) fn matches(
        &self,
        producer: Option<(&format::EvidenceEntry, &str, Option<&format::Command>)>,
    ) -> bool {
        producer.is_some_and(|(_, name, cmd)| {
            name == self.command
                && cmd.is_some_and(|c| {
                    c.can_reacquire()
                        && c.reproduce
                            .as_ref()
                            .is_some_and(|r| r.locate.keys().eq(self.locator.keys()))
                })
        })
    }
}

/// Public header fields authenticated by the record's confidentiality envelope.
#[derive(Serialize)]
struct PublicHeader<'a> {
    version: u32,
    id: &'a str,
    line: &'a str,
    branch: &'a str,
    parents: &'a [ObjectId],
    kind: RecordKind,
    at: Option<Timestamp>,
    author: Option<&'a str>,
    path: &'a str,
    dependencies: &'a BTreeSet<String>,
    deleted: bool,
    local_only: Option<&'a str>,
    ancestor: Option<ObjectId>,
    conflicts: &'a [String],
    needs_run: bool,
}

#[derive(Deserialize, Serialize)]
struct DefinitionPayload(
    String,
    AcceptedSubject,
    #[serde(default, skip_serializing_if = "Option::is_none")] Option<crate::Derivation>,
);

/// One immutable version of an evidence ID.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub(super) version: u32,
    /// The merged definition needs a new execution observation.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub needs_run: bool,
    /// Evidence ID.
    pub id: String,
    /// Immutable branch identifier.
    pub line: String,
    /// Human-readable branch name.
    pub branch: String,
    /// Direct causal predecessors of this version.
    pub parents: Vec<ObjectId>,
    /// Why the version was recorded.
    pub kind: RecordKind,
    /// Self-reported time, absent on automatic merges.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Timestamp>,
    /// Self-reported author.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// Path of the evidence definition within the project.
    pub path: String,
    /// Grounds for the definition, protected together with the definition text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub derivation: Option<crate::Derivation>,
    /// Public evidence definition.
    pub definition: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) envelope: Option<Envelope>,
    /// Public evidence IDs required by the definition or snapshot.
    pub dependencies: BTreeSet<String>,
    /// Whether this version removes the definition.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
    /// The accepted subject cannot be restored by a peer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_only: Option<String>,
    #[serde(default, skip_serializing_if = "entry_empty")]
    pub(crate) adoption: AcceptedSubject,
    /// Opaque derived records linked to this version, grouped by namespace.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub derived: NamespacedLinks,
    /// Last common version for a conflict, if one exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(rename = "base")]
    pub ancestor: Option<ObjectId>,
    /// Unresolved fields. Candidate values and objects are in the parent records.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<String>,
}

fn entry_empty(entry: &AcceptedSubject) -> bool {
    *entry == AcceptedSubject::default()
}

pub(super) const RECORD_VERSION: u32 = 1;
pub(super) const EXTERNAL_SUBJECT: &str = "the subject path is local to its author";

impl Record {
    /// Identifies the exact opened definition independently of the adopted result.
    /// A participant without access to the definition cannot test guessed plaintexts.
    pub fn definition_revision(&self) -> Option<ObjectId> {
        (!self.locked()).then(|| ObjectId::of(self.definition.as_bytes()))
    }

    pub(super) fn locked(&self) -> bool {
        self.envelope.is_some() && self.definition.is_empty()
    }

    fn public_header(&self) -> PublicHeader<'_> {
        PublicHeader {
            version: self.version,
            id: &self.id,
            line: &self.line,
            branch: &self.branch,
            parents: &self.parents,
            kind: self.kind,
            at: self.at,
            author: self.author.as_deref(),
            path: &self.path,
            dependencies: &self.dependencies,
            deleted: self.deleted,
            local_only: self.local_only.as_deref(),
            ancestor: self.ancestor,
            conflicts: &self.conflicts,
            needs_run: self.needs_run,
        }
    }

    pub(crate) fn opened(&self, layout: &crate::layout::Layout) -> crate::Result<Option<Self>> {
        let Some(envelope) = self.envelope.as_ref().filter(|_| self.locked()) else {
            return Ok(None);
        };
        let Some(key) = layout.definition_key(false)? else {
            return Ok(None);
        };
        let Some(DefinitionPayload(definition, adoption, derivation)): Option<DefinitionPayload> =
            envelope.open(&key, &self.public_header())?
        else {
            return Ok(None);
        };
        let mut result = self.clone();
        result.derivation = derivation;
        result.definition = definition;
        result.adoption = adoption;
        evidence_ledger::Record::validate(&result)?;
        Ok(Some(result))
    }

    pub(super) fn for_publication(mut self, layout: &crate::layout::Layout) -> crate::Result<Self> {
        if self.locked() {
            return Err(Error::Conflict(format!(
                "{} requires its project key",
                self.id
            )));
        }
        evidence_ledger::Record::validate(&self)?;
        self.version = RECORD_VERSION;
        self.envelope = None;
        let doc = document::definition_in(&self.definition)
            .ok_or_else(|| Error::Invalid("invalid definition".into()))?;
        let requested_encrypted = doc
            .get("visibility")
            .and_then(toml::Value::as_str)
            .map(|vis| vis != "public");
        // A template is written by hand: its input is a structural dependency, not content.
        // A derived definition is as public as the input snapshot it was rendered from.
        let public_grounds = self.dependencies.is_empty()
            || doc.contains_key("each")
            || self.derivation.as_ref().is_some_and(|origin| {
                origin.storage == state::SnapshotStorage::Plain
                    && self
                        .dependencies
                        .iter()
                        .all(|id| *id == origin.template || *id == origin.input)
            });
        let public_root = public_grounds
            && !requested_encrypted
                .unwrap_or_else(|| layout.config().config.store.encryption_enabled());
        let published_plain = self.adoption.public_snapshot().is_some_and(|plain| {
            serde_json::to_vec(&doc).is_ok_and(|bytes| plain.definition == ObjectId::of(&bytes))
        });
        let private = self
            .derivation
            .as_ref()
            .is_some_and(|origin| origin.storage == crate::SnapshotStorage::Encrypted)
            || !public_root
                && !published_plain
                && !matches!(
                    self.adoption.located().and_then(|a| a.proof.as_ref()),
                    Some(crate::replay::SnapshotProof::Public { .. })
                );
        if private {
            // Clear any stale public snapshot references when upgrading to confidential.
            if matches!(self.adoption.content, Some(SharedContent::Public { .. })) {
                self.adoption.content = None;
            }
            if matches!(
                self.adoption.pins,
                Some(crate::adoption::Pins::Plain { .. })
            ) {
                self.adoption.pins = None;
            }
            let key = layout.definition_key(true)?.ok_or_else(|| {
                Error::Invalid("missing project key for private definition".into())
            })?;
            let header = self.public_header();
            let payload = DefinitionPayload(
                self.definition.clone(),
                self.adoption.clone(),
                self.derivation.clone(),
            );
            let envelope = if self.kind == RecordKind::Merge && self.at.is_none() {
                Envelope::seal_merge(&key, &header, &payload)?
            } else {
                Envelope::seal(&key, &header, &payload)?
            };
            self.envelope = Some(envelope);
        }
        Ok(self)
    }

    pub(super) fn linked_objects(&self, namespace: Option<&str>) -> Option<&ObjectLinks> {
        match namespace {
            None => None,
            Some(name) => self.derived.get(name),
        }
    }

    pub(super) fn derived_objects(&self) -> impl Iterator<Item = ObjectRoot> + '_ {
        self.derived
            .values()
            .flat_map(BTreeMap::values)
            .map(|&id| ObjectRoot::public(id, evidence_ledger::objects::ObjectKind::Blob))
    }

    pub(super) fn clear_derived(&mut self) {
        self.derived.clear();
    }

    pub(super) fn new(id: String, path: String, definition: String) -> Self {
        Self {
            version: RECORD_VERSION,
            needs_run: false,
            id,
            line: MAIN.into(),
            branch: MAIN.into(),
            path,
            definition,
            derivation: None,
            envelope: None,
            kind: RecordKind::Define,
            parents: Vec::new(),
            at: None,
            author: None,
            dependencies: BTreeSet::new(),
            deleted: false,
            local_only: None,
            adoption: AcceptedSubject::default(),
            derived: BTreeMap::new(),
            ancestor: None,
            conflicts: Vec::new(),
        }
    }
}

impl evidence_ledger::Record for Record {
    const RESERVED_NAMES: &'static [&'static str] = crate::layout::RESERVED_PATH_NAMES;

    fn wire(&self) -> std::borrow::Cow<'_, Self> {
        if self.envelope.is_some() && !self.definition.is_empty() {
            let mut wire = self.clone();
            wire.definition.clear();
            wire.derivation = None;
            wire.adoption.executable = None;
            if !matches!(wire.adoption.content, Some(SharedContent::Confidential(_))) {
                wire.adoption.content = None;
            }
            if matches!(
                wire.adoption.pins,
                Some(crate::adoption::Pins::Plain { .. })
            ) {
                wire.adoption.pins = None;
            }
            std::borrow::Cow::Owned(wire)
        } else {
            std::borrow::Cow::Borrowed(self)
        }
    }

    fn links(&self) -> RecordLinks<'_> {
        RecordLinks {
            id: &self.id,
            branch: &self.branch,
            line: &self.line,
            parents: &self.parents,
            ancestor: self.ancestor,
            path: &self.path,
            dependencies: &self.dependencies,
        }
    }

    fn objects(&self) -> Vec<ObjectRoot> {
        let mut roots = self.adoption.objects();
        roots.extend(self.derived_objects());
        roots
    }

    fn path_alias(&self) -> Option<&str> {
        self.path.strip_suffix(".evid")
    }

    fn validate_wire(&self) -> evidence_ledger::Result<()> {
        let invalid =
            || evidence_ledger::Error::Invalid(format!("invalid version record for `{}`", self.id));
        let path = Path::new(&self.path);
        if self.version != RECORD_VERSION
            || self.derivation.as_ref().is_some_and(|d| {
                d.key.is_empty()
                    || d.member_id() != self.id
                    || !self.dependencies.contains(&d.template)
                    || !self.dependencies.contains(&d.input)
            })
            || !document::valid_id(&self.id)
            || self.derived.keys().any(|key| !document::valid_id(key))
            || self.dependencies.iter().any(|id| !document::valid_id(id))
            || !portable_path(&self.path)
            || document::subject_path(path).is_none()
            || self.adoption.public_run().is_some_and(|run| {
                run.subject.is_none()
                    || run.run.is_some()
                    || !run.locator.is_empty()
                    || run.subject_storage != Some(state::SnapshotStorage::Plain)
                    || run.execution.as_ref().is_some_and(|execution| {
                        !document::valid_id(&execution.command)
                            || !portable_path(&execution.path)
                            || self
                                .adoption
                                .public_snapshot()
                                .is_none_or(|s| s.directory != execution.directory)
                            || execution.previous.as_ref().is_some_and(|c| {
                                c.storage != state::SnapshotStorage::Plain || c.run.is_some()
                            })
                    })
                    || run.inputs.values().any(|input| {
                        input.storage != Some(state::SnapshotStorage::Plain)
                            || !(input.fixed && input.id == self.id
                                || self.dependencies.contains(&input.id))
                    })
            })
            || (self.kind == RecordKind::Conflict) == self.conflicts.is_empty()
            || self.kind == RecordKind::Conflict && self.parents.len() < 2
        {
            return Err(invalid());
        }
        if let Some(replay) = self.adoption.confidential()
            && (!replay.valid()
                || replay
                    .inputs
                    .iter()
                    .any(|id| !self.dependencies.contains(id)))
        {
            return Err(invalid());
        }
        if self.locked() {
            if matches!(
                self.adoption.content,
                Some(SharedContent::Public { .. } | SharedContent::Located(_))
            ) || matches!(
                self.adoption.pins,
                Some(crate::adoption::Pins::Plain { .. })
            ) {
                return Err(invalid());
            }
            return Ok(());
        }
        Ok(())
    }

    fn validate(&self) -> evidence_ledger::Result<()> {
        self.validate_wire()?;
        if self.locked() {
            return Ok(());
        }
        let invalid =
            || evidence_ledger::Error::Invalid(format!("invalid version record for `{}`", self.id));
        let path = Path::new(&self.path);
        let parsed = format::parse(&self.definition, path);
        if parsed.template.is_some() {
            // A template has no subject: its records carry only its definition.
            return if self.adoption.has_snapshot() {
                Err(invalid())
            } else {
                Ok(())
            };
        }
        let Some(file) = parsed.file else {
            return Err(invalid());
        };
        if file.subject.as_ref().is_some_and(|subject| {
            subject_relative(path, subject).is_none()
                && self.local_only.as_deref() != Some(EXTERNAL_SUBJECT)
        }) {
            return Err(invalid());
        }
        let producer = file.subject_producer();
        if self.kind == RecordKind::Run
            && let Some(execution) = self
                .adoption
                .public_run()
                .and_then(|run| run.execution.as_ref())
            && (self.definition_revision() != Some(execution.definition)
                || self.path != execution.path
                || producer.is_none_or(|(_, name, _)| name != execution.command))
        {
            return Err(invalid());
        }
        let has_reproduce = producer
            .and_then(|(_, _, cmd)| cmd)
            .is_some_and(format::Command::has_reproduce);
        if has_reproduce
            && (self.adoption.has_snapshot()
                || matches!(
                    self.adoption.pins,
                    Some(crate::adoption::Pins::Plain { .. })
                ))
        {
            return Err(invalid());
        }
        if let Some(located) = self.adoption.located()
            && !located.matches(producer)
        {
            return Err(invalid());
        }
        if let Some(crate::adoption::Pins::Plain { claims }) = &self.adoption.pins
            && (self.adoption.public_snapshot().is_none()
                || claims.values().any(|pin| {
                    pin.anchor.is_some()
                        || pin.recorded_by.is_some()
                        || pin.run.is_some()
                        || pin.content.storage != Some(state::SnapshotStorage::Plain)
                        || pin
                            .evidence
                            .iter()
                            .any(|r| r.storage != Some(state::SnapshotStorage::Plain))
                }))
        {
            return Err(invalid());
        }
        Ok(())
    }
}

/// Resolve a declaration relative to its sidecar, keeping every component inside the project.
pub(crate) fn subject_relative(sidecar: &Path, subject: &str) -> Option<std::path::PathBuf> {
    let mut path = sidecar.parent()?.to_owned();
    for part in subject.split('/') {
        match part {
            "." => {}
            ".." if path.pop() => {}
            name if portable_path(name) => path.push(name),
            _ => return None,
        }
    }
    portable_path(path.to_str()?).then_some(path)
}

pub(super) fn portable_path(path: &str) -> bool {
    evidence_ledger::portable_path(path)
        && Path::new(path).components().all(|part| {
            matches!(part, Component::Normal(name) if !crate::layout::reserved_path_name(name))
        })
}

pub(super) fn invalid_json(error: serde_json::Error) -> Error {
    Error::io("distributed record", io::Error::from(error))
}

#[cfg(test)]
#[path = "tests/record.rs"]
mod tests;
