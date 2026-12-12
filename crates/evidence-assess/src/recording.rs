//! Issuing one report per subject and retaining precisely the revisions it names.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use evidence::format::{ObjectId, RefVersion, Reference};
use evidence::{Error, Knowledge, Project, RecordTransaction, SnapshotRef};

use crate::{AssessmentFile, VerifiedKnowledge};

/// Competing sidecars, subjects and definitions remain reserved even when unselected.
#[derive(Default)]
pub(crate) struct Destinations {
    owners: BTreeMap<PathBuf, Option<String>>,
    planned: BTreeSet<PathBuf>,
    adopted: BTreeSet<String>,
}

impl Destinations {
    pub(crate) fn new(knowledge: &[Knowledge]) -> Self {
        let mut paths = Self::default();
        for item in knowledge {
            paths.owners.insert(item.subject_path.clone(), None);
            paths.owners.insert(item.evid_path.clone(), None);
            paths
                .owners
                .entry(AssessmentFile::sidecar_path(item))
                .and_modify(|owner| *owner = None)
                .or_insert_with(|| Some(item.id.clone()));
        }
        paths
    }

    /// An anonymous document gets its identity on adoption. A rendered member depends on the
    /// template's identity even when the member itself has an explicit alias.
    pub(crate) fn check_owner(
        &mut self,
        project: &Project,
        knowledge: &Knowledge,
    ) -> evidence::Result<()> {
        let (owner, declared) = match knowledge.derivation() {
            Some(origin) => {
                let template = project.template(&origin.template)?;
                (&template.id, &template.each().id)
            }
            None => (&knowledge.id, &knowledge.definition.id),
        };
        if declared.is_none() && !self.adopted.contains(owner) {
            match project.version_log(owner, None, false) {
                Ok(_) => {
                    self.adopted.insert(owner.clone());
                }
                Err(Error::NotFound(_)) => {
                    return Err(Error::Conflict(format!(
                        "{}: adopt the anonymous definition or template with `evidence update` before recording",
                        knowledge.evid_rel
                    )));
                }
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    pub(crate) fn sidecar(
        &mut self,
        knowledge: &Knowledge,
    ) -> evidence::Result<Option<AssessmentFile>> {
        let path = AssessmentFile::sidecar_path(knowledge);
        self.reserve(&path, knowledge, Some(&knowledge.id))?;
        AssessmentFile::read_knowledge(knowledge)
    }

    pub(crate) fn export(&mut self, path: &Path, knowledge: &Knowledge) -> evidence::Result<()> {
        self.reserve(path, knowledge, None)?;
        AssessmentFile::read_for(path, knowledge)?;
        Ok(())
    }

    fn reserve(
        &mut self,
        path: &Path,
        knowledge: &Knowledge,
        owner: Option<&str>,
    ) -> evidence::Result<()> {
        let path = destination(path)?;
        if self
            .owners
            .get(&path)
            .is_some_and(|id| id.is_none() || id.as_deref() != owner)
            || path
                .ancestors()
                .skip(1)
                .any(|p| self.owners.contains_key(p))
            || !self.planned.insert(path.clone())
        {
            return Err(Error::Conflict(format!(
                "{}: conflicting assessment destination for `{}`. Use `--record` for project sidecars and a separate path for exports",
                path.display(),
                knowledge.id
            )));
        }
        Ok(())
    }
}

// Resolve any symlinked parent before comparing destinations. An export directory
// may not exist yet. Do not create it during preflight or follow a final symlink.
fn destination(path: &Path) -> evidence::Result<PathBuf> {
    let absolute = std::path::absolute(path).map_err(|source| Error::Io {
        path: path.to_owned(),
        source,
    })?;
    for parent in absolute.ancestors().skip(1) {
        match parent.canonicalize() {
            Ok(base) if base.is_dir() => {
                if let Ok(tail) = absolute.strip_prefix(parent)
                    && tail
                        .components()
                        .all(|part| matches!(part, std::path::Component::Normal(_)))
                {
                    return Ok(base.join(tail));
                }
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(source) => {
                return Err(Error::Io {
                    path: parent.to_owned(),
                    source,
                });
            }
            Ok(_) => break,
        }
    }
    Err(Error::Invalid(format!(
        "{} has no usable parent directory",
        path.display()
    )))
}

/// Keep the observed reference resolution, but recheck destinations in the current project.
/// An evaluator may have taken arbitrarily long.
pub(crate) fn issue(root: &Path, reports: &[(&Knowledge, VerifiedKnowledge)]) -> Result<()> {
    let mut current = Project::open(root)?;
    if reports.iter().any(|(_, report)| report.recorded.is_some()) {
        current.record(|tx| record(tx, reports))?;
    } else {
        let mut paths = Destinations::new(current.knowledge());
        for (knowledge, verified) in reports {
            if let Some(path) = &verified.output {
                paths.export(path, knowledge)?;
            }
        }
    }
    for (knowledge, verified) in reports {
        if let Some(path) = &verified.output {
            export(path, &knowledge.subject_path, &verified.report)?;
        }
    }
    Ok(())
}

fn record(
    tx: &mut RecordTransaction<'_>,
    reports: &[(&Knowledge, VerifiedKnowledge)],
) -> evidence::Result<()> {
    let mut paths = Destinations::new(tx.knowledge());
    for (observed, verified) in reports {
        let file = &verified.report;
        let current = tx.get(&observed.id).ok_or_else(|| {
            Error::Conflict(format!(
                "{}: report owner changed during verification",
                observed.subject_rel
            ))
        })?;
        let sidecar = AssessmentFile::sidecar_path(current);
        if current.id != observed.id
            || current.definition.definition_fingerprint() != file.definition
            || current.subject_path != observed.subject_path
            || Some(&sidecar) != verified.recorded.as_ref()
        {
            return Err(Error::Conflict(format!(
                "{}: evidence definition changed during verification",
                observed.id
            )));
        }
        paths.sidecar(current)?;
        if let Some(out) = &verified.output {
            paths.export(out, current)?;
        }
        let subject = tx.freeze_subject(&observed.id)?;
        if subject.snapshot != file.snapshot {
            return Err(Error::Conflict(format!(
                "{}: subject changed during verification",
                observed.id
            )));
        }
        let mut retained = vec![subject];
        let decisions = file
            .decision
            .iter()
            .flat_map(|d| &d.evidence)
            .flat_map(|entry| &entry.from)
            .map(|c| (&c.reference, Some(c.fragment)));
        let broad = file
            .coverage
            .iter()
            .flat_map(|c| &c.broad)
            .filter_map(|finding| finding.from.as_ref().map(|r| (r, None)));
        for (reference, digest) in decisions.chain(broad) {
            retained.push(cited_snapshot(tx, observed, current, reference, digest)?);
        }
        tx.retain_snapshots("assess", &observed.id, retained)?;
        tx.stage_file(&sidecar, file.to_toml()?.into_bytes())?;
    }
    Ok(())
}

/// Resolve the citation in the observed definition, even if its alias now points elsewhere.
fn cited_snapshot(
    tx: &RecordTransaction<'_>,
    observed: &Knowledge,
    current: &Knowledge,
    reference: &Reference,
    digest: Option<ObjectId>,
) -> evidence::Result<SnapshotRef> {
    let revision = reference
        .revision()
        .ok_or_else(|| Error::Invalid("expected a fixed citation".into()))?;
    let target = observed
        .resolve_target(reference.target())
        .unwrap_or_else(|| reference.target());
    let select = |id, version| tx.select_span(id, version, reference.path(), reference.selector());
    let (span, _) = match select(target, RefVersion::Revision(revision)) {
        Ok(span) => span,
        Err(stored) => {
            // A new source can have a temporary ID during inspection. Its current
            // resolution can supply bytes only if the snapshot and excerpt agree.
            let live = tx
                .get(target)
                .map(|k| k.id.as_str())
                .or_else(|| current.resolve_target(reference.target()))
                .ok_or_else(|| {
                    Error::Conflict(format!("{target}: cannot retain {revision} ({stored})"))
                })?;
            select(live, RefVersion::Current).map_err(|error| {
                Error::Conflict(format!(
                    "{target}: cannot retain {revision} ({stored}). Current selection failed ({error})"
                ))
            })?
        }
    };
    if span.snapshot != revision {
        return Err(Error::Conflict(format!(
            "{target}: evaluated citation {revision} is no longer available"
        )));
    }
    if digest.is_some_and(|expected| span.fragment != expected) {
        return Err(Error::Conflict(format!(
            "{target}: the cited excerpt does not match the evaluation at {revision}"
        )));
    }
    Ok(span.version())
}

fn export(path: &Path, subject: &Path, report: &AssessmentFile) -> Result<()> {
    let absolute = destination(path)?;
    let parent = absolute.parent().context("missing assessment directory")?;
    let mut exported = report.clone();
    exported.subject = if absolute.extension().is_some_and(|e| e == "asse")
        && absolute.with_extension("") == subject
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
            .unwrap_or_else(|| subject.to_owned());
        Some(relative.to_string_lossy().into_owned())
    };
    write_atomic(path, exported.to_toml()?.as_bytes())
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
