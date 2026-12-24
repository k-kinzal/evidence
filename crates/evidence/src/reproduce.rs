//! Reproducing automatically generated knowledge from its recorded evidence.
//!
//! For automatically generated knowledge, the evidence is the generation method itself
//! (`[commands.<name>]`) and the recorded input versions (or `reproduce.locate` values).
//! Re-executing that method in an isolated workspace and comparing the resulting content ID
//! against the original verifies reproducibility without mutating the project.

use std::collections::BTreeMap;
use std::path::Path;

use evidence_ledger::objects::{ObjectId, hash_path_ref};
use serde::Serialize;

use crate::error::{Error, Result};
use crate::exec::{self, RunContext, RunInput};
use crate::format::{FromRefs, KnowledgeOrigin};
use crate::history::{Record, RecordKind};
use crate::layout::Layout;
use crate::snapshot::{Resolver, Version, snapshot_filter};
use crate::state::{RunRecord, SnapshotStorage, snapshot_ref};
use crate::workspace::{DefinitionSource, Knowledge, Workspace};

/// Reproducibility of one piece of adopted knowledge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Reproducibility {
    /// Re-executing the recorded method produced byte-for-byte identical content.
    Reproduced {
        /// Verified content identity.
        snapshot: ObjectId,
    },
    /// Re-execution succeeded, but produced a different content identity.
    Mismatch {
        /// Recorded content identity.
        expected: ObjectId,
        /// Newly produced content identity.
        actual: ObjectId,
    },
    /// Knowledge cannot be reproduced (e.g., manually written subject, missing inputs,
    /// reproduce lifecycle without `reproduce.run`, or failed execution).
    NonReproducible {
        /// Why reproduction could not complete.
        reason: String,
    },
}

/// Reproduction result for a single piece of knowledge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KnowledgeReproduction {
    /// Evidence id.
    pub id: String,
    /// Command name, when applicable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Reproducibility verification status.
    #[serde(flatten)]
    pub status: Reproducibility,
}

/// Aggregate result of [`crate::Project::reproduce`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ReproductionReport {
    /// Reproduction results, one per piece of knowledge.
    pub results: Vec<KnowledgeReproduction>,
}

impl ReproductionReport {
    /// Whether any piece of knowledge produced a content mismatch.
    pub fn has_mismatches(&self) -> bool {
        self.results
            .iter()
            .any(|r| matches!(r.status, Reproducibility::Mismatch { .. }))
    }

    /// Whether all checked knowledge reproduced identically.
    pub fn all_reproduced(&self) -> bool {
        !self.results.is_empty()
            && self
                .results
                .iter()
                .all(|r| matches!(r.status, Reproducibility::Reproduced { .. }))
    }
}

pub(crate) fn reproduce(
    layout: &Layout,
    ws: &Workspace,
    knowledge: &[&Knowledge],
) -> Result<ReproductionReport> {
    let resolver = Resolver::for_inspection(ws);
    let mut results = Vec::with_capacity(knowledge.len());
    for knowledge in knowledge {
        results.push(reproduce_knowledge(layout, ws, &resolver, knowledge)?);
    }
    Ok(ReproductionReport { results })
}

/// Locate the source of the accepted execution. An adoption (especially a
/// revert) can name a definition quite different from its causal predecessor.
fn recorded_method(
    layout: &Layout,
    knowledge: &Knowledge,
    name: &str,
    run: &RunRecord,
) -> Result<Option<(Knowledge, Record)>> {
    let ledger = layout.ledger();
    let Some(head) = ledger.accepted_head(&crate::history::current_line(layout)?, &knowledge.id)?
    else {
        return Ok(None);
    };
    let Some(record) = ledger.record(head)? else {
        return Ok(None);
    };
    if record.deleted || record.needs_run || record.id != knowledge.id {
        return Ok(None);
    }
    let matches = |record: Record| -> Result<Option<(Knowledge, Record)>> {
        let record = record.opened(layout)?.unwrap_or(record);
        if let Some(execution) = &run.execution {
            if record.definition_revision() != Some(execution.definition)
                || record.path != execution.path
            {
                return Ok(None);
            }
        } else if !matches!(record.kind, RecordKind::Run | RecordKind::Resolve) {
            // Legacy observations lack a definition digest. Require an actual
            // producer record, the same fingerprint and a matching observation.
            return Ok(None);
        }
        let path = layout.root().join(&record.path);
        let Some(file) = crate::format::parse(&record.definition, &path).file else {
            return Ok(None);
        };
        let Some(subject_path) = crate::workspace::subject_of(&path, &file) else {
            return Ok(None);
        };
        let mut recorded = knowledge.clone();
        recorded.subject_path = subject_path;
        recorded.evid_path = path;
        recorded.evid_rel.clone_from(&record.path);
        recorded.source = record
            .derivation
            .clone()
            .map_or(DefinitionSource::File, DefinitionSource::Derived);
        recorded.definition = file;
        let Some((entry, cmd_name, Some(cmd))) = recorded.definition.subject_producer() else {
            return Ok(None);
        };
        if name != cmd_name {
            return Ok(None);
        }
        if run.execution.is_none() {
            let same_run = record.adoption.public_run().map_or_else(
                || record.at == Some(run.at),
                |other| {
                    other.at == run.at
                        && other.subject == run.subject
                        && other.inputs == run.inputs
                        && other.fingerprint == run.fingerprint
                },
            );
            if !same_run
                || crate::fingerprint::command(&recorded, entry, name, cmd, layout.root())
                    != run.fingerprint
            {
                return Ok(None);
            }
        }
        Ok(Some((recorded, record)))
    };
    if let Some(found) = matches(record)? {
        return Ok(Some(found));
    }
    // A pin, a definition-only edit, or a merge may carry the observation.
    // Search the stream across branches, never choosing by timestamp or parent order.
    let mut selected: Option<(Knowledge, Record)> = None;
    for (id, record) in ledger.records_for(&knowledge.id)?.iter() {
        if *id == head || !matches!(record.kind, RecordKind::Run | RecordKind::Resolve) {
            continue;
        }
        if let Some(found) = matches(record.clone())? {
            if run.execution.is_some() {
                return Ok(Some(found));
            }
            if selected.as_ref().is_some_and(|(_, prior)| {
                prior.definition != found.1.definition || prior.path != found.1.path
            }) {
                return Ok(None);
            }
            selected = Some(found);
        }
    }
    Ok(selected)
}

/// A fresh checkout may have the public chunks of an earlier input without a
/// materialized local copy. Only a typed match in the recorded stream qualifies.
fn recorded_version(
    layout: &Layout,
    resolver: &Resolver<'_>,
    id: &str,
    snapshot: ObjectId,
    storage: Option<SnapshotStorage>,
    directory: bool,
) -> Result<Version> {
    let error = match resolver.stored(snapshot, storage, directory) {
        Ok(version) => return Ok(version),
        Err(error) => Error::Invalid(error.to_string()),
    };
    if storage == Some(SnapshotStorage::Plain) && crate::format::document::valid_id(id) {
        for (_, record) in layout.ledger().records_for(id)?.iter() {
            if let Some(plain) = record.adoption.public_snapshot()
                && plain.directory == directory
                && crate::plain::snapshot_id(layout, plain).ok() == Some(snapshot)
            {
                return Version::from_public(layout, plain, snapshot_ref(snapshot, directory));
            }
        }
    }
    Err(error)
}

fn reproduce_knowledge(
    layout: &Layout,
    ws: &Workspace,
    resolver: &Resolver<'_>,
    knowledge: &Knowledge,
) -> Result<KnowledgeReproduction> {
    let non_reproducible = |command: Option<String>, reason: String| KnowledgeReproduction {
        id: knowledge.id.clone(),
        command,
        status: Reproducibility::NonReproducible { reason },
    };

    let state = knowledge.state();
    let Some(content) = &state.content else {
        let reason = if knowledge.definition.origin() == KnowledgeOrigin::Written {
            "written subject has no automated generation method"
        } else {
            "no adopted snapshot has been recorded yet"
        };
        return Ok(non_reproducible(
            knowledge
                .definition
                .subject_producer()
                .map(|(_, name, _)| name.to_owned()),
            reason.into(),
        ));
    };
    let prod_name = content.command.clone();
    let Some((name, run_record)) = prod_name
        .as_deref()
        .and_then(|name| Some((name, state.adopted_run(name)?)))
    else {
        return Ok(non_reproducible(
            prod_name,
            "no matching execution observation for the adopted subject".into(),
        ));
    };
    let Some((recorded, record)) = recorded_method(layout, knowledge, name, run_record)? else {
        return Ok(non_reproducible(
            prod_name,
            "recorded definition is unavailable or ambiguous".into(),
        ));
    };
    let knowledge = &recorded;
    let Some((entry, cmd_name, Some(cmd))) = knowledge.definition.subject_producer() else {
        return Ok(non_reproducible(
            prod_name,
            "no recorded command produces this subject".into(),
        ));
    };
    let expected = content.object();
    if run_record.subject != Some(expected.digest)
        || run_record.inputs.len() != entry.from.entries().len()
    {
        return Ok(non_reproducible(
            prod_name,
            "incomplete execution observation".into(),
        ));
    }

    let mut locators = BTreeMap::new();
    let spec = if let Some(repro) = &cmd.reproduce {
        if repro.run.is_empty() {
            return Ok(non_reproducible(
                prod_name,
                "command has no `reproduce.run` command".into(),
            ));
        }
        if run_record.locator.is_empty() || !run_record.locator.keys().eq(repro.locate.keys()) {
            return Ok(non_reproducible(
                prod_name,
                "recorded run has no matching locator values for reproduction".into(),
            ));
        }
        locators.clone_from(&run_record.locator);
        repro.exec_spec(cmd)
    } else {
        cmd.exec_spec()
    };

    let tmp = tempfile::tempdir().map_err(|e| Error::io("reproduce scratch", e))?;
    let store = ws.store();
    let mut read_only = exec::ReadOnlyInputs::default();
    let mut run_inputs = Vec::new();
    for (alias, input) in entry.from.entries() {
        let name = FromRefs::input_name(alias, input);
        let Some(recorded) = run_record.inputs.get(&name) else {
            return Ok(non_reproducible(
                prod_name,
                format!("missing recorded input `{name}`"),
            ));
        };
        let version = match recorded_version(
            layout,
            resolver,
            &recorded.id,
            recorded.snapshot,
            recorded.storage,
            recorded.directory,
        ) {
            Ok(version) => version,
            Err(e) => {
                return Ok(non_reproducible(
                    prod_name,
                    format!(
                        "recorded input `{name}` ({}) is unavailable: {e}",
                        recorded.snapshot.short()
                    ),
                ));
            }
        };
        if recorded.fixed != input.is_fixed()
            || input.revision().is_some_and(|r| r != recorded.snapshot)
            || resolver.fragment(&version, input.path(), input.selector()) != Ok(recorded.fragment)
        {
            return Ok(non_reproducible(
                prod_name,
                format!("inconsistent recorded input `{name}`"),
            ));
        }
        let target_name = recorded
            .file_name
            .as_deref()
            .or_else(|| {
                // Pre-existing observations did not store the materialized basename.
                ws.get(&recorded.id)?.subject_path.file_name()?.to_str()
            })
            .unwrap_or("input");
        if Path::new(target_name).file_name() != Some(std::ffi::OsStr::new(target_name)) {
            return Ok(non_reproducible(
                prod_name,
                format!("invalid recorded filename for `{name}`"),
            ));
        }
        let dir = tmp.path().join("inputs").join(&name);
        std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
        let materialized = dir.join(target_name);
        if let Err(e) = version
            .read_store(store)
            .materialize_ref(version.object(), &materialized)
        {
            return Ok(non_reproducible(
                prod_name,
                format!("cannot materialize input `{name}`: {e}"),
            ));
        }
        read_only.protect(&dir).map_err(|e| Error::io(&dir, e))?;
        let path = match input.path() {
            Some(inner) => materialized.join(inner),
            None => materialized,
        };
        run_inputs.push(RunInput {
            id: recorded.id.clone(),
            name,
            path,
            snapshot: version.snapshot().to_string(),
            storage: version.storage(),
            reference: input.clone(),
            fixed: recorded.fixed,
        });
    }

    let out_dir = tmp.path().join("out");
    std::fs::create_dir_all(&out_dir).map_err(|e| Error::io(&out_dir, e))?;
    let file_name = knowledge.subject_path.file_name().map_or_else(
        || "subject".to_owned(),
        |n| n.to_string_lossy().into_owned(),
    );
    let subject_dir = tmp.path().join("subject");
    std::fs::create_dir(&subject_dir).map_err(|e| Error::io(&subject_dir, e))?;
    let subject = subject_dir.join(&file_name);
    let previous = run_record
        .execution
        .as_ref()
        .map_or(state.previous_subject.as_ref(), |execution| {
            execution.previous.as_ref()
        });
    let prior = previous.map(|c| c.snapshot);
    if let Some(previous) = previous {
        match recorded_version(
            layout,
            resolver,
            &knowledge.id,
            previous.snapshot,
            Some(previous.storage),
            previous.directory,
        ) {
            Ok(version) => version
                .read_store(store)
                .materialize_ref(version.object(), &subject)?,
            Err(e) if cmd.uses_previous_subject() => {
                return Ok(non_reproducible(
                    prod_name,
                    format!("previous subject is unavailable: {e}"),
                ));
            }
            Err(_) => {}
        }
    } else if run_record.execution.is_none()
        && cmd.uses_previous_subject()
        && !record.parents.is_empty()
    {
        return Ok(non_reproducible(
            prod_name,
            "previous subject was not recorded".into(),
        ));
    }
    let output = out_dir.join(file_name);
    let cache = tmp.path().join("cache");
    std::fs::create_dir(&cache).map_err(|e| Error::io(&cache, e))?;
    let root = tmp.path().join("project");
    copy_worktree(layout.root(), &root)?;
    if record.derivation.is_none() {
        let path = root.join(&record.path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
        }
        std::fs::write(&path, &record.definition).map_err(|e| Error::io(&path, e))?;
    }
    let dir = root.join(
        Path::new(&knowledge.evid_rel)
            .parent()
            .unwrap_or(Path::new("")),
    );
    let ctx = RunContext {
        id: knowledge.id.clone(),
        root,
        dir,
        subject,
        output: output.clone(),
        lineage: tmp.path().join("lineage.jsonl"),
        cache,
        context_file: tmp.path().join("context.json"),
        inputs: run_inputs,
        locators,
    };
    crate::update::write_context(
        &ctx,
        knowledge,
        cmd_name,
        run_record.run.as_deref().unwrap_or_default(),
        prior,
        state.previous_locator.as_ref(),
    )
    .map_err(Error::Invalid)?;

    let timeout = layout.config().config.execution.timeout.map(|t| t.0);
    let mut spec = spec;
    let cwd;
    if let Some(template) = spec.cwd {
        cwd = match reproduction_cwd(&ctx, template, layout.root(), tmp.path()) {
            Ok(path) => path,
            Err(reason) => return Ok(non_reproducible(prod_name, reason)),
        };
        spec.cwd = Some(&cwd);
    }
    if let Err(err) = exec::run_spec(&ctx, spec, Some(&output), timeout) {
        return Ok(non_reproducible(
            prod_name,
            format!("re-execution failed: {err}"),
        ));
    }
    if !output.exists() || contains_symlink(&output) {
        return Ok(non_reproducible(
            prod_name,
            "re-execution did not produce a valid non-symlink output".into(),
        ));
    }
    let actual = match hash_path_ref(&output, &snapshot_filter) {
        Ok(id) => id,
        Err(e) => {
            return Ok(non_reproducible(
                prod_name,
                format!("cannot hash reproduced output: {e}"),
            ));
        }
    };
    let status = if actual == expected {
        Reproducibility::Reproduced {
            snapshot: actual.digest,
        }
    } else {
        Reproducibility::Mismatch {
            expected: expected.digest,
            actual: actual.digest,
        }
    };
    Ok(KnowledgeReproduction {
        id: knowledge.id.clone(),
        command: prod_name,
        status,
    })
}

/// Make relative project resources available without giving the command the live worktree.
fn copy_worktree(root: &Path, destination: &Path) -> Result<()> {
    use std::fs;
    let mut pending = vec![(root.to_owned(), destination.to_owned())];
    while let Some((source, copy)) = pending.pop() {
        fs::create_dir(&copy).map_err(|e| Error::io(&copy, e))?;
        for entry in fs::read_dir(&source).map_err(|e| Error::io(&source, e))? {
            let entry = entry.map_err(|e| Error::io(&source, e))?;
            let path = entry.path();
            if crate::layout::reserved_path_name(&entry.file_name())
                || destination.starts_with(&path)
            {
                continue;
            }
            let target = copy.join(entry.file_name());
            let kind = entry.file_type().map_err(|e| Error::io(&path, e))?;
            if kind.is_dir() {
                pending.push((path, target));
            } else if kind.is_file() {
                fs::copy(&path, target).map_err(|e| Error::io(&path, e))?;
            }
        }
    }
    Ok(())
}

fn contains_symlink(path: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return true;
    };
    if meta.is_symlink() {
        return true;
    }
    if meta.is_dir() {
        let Ok(entries) = std::fs::read_dir(path) else {
            return true;
        };
        for entry in entries.flatten() {
            if contains_symlink(&entry.path()) {
                return true;
            }
        }
    }
    false
}

/// Resolve the working directory inside the private workspace, including absolute project paths.
fn reproduction_cwd(
    ctx: &RunContext,
    template: &str,
    project: &Path,
    scratch: &Path,
) -> std::result::Result<String, String> {
    let canonical = |path: &Path| {
        path.canonicalize()
            .map_err(|e| format!("{}: {e}", path.display()))
    };
    let requested = canonical(&ctx.dir.join(ctx.expand(template)?))?;
    let scratch = canonical(scratch)?;
    let path = if requested.starts_with(&scratch) {
        requested
    } else {
        let relative = requested
            .strip_prefix(project)
            .map_err(|_| "working directory is outside the reproduction workspace".to_owned())?;
        canonical(&ctx.root.join(relative))?
    };
    // The command expands cwd along with its other templates. Quote literal braces in this path.
    Ok(path.to_string_lossy().replace('{', "{{").replace('}', "}}"))
}
