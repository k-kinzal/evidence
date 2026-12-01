use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Component, Path};

use evidence_ledger::{ObjectId, ObjectRoot, RecordLinks};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::Error;
use crate::adoption::AcceptedSubject;
use crate::attachments::{NamespacedLinks, ObjectLinks};
use crate::format::{self, document};

pub(super) use evidence_ledger::fs::{read_bounded as read, write_once as put};
pub(super) use evidence_ledger::{MAIN, MAX_RECORD, valid_name};

/// Why a version was recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordKind {
    /// A definition was changed.
    Define,
    /// A production's result was adopted.
    Run,
    /// A hand-edited subject or its claims were pinned.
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
pub(crate) struct Acquisition {
    pub(crate) production: String,
    pub(crate) locator: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) proof: Option<crate::replay::AcquisitionProof>,
}

impl Acquisition {
    pub(super) fn matches(&self, writer: Option<&format::Production>) -> bool {
        writer.is_some_and(|p| {
            p.is_acquisition()
                && p.name == self.production
                && !p.reconstruct.is_empty()
                && p.locator.keys().eq(self.locator.keys())
        })
    }
}

/// Project-key encryption of private fields. Public routing links stay in the record header.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DefinitionEnvelope {
    key: ObjectId,
    ciphertext: String,
}

/// Address of a production observation. A confidential observation is authenticated
/// with the project key before its contents or digests can be inspected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservationRef {
    /// Shared manifest address of the observation body.
    pub object: ObjectId,
    /// Whether the observation body needs the project key.
    pub sealed: bool,
}

impl ObservationRef {
    pub(super) fn root(self) -> ObjectRoot {
        if self.sealed {
            ObjectRoot::replay(self.object)
        } else {
            ObjectRoot::plain(self.object, evidence_ledger::objects::ObjectKind::Blob)
        }
    }
}

/// One immutable version of an evidence ID.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub(super) version: u32,
    /// Observation selected by this adoption, independently of the chosen definition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observation: Option<ObservationRef>,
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
    /// Public evidence definition.
    pub definition: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) envelope: Option<DefinitionEnvelope>,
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
    /// Opaque public objects linked to this version, grouped by namespace.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attachments: NamespacedLinks,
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

    fn envelope_context(&self) -> Vec<u8> {
        [
            b"evidence-definition/v1\0".as_slice(),
            self.id.as_bytes(),
            b"\0",
            self.path.as_bytes(),
        ]
        .concat()
    }

    pub(crate) fn opened(&self, layout: &crate::layout::Layout) -> crate::Result<Option<Self>> {
        let Some(envelope) = self.envelope.as_ref().filter(|_| self.locked()) else {
            return Ok(None);
        };
        let Some(key) = layout
            .definition_key(false)?
            .filter(|key| key.id() == envelope.key)
        else {
            return Ok(None);
        };
        let bytes = hex::decode(&envelope.ciphertext)
            .map_err(|_| Error::Invalid("invalid definition ciphertext".into()))?;
        let clear = key
            .open(&self.envelope_context(), &bytes)
            .map_err(|error| Error::io(&self.path, error))?;
        let (definition, adoption): (String, AcceptedSubject) =
            serde_json::from_slice(&clear).map_err(invalid_json)?;
        let mut result = self.clone();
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
        let record = &mut self;
        record.version = 2;
        record.envelope = None;
        let doc = document::definition_in(&record.definition)
            .ok_or_else(|| Error::Invalid("invalid definition".into()))?;
        let encryption = doc
            .get("storage")
            .and_then(|s| s.get("encryption"))
            .and_then(toml::Value::as_bool);
        let public_root = record.dependencies.is_empty()
            && !encryption.unwrap_or_else(|| layout.config().config.store.encryption_enabled());
        let published_plain = record.adoption.plain.is_some_and(|plain| {
            serde_json::to_vec(&doc).is_ok_and(|bytes| plain.definition == ObjectId::of(&bytes))
        });
        let private = doc.get("version").and_then(toml::Value::as_integer) == Some(2)
            && !public_root
            && !published_plain
            && !matches!(
                record
                    .adoption
                    .acquisition
                    .as_ref()
                    .and_then(|a| a.proof.as_ref()),
                Some(crate::replay::AcquisitionProof::Public { .. })
            );
        if private {
            let key = layout.definition_key(true)?.ok_or_else(|| {
                Error::Invalid("missing project key for private definition".into())
            })?;
            let clear = zeroize::Zeroizing::new(
                serde_json::to_vec(&(&record.definition, &record.adoption))
                    .map_err(invalid_json)?,
            );
            let sealed = key
                .seal(&record.envelope_context(), &clear)
                .map_err(|e| Error::io(&record.path, e))?;
            record.envelope = Some(DefinitionEnvelope {
                key: key.id(),
                ciphertext: hex::encode(sealed),
            });
        }
        Ok(self)
    }

    pub(super) fn linked_objects(&self, namespace: Option<&str>) -> Option<&ObjectLinks> {
        match namespace {
            None => None,
            Some(name) => self.attachments.get(name),
        }
    }

    pub(super) fn attachment_objects(&self) -> impl Iterator<Item = ObjectRoot> + '_ {
        self.attachments
            .values()
            .flat_map(BTreeMap::values)
            .map(|&id| ObjectRoot::plain(id, evidence_ledger::objects::ObjectKind::Blob))
    }

    pub(super) fn clear_attachments(&mut self) {
        self.attachments.clear();
    }

    pub(super) fn new(id: String, path: String, definition: String) -> Self {
        Self {
            version: 2,
            needs_run: false,
            observation: None,
            id,
            line: MAIN.into(),
            branch: MAIN.into(),
            path,
            definition,
            envelope: None,
            kind: RecordKind::Define,
            parents: Vec::new(),
            at: None,
            author: None,
            dependencies: BTreeSet::new(),
            deleted: false,
            local_only: None,
            adoption: AcceptedSubject::default(),
            attachments: BTreeMap::new(),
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
            wire.adoption.acquisition = None;
            wire.adoption.plain = None;
            wire.adoption.public_run = None;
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
        roots.extend(self.observation.map(ObservationRef::root));
        roots.extend(self.attachment_objects());
        roots
    }

    fn path_alias(&self) -> Option<&str> {
        self.path.strip_suffix(".evid")
    }

    fn validate_wire(&self) -> evidence_ledger::Result<()> {
        let invalid =
            || evidence_ledger::Error::Invalid(format!("invalid version record for `{}`", self.id));
        let path = Path::new(&self.path);
        if self.version != 2
            || !valid_evidence_id(&self.id)
            || self.attachments.keys().any(|key| !document::valid_id(key))
            || self.dependencies.iter().any(|id| !valid_evidence_id(id))
            || !portable_path(&self.path)
            || document::subject_path(path).is_none()
            || self.adoption.plain.is_some() && self.adoption.replay.is_some()
            || self.adoption.public_run.as_ref().is_some_and(|run| {
                self.adoption.plain.is_none()
                    || run.subject.is_none()
                    || run.run.is_some()
                    || run.claims.is_some()
                    || !run.locator.is_empty()
                    || run.subject_storage != Some(format::SnapshotStorage::Plain)
                    || run.inputs.values().any(|input| {
                        input.storage != Some(format::SnapshotStorage::Plain)
                            || !self.dependencies.contains(&input.id)
                    })
            })
            || (self.kind == RecordKind::Conflict) == self.conflicts.is_empty()
            || self.kind == RecordKind::Conflict && self.parents.len() < 2
        {
            return Err(invalid());
        }
        if let Some(replay) = &self.adoption.replay
            && (!replay.valid()
                || replay
                    .inputs
                    .iter()
                    .any(|id| !self.dependencies.contains(id)))
        {
            return Err(invalid());
        }
        if self.locked() {
            if self.version != 2
                || self.adoption.plain.is_some()
                || self.adoption.public_run.is_some()
                || self.adoption.acquisition.is_some()
                || matches!(
                    self.adoption.pins,
                    Some(crate::adoption::Pins::Plain { .. })
                )
            {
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
        if let Some(member) = parsed.member {
            if !self.dependencies.contains(&member.member_of) {
                return Err(invalid());
            }
        } else if let Some(file) = parsed.file {
            if file.id != self.id
                || file.subject.as_ref().is_some_and(|subject| {
                    subject_relative(path, subject).is_none()
                        && self.local_only.as_deref() != Some(EXTERNAL_SUBJECT)
                })
            {
                return Err(invalid());
            }
            let source = file.subject_writer().filter(|p| p.is_acquisition());
            if source.is_some()
                && (self.adoption.plain.is_some()
                    || self.adoption.replay.is_some()
                    || matches!(
                        self.adoption.pins,
                        Some(crate::adoption::Pins::Plain { .. })
                    ))
            {
                return Err(invalid());
            }
            if let Some(acquisition) = &self.adoption.acquisition
                && !acquisition.matches(source)
            {
                return Err(invalid());
            }
        } else {
            return Err(invalid());
        }
        if let Some(crate::adoption::Pins::Plain { claims }) = &self.adoption.pins
            && (self.adoption.plain.is_none()
                || claims.values().any(|pin| {
                    pin.anchor.is_some()
                        || pin.recorded_by.is_some()
                        || pin.run.is_some()
                        || pin.content.storage != Some(format::SnapshotStorage::Plain)
                        || pin
                            .evidence
                            .iter()
                            .any(|r| r.storage != Some(format::SnapshotStorage::Plain))
                }))
        {
            return Err(invalid());
        }
        Ok(())
    }
}

fn valid_evidence_id(id: &str) -> bool {
    document::valid_id(id)
        || id.split_once('#').is_some_and(|(parent, member)| {
            document::valid_id(parent)
                && !member.is_empty()
                && member.len() <= 256
                && !member.chars().any(char::is_control)
        })
}

/// Resolve a declaration relative to its sidecar, keeping every component inside the project.
pub(super) fn subject_relative(sidecar: &Path, subject: &str) -> Option<std::path::PathBuf> {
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
