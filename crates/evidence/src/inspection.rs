//! Resolves the versions, files and selections that make up the evidence graph.

use crate::format::{ObjectId, RefVersion};
use crate::snapshot::{ResolveError, Resolver, Version, disk_object};
use crate::state::SnapshotStorage;
use crate::{Error, Knowledge, Result, status};

/// A reader that reuses resolved versions across subjects and citations.
pub struct Inspection<'a> {
    resolver: Resolver<'a>,
    now: jiff::Timestamp,
}

impl std::fmt::Debug for Inspection<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Inspection").finish_non_exhaustive()
    }
}

impl<'a> Inspection<'a> {
    pub(crate) fn new(ws: &'a crate::workspace::Workspace, now: jiff::Timestamp) -> Self {
        Self {
            resolver: Resolver::for_inspection(ws),
            now,
        }
    }

    /// Resolves a current or fixed subject, with its storage and bytes from the same version.
    pub fn subject(&self, id: &str, revision: RefVersion) -> Result<SubjectSnapshot<'_, 'a>> {
        let knowledge = self.resolver.ws.get(id);
        let version = match revision {
            RefVersion::Current => self
                .resolver
                .current(knowledge.ok_or_else(|| Error::NotFound(id.into()))?),
            RefVersion::Revision(revision) => self.resolver.fixed(knowledge, revision),
        }
        .map_err(|error| Error::Invalid(format!("`{id}`: {error}")))?;
        Ok(SubjectSnapshot {
            resolver: &self.resolver,
            version,
        })
    }

    /// Captures the live working copy, including manual changes to a generated subject.
    /// The returned bytes and version are frozen together for presentation.
    pub fn working_subject(&self, id: &str) -> Result<SubjectSnapshot<'_, 'a>> {
        let knowledge = self
            .resolver
            .ws
            .get(id)
            .ok_or_else(|| Error::NotFound(id.into()))?;
        if knowledge.definition.origin() == crate::format::KnowledgeOrigin::Written {
            return self.subject(id, RefVersion::Current);
        }
        let class = knowledge
            .state
            .as_ref()
            .and_then(|s| s.content.as_ref())
            .map_or(crate::state::SnapshotStorage::Encrypted, |c| c.storage);
        let version = crate::snapshot::capture(&knowledge.subject_path, id, class)
            .map_err(|e| Error::Invalid(e.to_string()))?;
        Ok(SubjectSnapshot {
            resolver: &self.resolver,
            version,
        })
    }

    /// Reads the confirmed passage of a citation, applying the recorded access class and selector.
    pub fn pinned_excerpt(
        &self,
        citation: &crate::ReferenceStatus,
        public_only: bool,
    ) -> Result<Option<String>> {
        let Some(id) = citation.pinned_snapshot else {
            return Ok(None);
        };
        if public_only && citation.pinned_storage != Some(SnapshotStorage::Plain) {
            return Ok(None);
        }
        let version = self
            .resolver
            .stored(id, citation.pinned_storage, citation.pinned_directory)
            .map_err(|e| Error::Invalid(e.to_string()))?;
        self.excerpt(citation, version, public_only)
    }

    fn excerpt(
        &self,
        citation: &crate::ReferenceStatus,
        version: Version,
        public_only: bool,
    ) -> Result<Option<String>> {
        let subject = SubjectSnapshot {
            resolver: &self.resolver,
            version,
        };
        if public_only && subject.storage() != Some(SnapshotStorage::Plain) {
            return Ok(None);
        }
        let text = subject.text(citation.reference.path())?;
        match citation.reference.selector() {
            Some(selector) => selector
                .extract(&text)
                .map(|s| Some(s.to_owned()))
                .map_err(|e| Error::Invalid(e.to_string())),
            None => Ok(Some(text)),
        }
    }

    /// Resolves the confirmed and current passages of each citation against one reader.
    /// Each result retains the typed reference and version identities when a passage
    /// cannot be read. Set `public_only` to withhold non-public excerpt text.
    pub fn citations<'s>(
        &self,
        claim: &'s crate::ClaimStatus,
        public_only: bool,
    ) -> Vec<CitationView<'s>> {
        claim
            .references
            .iter()
            .map(|reference| {
                let confirmed = self.pinned_excerpt(reference, public_only);
                let current = match reference.reference.version() {
                    RefVersion::Current => self
                        .resolver
                        .ws
                        .get(&reference.id)
                        .ok_or_else(|| ResolveError::UnknownEvidence(reference.id.clone()))
                        .and_then(|p| self.resolver.current(p)),
                    RefVersion::Revision(rev) => self
                        .resolver
                        .fixed(self.resolver.ws.get(&reference.id), rev),
                }
                .map_err(|e| Error::Invalid(e.to_string()))
                .and_then(|version| self.excerpt(reference, version, public_only));
                CitationView {
                    reference,
                    confirmed,
                    current,
                }
            })
            .collect()
    }

    /// Resolves the claim ranges and current freshness of a piece of knowledge against the same reader.
    pub fn claims(&self, knowledge: &Knowledge) -> Vec<ClaimSelection> {
        status::evaluate_claims_at(&self.resolver, knowledge, self.now)
    }

    /// Entries of `knowledge`, claims and the method that generates it alike, that are marked
    /// `unreliable` or rest on an entry that is.
    pub fn unreliable(&self, knowledge: &Knowledge) -> Vec<crate::UnreliableEntry> {
        self.resolver.reliability().entries(knowledge)
    }
}

/// One citation, its version identities and the selected text at both observations.
#[derive(Debug)]
pub struct CitationView<'s> {
    /// Resolution metadata, including the confirmed and currently resolved snapshots.
    pub reference: &'s crate::ReferenceStatus,
    /// Confirmed passage, if recorded and permitted.
    pub confirmed: Result<Option<String>>,
    /// Current passage, if available and permitted.
    pub current: Result<Option<String>>,
}

/// A claim's resolved selection and freshness in its current version.
#[derive(Debug, Clone)]
pub struct ClaimSelection {
    /// Claim freshness, resolved citation revisions, and reasons.
    pub status: crate::ClaimStatus,
    /// The selected range, when it resolves.
    pub span: Option<span_select::Span>,
}

/// A resolved subject version snapshot.
pub struct SubjectSnapshot<'reader, 'project> {
    resolver: &'reader Resolver<'project>,
    version: Version,
}

impl std::fmt::Debug for SubjectSnapshot<'_, '_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SubjectSnapshot")
            .field("snapshot", &self.snapshot())
            .finish_non_exhaustive()
    }
}

impl SubjectSnapshot<'_, '_> {
    /// Content identity of the entire subject.
    pub fn snapshot(&self) -> ObjectId {
        self.version.snapshot()
    }

    /// Storage class of the resolved version, when known.
    pub fn storage(&self) -> Option<SnapshotStorage> {
        self.version.storage()
    }

    /// Whether the given path has the bytes of this version.
    pub fn matches_path(&self, path: &std::path::Path) -> bool {
        std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file() || m.is_dir())
            && disk_object(path) == Some(self.version.object())
    }

    /// Reads one file from exactly this snapshot.
    pub fn bytes(&self, path: Option<&str>) -> Result<Vec<u8>> {
        self.resolver
            .bytes(&self.version, path)
            .map_err(|e| Error::Invalid(e.to_string()))
    }

    /// Reads the text of one file of the subject.
    pub fn text(&self, path: Option<&str>) -> Result<String> {
        self.resolver
            .text(&self.version, path)
            .map_err(|error| match error {
                ResolveError::NotText(_) => Error::NonTextSubject(error.to_string()),
                other => Error::Invalid(other.to_string()),
            })
    }

    /// Files of the version. A single-file subject is represented by one `None`.
    pub fn files(&self) -> Result<Vec<Option<String>>> {
        files_of(self.resolver, &self.version)
    }
}

/// Files of a version: `[None]` for a file, the sorted paths of a directory.
fn files_of(resolver: &Resolver<'_>, version: &Version) -> Result<Vec<Option<String>>> {
    fn walk_store(
        store: &evidence_ledger::objects::Store,
        id: &ObjectId,
        prefix: &str,
        out: &mut Vec<String>,
    ) -> Result<()> {
        let tree = store
            .read_tree(id)
            .map_err(|e| Error::Invalid(e.to_string()))?;
        for entry in tree.entries() {
            let path = format!("{prefix}{}", entry.name);
            if entry.kind == evidence_ledger::objects::EntryKind::Tree {
                walk_store(store, &entry.id, &format!("{path}/"), out)?;
            } else {
                out.push(path);
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    match version {
        Version::Stored(_, _) | Version::Frozen(_, _) => {
            let object = version.object();
            let store = version.read_store(resolver.store);
            if object.kind != evidence_ledger::objects::ObjectKind::Tree {
                return Ok(vec![None]);
            }
            walk_store(&store, &object.digest, "", &mut out)?;
        }
        Version::Captured { .. } => return Ok(vec![None]),
    }
    out.sort();
    Ok(out.into_iter().map(Some).collect())
}

/// Core's read-only view of a piece of knowledge: its definition, state, status, and direct relationships.
#[derive(Debug, Clone, serde::Serialize)]
pub struct KnowledgeView {
    /// Evidence id.
    pub id: String,
    /// Project-relative definition address. Addresses of template-rendered definitions are logical.
    pub evid: String,
    /// Subject path relative to the project root.
    pub subject: String,
    /// Subject format.
    pub format: crate::format::Format,
    /// Grounds of a definition rendered by a template.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub derivation: Option<crate::Derivation>,
    /// Definition as understood by Core.
    pub definition: crate::format::Definition,
    /// Loaded worktree state for this knowledge, if any has been recorded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<crate::state::State>,
    /// Current freshness status.
    pub status: crate::KnowledgeStatus,
    /// Direct dependencies of this knowledge.
    pub dependencies: Vec<crate::Edge>,
    /// Knowledge that depends on this one, with the relation they use.
    pub dependents: Vec<crate::Edge>,
    /// Whether a produced subject on disk differs from its adopted snapshot.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub working_differs: bool,
}

impl KnowledgeView {
    /// Returns the loaded worktree state, or an empty default.
    pub fn state(&self) -> crate::state::State {
        self.state.clone().unwrap_or_default()
    }

    pub(crate) fn new(
        ws: &crate::workspace::Workspace,
        knowledge: &Knowledge,
        now: jiff::Timestamp,
    ) -> Self {
        let status = status::status(ws, knowledge, now);
        let working_differs = knowledge.definition.origin()
            == crate::format::KnowledgeOrigin::Generated
            && knowledge
                .state
                .as_ref()
                .and_then(|s| s.content.as_ref())
                .is_some_and(|c| disk_object(&knowledge.subject_path) != Some(c.object()));
        let dependents = ws
            .dependents(&knowledge.id)
            .iter()
            .flat_map(|d| {
                d.edges()
                    .into_iter()
                    .filter(|e| e.id == knowledge.id)
                    .map(|e| crate::Edge {
                        id: d.id.clone(),
                        ..e
                    })
            })
            .collect();
        Self {
            id: knowledge.id.clone(),
            evid: knowledge.evid_rel.clone(),
            subject: knowledge.subject_rel.clone(),
            format: knowledge.format(),
            derivation: knowledge.derivation().cloned(),
            definition: knowledge.definition.evidence_definition(),
            state: knowledge.state.clone(),
            status,
            dependencies: knowledge.edges(),
            dependents,
            working_differs,
        }
    }
}
