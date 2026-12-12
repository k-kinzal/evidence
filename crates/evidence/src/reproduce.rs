//! Reproducing automatically generated knowledge from its recorded evidence.
//!
//! For automatically generated knowledge, the evidence is the generation method itself
//! (`[commands.<name>]`) and the recorded input versions (or `reproduce.locate` values).
//! Re-executing that method in an isolated workspace and comparing the resulting content ID
//! against the original verifies reproducibility without mutating the project.

use std::collections::BTreeMap;
use std::path::Path;

use evidence_ledger::objects::{ObjectId, hash_path_filtered};
use serde::Serialize;

use crate::error::{Error, Result};
use crate::exec::{self, RunContext, RunInput};
use crate::format::{FromRefs, KnowledgeOrigin};
use crate::layout::Layout;
use crate::snapshot::{Resolver, snapshot_filter};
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

    let ledger = layout.ledger();
    let mut version =
        ledger.accepted_head(&crate::history::current_line(layout)?, &knowledge.id)?;
    let mut adopted = None;
    while let Some(hash) = version {
        let record = ledger
            .record(hash)?
            .ok_or_else(|| Error::Invalid(format!("missing record {hash}")))?;
        let record = record.opened(layout)?.unwrap_or(record);
        version = record.parents.first().copied();
        let generated = record.kind == crate::history::RecordKind::Run;
        if adopted.is_none() || generated {
            adopted = Some(record);
        }
        if generated {
            break;
        }
    }
    let mut recorded_knowledge = knowledge.clone();
    if let Some(record) = &adopted {
        let path = layout.root().join(&record.path);
        let Some(file) = crate::format::parse(&record.definition, &path).file else {
            return Ok(non_reproducible(
                None,
                "recorded definition is unavailable".into(),
            ));
        };
        recorded_knowledge.subject_path = crate::workspace::subject_of(&path, &file)
            .unwrap_or_else(|| knowledge.subject_path.clone());
        recorded_knowledge.evid_path = path;
        recorded_knowledge.evid_rel.clone_from(&record.path);
        recorded_knowledge.source = record
            .derivation
            .clone()
            .map_or(DefinitionSource::File, DefinitionSource::Derived);
        recorded_knowledge.definition = file;
    }
    let knowledge = &recorded_knowledge;
    if knowledge.definition.origin() == KnowledgeOrigin::Written {
        return Ok(non_reproducible(
            None,
            "written subject has no automated generation method".into(),
        ));
    }
    let Some((entry, cmd_name, Some(cmd))) = knowledge.definition.subject_producer() else {
        return Ok(non_reproducible(
            None,
            "no command produces this subject".into(),
        ));
    };
    let prod_name = Some(cmd_name.to_owned());
    let state = knowledge.state();
    let Some(content) = &state.content else {
        return Ok(non_reproducible(
            prod_name,
            "no adopted snapshot has been recorded yet".into(),
        ));
    };
    let expected = content.snapshot;
    let run_record = state.adopted_run(cmd_name);
    if state.runs.contains_key(cmd_name) && run_record.is_none() {
        return Ok(non_reproducible(
            prod_name,
            "the recorded run does not match the adopted subject".into(),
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
        let locator = run_record.map(|r| &r.locator).filter(|l| !l.is_empty());
        let Some(locator) = locator else {
            return Ok(non_reproducible(
                prod_name,
                "recorded run has no locator values for reproduction".into(),
            ));
        };
        locators.clone_from(locator);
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
        let version = if let Some(recorded) = run_record.and_then(|r| r.inputs.get(&name)) {
            match resolver.stored(recorded.snapshot, recorded.storage, recorded.directory) {
                Ok(v) => v,
                Err(e) => {
                    return Ok(non_reproducible(
                        prod_name,
                        format!(
                            "recorded input `{name}` ({}) is unavailable: {e}",
                            recorded.snapshot.short()
                        ),
                    ));
                }
            }
        } else {
            match resolver.version_of(knowledge, input) {
                Ok(v) => v,
                Err(e) => {
                    return Ok(non_reproducible(
                        prod_name,
                        format!("input `{name}` is unavailable: {e}"),
                    ));
                }
            }
        };
        let target_knowledge = ws.resolve_ref(knowledge, input);
        let target_name = target_knowledge
            .and_then(|p| p.subject_path.file_name())
            .map_or_else(|| "input".to_owned(), |n| n.to_string_lossy().into_owned());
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
        let resolved_id = target_knowledge.map_or_else(|| input.target.clone(), |p| p.id.clone());
        run_inputs.push(RunInput {
            id: resolved_id,
            name,
            path,
            snapshot: version.snapshot().to_string(),
            storage: version.storage(),
            reference: input.clone(),
            fixed: input.is_fixed(),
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
    let mut prior = state.previous_subject.as_ref().map(|c| c.snapshot);
    if let Some(previous) = &state.previous_subject
        && (cmd.uses_previous_subject()
            || resolver
                .stored(
                    previous.snapshot,
                    Some(previous.storage),
                    previous.directory,
                )
                .is_ok())
    {
        let version = match resolver.stored(
            previous.snapshot,
            Some(previous.storage),
            previous.directory,
        ) {
            Ok(version) => version,
            Err(error) => {
                return Ok(non_reproducible(
                    prod_name,
                    format!("previous subject is unavailable: {error}"),
                ));
            }
        };
        version
            .read_store(store)
            .materialize_ref(version.object(), &subject)?;
    } else if let Some(parent) = adopted.as_ref().and_then(|r| r.parents.first()) {
        let previous = ledger.record(*parent)?;
        if let Some(plain) = previous.as_ref().and_then(|r| r.adoption.public_snapshot()) {
            let scratch = evidence_ledger::objects::Store::at(tmp.path().join("objects"));
            let kind = crate::plain::snapshot_kind(plain);
            let digest = layout
                .shared_objects()
                .restore_snapshot(&scratch, plain.object, kind)?;
            scratch.materialize_ref(
                evidence_ledger::objects::ObjectRef { kind, digest },
                &subject,
            )?;
            prior = Some(digest);
        }
    }
    let output = out_dir.join(file_name);
    let cache = tmp.path().join("cache");
    std::fs::create_dir(&cache).map_err(|e| Error::io(&cache, e))?;
    let root = tmp.path().join("project");
    copy_worktree(layout.root(), &root)?;
    if let Some(record) = adopted.as_ref().filter(|r| r.derivation.is_none()) {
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
        cache,
        context_file: tmp.path().join("context.json"),
        inputs: run_inputs,
        locators,
    };
    crate::update::write_context(
        &ctx,
        knowledge,
        cmd_name,
        run_record
            .and_then(|r| r.run.as_deref())
            .unwrap_or_default(),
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
    let actual = match hash_path_filtered(&output, &snapshot_filter) {
        Ok(id) => id,
        Err(e) => {
            return Ok(non_reproducible(
                prod_name,
                format!("cannot hash reproduced output: {e}"),
            ));
        }
    };
    let status = if actual == expected {
        Reproducibility::Reproduced { snapshot: actual }
    } else {
        Reproducibility::Mismatch { expected, actual }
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
