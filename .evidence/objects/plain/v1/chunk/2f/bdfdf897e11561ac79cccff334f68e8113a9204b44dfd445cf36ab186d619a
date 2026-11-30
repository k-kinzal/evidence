use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Component, Path};

use evidence_ledger::{ObjectId, ObjectRoot, RecordLinks};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::Error;
use crate::attachments::{NamespacedLinks, ObjectLinks};
use crate::format::{self, document};
use crate::lockfile::Entry;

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

/// One immutable version of an evidence ID.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub(super) version: u32,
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
    /// Public evidence IDs required by the definition or snapshot.
    pub dependencies: BTreeSet<String>,
    /// Whether this version removes the definition.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
    /// The accepted subject cannot be restored by a peer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_only: Option<String>,
    #[serde(default, skip_serializing_if = "entry_empty")]
    pub(super) lock: Entry,
    /// Opaque public objects linked to this version, grouped by namespace.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attachments: NamespacedLinks,
    // Original unnamespaced links. Keep the wire key for immutable version IDs.
    #[serde(
        default,
        rename = "assessments",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub(super) legacy_attachments: ObjectLinks,
    /// Last common version for a conflict, if one exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(rename = "base")]
    pub ancestor: Option<ObjectId>,
    /// Unresolved fields. Candidate values and objects are in the parent records.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<String>,
}

fn entry_empty(entry: &Entry) -> bool {
    *entry == Entry::default()
}

impl Record {
    pub(super) fn linked_objects(&self, namespace: Option<&str>) -> Option<&ObjectLinks> {
        match namespace {
            None => Some(&self.legacy_attachments),
            Some(name) => self.attachments.get(name),
        }
    }

    pub(super) fn attachment_objects(&self) -> impl Iterator<Item = ObjectRoot> + '_ {
        self.attachments
            .values()
            .chain(std::iter::once(&self.legacy_attachments))
            .flat_map(BTreeMap::values)
            .map(|&id| ObjectRoot::plain(id, evidence_ledger::objects::ObjectKind::Blob))
    }

    pub(super) fn clear_attachments(&mut self) {
        self.attachments.clear();
        self.legacy_attachments.clear();
    }

    pub(super) fn new(id: String, path: String, definition: String) -> Self {
        Self {
            version: 1,
            id,
            line: MAIN.into(),
            branch: MAIN.into(),
            path,
            definition,
            kind: RecordKind::Define,
            parents: Vec::new(),
            at: None,
            author: None,
            dependencies: BTreeSet::new(),
            deleted: false,
            local_only: None,
            lock: Entry::default(),
            attachments: BTreeMap::new(),
            legacy_attachments: BTreeMap::new(),
            ancestor: None,
            conflicts: Vec::new(),
        }
    }
}

impl evidence_ledger::Record for Record {
    const RESERVED_NAMES: &'static [&'static str] = crate::layout::RESERVED_PATH_NAMES;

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
        let mut roots = self.lock.objects();
        roots.extend(self.attachment_objects());
        roots
    }

    fn path_alias(&self) -> Option<&str> {
        self.path.strip_suffix(".evid")
    }

    fn validate(&self) -> evidence_ledger::Result<()> {
        let invalid =
            || evidence_ledger::Error::Invalid(format!("invalid version record for `{}`", self.id));
        let path = Path::new(&self.path);
        if self.version != 1
            || !valid_evidence_id(&self.id)
            || self.attachments.keys().any(|key| !document::valid_id(key))
            || self.dependencies.iter().any(|id| !valid_evidence_id(id))
            || !portable_path(&self.path)
            || document::subject_path(path).is_none()
            || self.lock.plain.is_some() && self.lock.replay.is_some()
            || self.lock.public_run.as_ref().is_some_and(|run| {
                self.lock.plain.is_none()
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
        let parsed = format::parse(&self.definition, path);
        if let Some(member) = parsed.member {
            if !self.dependencies.contains(&member.member_of) {
                return Err(invalid());
            }
        } else if let Some(file) = parsed.file {
            if file.id != self.id
                || file
                    .subject
                    .as_ref()
                    .is_some_and(|subject| !portable_path(subject))
            {
                return Err(invalid());
            }
            let source = file.subject_writer().filter(|p| p.is_acquisition());
            if source.is_some()
                && (self.lock.plain.is_some()
                    || self.lock.replay.is_some()
                    || matches!(self.lock.pins, Some(crate::lockfile::Pins::Plain { .. })))
            {
                return Err(invalid());
            }
            if let Some(acquisition) = &self.lock.acquisition
                && !source.is_some_and(|p| {
                    p.name == acquisition.production
                        && !p.reconstruct.is_empty()
                        && p.locator.keys().eq(acquisition.locator.keys())
                })
            {
                return Err(invalid());
            }
        } else {
            return Err(invalid());
        }
        if let Some(crate::lockfile::Pins::Plain { claims }) = &self.lock.pins
            && (self.lock.plain.is_none()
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
        if let Some(replay) = &self.lock.replay
            && (replay.version != format::ReplayState::VERSION
                || replay.inputs.is_empty()
                || replay.inputs.len() > 256
                || replay.inputs.windows(2).any(|p| p[0] >= p[1])
                || replay
                    .inputs
                    .iter()
                    .any(|id| !self.dependencies.contains(id)))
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
