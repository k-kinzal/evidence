//! Removing evidence definitions from the worktree.

use std::collections::BTreeSet;
use std::path::Path;

use jiff::Timestamp;
use serde::Serialize;

use crate::adoption::AdoptedSubjects;
use crate::error::{Error, Result};
use crate::history::Worktree;
use crate::layout::Layout;
use crate::workspace::{Knowledge, Workspace};
use evidence_ledger::journal::Transaction;

/// Result of [`crate::Project::remove`].
#[derive(Debug, Clone, Serialize)]
pub struct Removed {
    /// Evidence id.
    pub id: String,
    /// Removed files.
    pub files: Vec<String>,
    /// Dependents that now reference a missing evidence.
    pub orphaned: Vec<String>,
    /// Subject left in place because it lies outside the project.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kept_outside: Option<String>,
}

/// Removes a piece of knowledge. Refuses when other evidence uses its current version (an input or a
/// claim reference without a fixed revision) unless `force`; references to fixed revisions
/// keep working from the object store and do not block.
pub(crate) fn remove(
    layout: &Layout,
    cwd: &Path,
    target: &str,
    keep_subject: bool,
    force: bool,
    now: Timestamp,
) -> Result<Removed> {
    let _lock = layout.lock()?;
    let layout = &layout.writable()?;
    layout.journal().recover()?;
    let ws = Workspace::load(layout)?;
    let knowledge = ws.select(layout, cwd, &[target.to_owned()])?;
    let [knowledge] = knowledge.as_slice() else {
        return Err(Error::Invalid(format!(
            "`{target}` matches {} subjects; name one id",
            knowledge.len()
        )));
    };
    if let Some(origin) = &knowledge.derivation() {
        return Err(Error::Usage(format!(
            "`{}` is rendered by template `{}`; remove item `{}` from its input instead",
            knowledge.id, knowledge.evid_rel, origin.key
        )));
    }
    let dependents: Vec<String> = ws
        .current_dependents(&knowledge.id)
        .into_iter()
        .map(|p| p.id.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if !dependents.is_empty() && !force {
        return Err(Error::Invalid(format!(
            "`{}` is used by {}; pass --force to remove it anyway",
            knowledge.id,
            dependents.join(", ")
        )));
    }
    let mut tx = layout.journal().begin("remove")?;
    let mut lock = AdoptedSubjects::load(layout)?;
    let mut work = Worktree::open(layout)?;
    let (files, kept_outside) = stage_delete(
        layout,
        knowledge,
        keep_subject,
        now,
        &mut work,
        &mut lock,
        &mut tx,
    )?;

    tx.commit()?;
    Ok(Removed {
        id: knowledge.id.clone(),
        files,
        orphaned: dependents,
        kept_outside,
    })
}

fn stage_delete(
    layout: &Layout,
    knowledge: &Knowledge,
    keep_subject: bool,
    now: Timestamp,
    work: &mut Worktree<'_>,
    lock: &mut AdoptedSubjects,
    tx: &mut Transaction,
) -> Result<(Vec<String>, Option<String>)> {
    let mut files = Vec::new();
    files.push(knowledge.evid_rel.clone());
    let kept_outside = (knowledge.outside_project && knowledge.subject_path.exists())
        .then(|| knowledge.subject_path.display().to_string());
    let subject = (!keep_subject && !knowledge.outside_project && knowledge.subject_path.exists())
        .then_some(knowledge.subject_path.as_path());
    if subject.is_some_and(|path| !crate::replay::safe_subject(layout.root(), path)) {
        return Err(Error::Invalid(format!(
            "unsafe subject path {}",
            knowledge.subject_path.display()
        )));
    }
    let text = std::fs::read_to_string(&knowledge.evid_path)
        .map_err(|e| Error::io(&knowledge.evid_path, e))?;
    work.stage_definition(
        crate::history::DefinitionRevision {
            id: &knowledge.id,
            path: &knowledge.evid_path,
            text: &text,
            dependencies: knowledge.dependencies().into_iter().collect(),
        },
        true,
        now,
        tx,
    )?;
    lock.stage_remove(layout, tx, &knowledge.id)?;
    tx.stage_delete(&knowledge.evid_path);
    if let Some(subject) = subject {
        crate::snapshot::check_replaceable(subject)?;
        tx.stage_delete(subject);
        files.push(knowledge.subject_rel.clone());
    }
    Ok((files, kept_outside))
}
