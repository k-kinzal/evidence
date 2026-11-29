//! Resolves the versions, files and selections that make up the evidence graph.

use crate::format::{ObjectId, RefVersion, SnapshotStorage};
use crate::snapshot::{ResolveError, Resolver, Version, disk_snapshot};
use crate::{Error, Pair, Result, status};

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
    pub fn subject(&self, id: &str, revision: RefVersion) -> Result<Subject<'_, 'a>> {
        let pair = self.resolver.ws.get(id);
        let version = match revision {
            RefVersion::Current => self
                .resolver
                .current(pair.ok_or_else(|| Error::NotFound(id.into()))?),
            RefVersion::Revision(revision) => self.resolver.fixed(pair, revision),
        }
        .map_err(|error| Error::Invalid(format!("`{id}`: {error}")))?;
        Ok(Subject {
            resolver: &self.resolver,
            version,
        })
    }

    /// Resolves the claim ranges and current freshness of a pair against the same reader.
    pub fn claims(&self, pair: &Pair) -> Vec<ClaimSelection> {
        status::evaluate_claims_at(&self.resolver, pair, self.now)
    }
}

/// A claim's resolved selection and freshness in its current version.
#[derive(Debug, Clone)]
pub struct ClaimSelection {
    /// Claim freshness, resolved citation revisions, and reasons.
    pub status: crate::ClaimStatus,
    /// The selected range, when it resolves.
    pub span: Option<span_select::Span>,
}

/// A resolved subject version.
pub struct Subject<'reader, 'project> {
    resolver: &'reader Resolver<'project>,
    version: Version,
}

impl std::fmt::Debug for Subject<'_, '_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Subject")
            .field("snapshot", &self.snapshot())
            .finish_non_exhaustive()
    }
}

impl Subject<'_, '_> {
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
        disk_snapshot(path) == Some(self.snapshot())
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
    fn walk_disk(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(rel) = path.strip_prefix(root) else {
                continue;
            };
            if !crate::snapshot::snapshot_filter(rel) {
                continue;
            }
            if path.is_dir() {
                walk_disk(root, &path, out);
            } else {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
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
        Version::Stored(id, _) => {
            let store = version.store(resolver.store);
            if store.kind(id) != Some(evidence_ledger::objects::ObjectKind::Tree) {
                return Ok(vec![None]);
            }
            walk_store(&store, id, "", &mut out)?;
        }
        Version::Captured { path, bytes, .. } => {
            if bytes.is_some() || path.is_file() {
                return Ok(vec![None]);
            }
            walk_disk(path, path, &mut out);
        }
    }
    out.sort();
    Ok(out.into_iter().map(Some).collect())
}
