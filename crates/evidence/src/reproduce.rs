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
use crate::format::{ContentMode, FromRefs};
use crate::layout::Layout;
use crate::snapshot::{Resolver, snapshot_filter};
use crate::workspace::{Pair, Workspace};

/// Outcome of attempting to reproduce one pair's adopted knowledge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum ReproductionOutcome {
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
    /// Knowledge cannot be reproduced (e.g., manual/editable subject, missing inputs,
    /// reproduce lifecycle without `reproduce.run`, or failed execution).
    NonReproducible {
        /// Why reproduction could not complete.
        reason: String,
    },
}

/// Reproduction result for a single pair.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PairReproduction {
    /// Evidence id.
    pub id: String,
    /// Command name, when applicable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub production: Option<String>,
    /// Reproduction outcome.
    #[serde(flatten)]
    pub outcome: ReproductionOutcome,
}

/// Aggregate result of [`crate::Project::reproduce`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ReproductionReport {
    /// Per-pair reproduction outcomes.
    pub results: Vec<PairReproduction>,
}

impl ReproductionReport {
    /// Whether any pair produced a content mismatch.
    pub fn has_mismatches(&self) -> bool {
        self.results
            .iter()
            .any(|r| matches!(r.outcome, ReproductionOutcome::Mismatch { .. }))
    }

    /// Whether every checked pair reproduced identically.
    pub fn all_reproduced(&self) -> bool {
        !self.results.is_empty()
            && self
                .results
                .iter()
                .all(|r| matches!(r.outcome, ReproductionOutcome::Reproduced { .. }))
    }
}

pub(crate) fn reproduce(
    layout: &Layout,
    ws: &Workspace,
    pairs: &[&Pair],
) -> Result<ReproductionReport> {
    let resolver = Resolver::for_inspection(ws);
    let mut results = Vec::with_capacity(pairs.len());
    for pair in pairs {
        results.push(reproduce_pair(layout, ws, &resolver, pair)?);
    }
    Ok(ReproductionReport { results })
}

fn reproduce_pair(
    layout: &Layout,
    ws: &Workspace,
    resolver: &Resolver<'_>,
    pair: &Pair,
) -> Result<PairReproduction> {
    let non_reproducible = |production: Option<String>, reason: String| PairReproduction {
        id: pair.id.clone(),
        production,
        outcome: ReproductionOutcome::NonReproducible { reason },
    };

    if pair.file.content_mode() == ContentMode::Editable {
        return Ok(non_reproducible(
            None,
            "editable subject has no automated generation method".into(),
        ));
    }
    let Some((entry, cmd_name, Some(cmd))) = pair.file.subject_producer() else {
        return Ok(non_reproducible(
            None,
            "no command produces this subject".into(),
        ));
    };
    let prod_name = Some(cmd_name.to_owned());
    let state = pair.file.state();
    let Some(content) = &state.content else {
        return Ok(non_reproducible(
            prod_name,
            "no adopted snapshot has been recorded yet".into(),
        ));
    };
    let expected = content.snapshot;
    let run_record = state.runs.get(cmd_name);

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
            match resolver.version_of(pair, input) {
                Ok(v) => v,
                Err(e) => {
                    return Ok(non_reproducible(
                        prod_name,
                        format!("input `{name}` is unavailable: {e}"),
                    ));
                }
            }
        };
        let target_pair = ws.resolve_ref(pair, input);
        let target_name = target_pair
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
        let path = match input.path() {
            Some(inner) => materialized.join(inner),
            None => materialized,
        };
        let resolved_id = target_pair.map_or_else(|| input.target.clone(), |p| p.id.clone());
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
    let file_name = pair.subject_path.file_name().map_or_else(
        || "subject".to_owned(),
        |n| n.to_string_lossy().into_owned(),
    );
    let output = out_dir.join(file_name);
    let ctx = RunContext {
        id: pair.id.clone(),
        root: layout.root().to_path_buf(),
        dir: pair.evid_dir().to_path_buf(),
        subject: tmp.path().join("subject"),
        output: output.clone(),
        cache: layout.cache_dir(&pair.id),
        context_file: tmp.path().join("context.json"),
        inputs: run_inputs,
        locators,
    };
    let context_body = serde_json::json!({
        "id": pair.id,
        "command": cmd_name,
        "reproduce": true,
        "inputs": ctx.inputs,
    });
    if let Ok(bytes) = serde_json::to_vec_pretty(&context_body) {
        let _ = std::fs::write(&ctx.context_file, bytes);
    }

    let timeout = layout.config().config.execution.timeout.map(|t| t.0);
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
    let outcome = if actual == expected {
        ReproductionOutcome::Reproduced { snapshot: actual }
    } else {
        ReproductionOutcome::Mismatch { expected, actual }
    };
    Ok(PairReproduction {
        id: pair.id.clone(),
        production: prod_name,
        outcome,
    })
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
