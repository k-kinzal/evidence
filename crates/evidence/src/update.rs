//! Plans and runs automated commands and adopts their results for `evidence update`.
//!
//! Each run reads every input from the object store, capturing editable inputs first, and
//! records the versions the command read. A single journal transaction adopts the new
//! subject and run record after schema check, optional verification, and locator evaluation.
//! A failed run records only the failed attempt.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use evidence_ledger::objects::ObjectId;
use jiff::Timestamp;
use serde::Serialize;

use crate::adoption::AdoptedSubjects;
use crate::error::{Error, Result};
use crate::exec::{self, RunContext, RunInput};
use crate::fingerprint;
use crate::format::{Command, KnowledgeOrigin, Diagnostic, EvidenceEntry, FromRefs, document};
use crate::state::{ContentRecord, FailedAttempt, InputVersion, RunRecord, RunStatus};
use crate::layout::Layout;
use crate::snapshot::{ResolveError, Resolver, Version, disk_snapshot, snapshot_filter};
use crate::status::command_reasons;
use crate::storage_policy;
use crate::subject_schema;
use crate::workspace::{Node, Pair, Workspace};

/// Options of [`crate::Project::update`].
#[derive(Debug, Clone, Default)]
pub struct UpdateOptions {
    /// Ids or paths to update. Empty means the whole project (only commands with a reason
    /// to run).
    pub targets: Vec<String>,
    /// Run every selected command regardless of refresh interval and freshness, using any
    /// fixed input revisions declared in the definition.
    pub force: bool,
    /// Do not re-run dependents outside the selection; only report them.
    pub isolated: bool,
    /// Print the plan without running anything.
    pub dry_run: bool,
    /// Parallelism (defaults to the config, then the number of CPUs).
    pub jobs: Option<usize>,
}

/// A reason to run a command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RunReason {
    /// Stable code: `requested`, `forced`, `due`, `never-run`, `production-changed`,
    /// `input-changed`, `storage-changed`, `output-missing`, `modified`.
    pub code: String,
    /// Explanation.
    pub message: String,
}

impl RunReason {
    fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_owned(),
            message: message.into(),
        }
    }
}

/// What a run did to the subject.
#[derive(Debug, Clone, Serialize)]
pub struct ContentChange {
    /// Whether the adopted version changed.
    pub changed: bool,
    /// The adopted version after the run.
    pub snapshot: String,
    /// The adopted version before the run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous: Option<String>,
}

/// An input as a run used it.
#[derive(Debug, Clone, Serialize)]
pub struct InputUsed {
    /// Input name.
    pub name: String,
    /// Resolved Ledger evidence id.
    pub id: String,
    /// Snapshot read.
    pub snapshot: String,
    /// Hash of the selected part.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fragment: Option<String>,
    /// The reference names a fixed revision.
    pub fixed: bool,
}

/// What happened to one command run.
#[derive(Debug, Clone, Serialize)]
pub struct RunReport {
    /// Evidence id.
    pub id: String,
    /// Command name.
    pub command: String,
    /// Why it ran.
    pub reasons: Vec<RunReason>,
    /// Result (`None` in a dry run).
    pub status: Option<RunStatus>,
    /// Run id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// Subject result.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<ContentChange>,
    /// Inputs as used.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<InputUsed>,
    /// Error.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Duration.
    pub duration_ms: u64,
}

/// A selected pair that was not run, and why.
#[derive(Debug, Clone, Serialize)]
pub struct Skipped {
    /// Evidence id.
    pub id: String,
    /// Stable code: `nothing-to-run`, `locked-snapshot`.
    pub code: String,
    /// Explanation.
    pub message: String,
}

/// Result of [`crate::Project::update`].
#[derive(Debug, Clone, Default, Serialize)]
pub struct UpdateReport {
    /// Whether this was a dry run.
    pub dry_run: bool,
    /// Runs in execution order.
    pub runs: Vec<RunReport>,
    /// Pairs whose current inputs or references changed in this update but that did not run
    /// (their manual evidence entries may need a new pin).
    pub affected: Vec<String>,
    /// Selected pairs that were not run.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<Skipped>,
    /// Records received from configured peers.
    #[serde(skip_serializing_if = "is_zero")]
    pub fetched: usize,
    /// Incoming changes and distributed worktree problems.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub distributed: Vec<crate::history::SyncIssue>,
    /// Accepted snapshots recovered during this update.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub restored: Vec<String>,
    /// Problems found while discovering and validating definitions in scope.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde passes a reference.
fn is_zero(value: &usize) -> bool {
    *value == 0
}

impl UpdateReport {
    /// Whether a run, restoration, or distributed adoption failed.
    pub fn has_failures(&self) -> bool {
        self.runs
            .iter()
            .any(|r| r.status == Some(RunStatus::Failed))
            || (!self.dry_run
                && (self.skipped.iter().any(|s| s.code == "locked-snapshot")
                    || self
                        .distributed
                        .iter()
                        .any(|i| matches!(i.code, "conflict" | "local-edit" | "missing-object"))))
    }

    /// Whether the update left failures or invalid definitions to review.
    pub fn needs_attention(&self) -> bool {
        self.has_failures() || self.diagnostics.iter().any(Diagnostic::is_error)
    }
}

const RUN_CODES: &[&str] = &[
    "due",
    "never-run",
    "command-changed",
    "input-changed",
    "storage-changed",
    "output-missing",
    "modified",
];

/// Updates evidence. See [`UpdateOptions`] for selection and propagation rules.
pub(crate) fn execute_plan(
    layout: &Layout,
    cwd: &Path,
    now: Timestamp,
    opts: &UpdateOptions,
    blocked: &BTreeSet<String>,
    work: &mut crate::history::Worktree,
) -> Result<UpdateReport> {
    let mut ws = Workspace::load(layout)?;
    let mut report = UpdateReport {
        dry_run: opts.dry_run,
        ..UpdateReport::default()
    };
    let explicit = !opts.targets.is_empty();
    let mut target_paths = Vec::new();
    let mut selected: HashSet<String> = if explicit {
        let mut selected = HashSet::new();
        for target in &opts.targets {
            let path = ws.get(target).is_none().then(|| {
                let path = cwd.join(target);
                std::fs::canonicalize(&path).unwrap_or_else(|_| crate::workspace::normalize(&path))
            });
            let pairs = match ws.select(layout, cwd, std::slice::from_ref(target)) {
                Ok(pairs) => pairs,
                Err(Error::NotFound(_))
                    if path.as_ref().is_some_and(|path| {
                        ws.diagnostics
                            .iter()
                            .any(|diagnostic| diagnostic_matches_path(layout, diagnostic, path))
                    }) =>
                {
                    Vec::new()
                }
                Err(error) => return Err(error),
            };
            for pair in pairs {
                if selected.insert(pair.id.clone())
                    && pair.file.subject_producer().is_none()
                    && pair.file.definition_rule.is_none()
                    && !locked(pair)
                {
                    report.skipped.push(Skipped {
                        id: pair.id.clone(),
                        code: "nothing-to-run".into(),
                        message: format!(
                            "nothing to run: `{}` has no automated command (its editable \
                             subject is maintained separately)",
                            pair.id
                        ),
                    });
                }
            }
            target_paths.extend(path);
        }
        selected
    } else {
        ws.pairs().iter().map(|p| p.id.clone()).collect()
    };

    let jobs = opts
        .jobs
        .or(layout.config().config.execution.jobs)
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, std::num::NonZero::get))
        .max(1);

    let scope = |workspace: &Workspace, selected: &HashSet<String>| {
        (!blocked.is_empty() || opts.isolated && explicit).then(|| {
            workspace
                .pairs()
                .iter()
                .filter(|pair| {
                    !blocked.contains(&pair.id)
                        && (!opts.isolated || !explicit || selected.contains(&pair.id))
                })
                .map(|pair| pair.id.clone())
                .collect::<HashSet<_>>()
        })
    };
    let mut tried_replay = BTreeMap::new();
    let mut restored = HashSet::new();
    let mut restore = |work: &mut crate::history::Worktree<'_>,
                       ws: &mut Workspace,
                       selected: &HashSet<String>,
                       restored: &mut HashSet<String>|
     -> Result<bool> {
        let mut discovered = false;
        loop {
            let only = scope(ws, selected);
            let mut recovered = crate::plain::restore_available(work, ws, only.as_ref())?;
            recovered.extend(crate::replay::restore_available(
                work,
                ws,
                only.as_ref(),
                &mut tried_replay,
            )?);
            let expand = recovered.iter().any(|id| {
                !restored.contains(id)
                    && ws.get(id).is_some_and(|p| p.file.definition_rule.is_some())
            });
            restored.extend(recovered);
            if !expand {
                return Ok(discovered);
            }
            work.discover_edits(now, blocked)?;
            *ws = Workspace::load(layout)?;
            discovered = true;
        }
    };
    if !opts.dry_run {
        restore(work, &mut ws, &selected, &mut restored)?;
    }
    let mut levels = ws.update_levels()?;
    let mut changed_definitions = HashSet::new();
    let mut changed: HashSet<Node> = HashSet::new();
    let mut ran: HashSet<Node> = HashSet::new();
    let mut visited: HashSet<Node> = HashSet::new();
    while let Some(level_nodes) = levels.pop_front() {
        let level: Vec<Node> = level_nodes
            .iter()
            .filter(|n| !visited.contains(*n))
            .cloned()
            .collect();
        if level.is_empty() {
            continue;
        }
        visited.extend(level.iter().cloned());
        let mut planned: Vec<(Node, Vec<RunReason>, ExecutionPlan)> = Vec::new();
        for node in level {
            let Some(pair) = ws.get(&node.pair) else {
                continue;
            };
            if blocked.contains(&pair.id) || locked(pair) {
                continue;
            }
            if restored.contains(&pair.id) && !opts.force {
                continue;
            }
            let Some((entry, cmd_name, Some(cmd))) = pair.file.subject_producer() else {
                continue;
            };
            if cmd_name != node.command {
                continue;
            }
            let plan = Plan {
                selected: &selected,
                changed_definitions: &changed_definitions,
                explicit,
                changed: &changed,
            };
            let reasons = decide(&ws, &node, pair, entry, cmd_name, cmd, &plan, opts, now);
            if reasons.is_empty() {
                tracing::debug!(id = %pair.id, command = %cmd_name, "up to date");
            } else {
                tracing::info!(id = %pair.id, command = %cmd_name, "planned");
                planned.push((
                    node,
                    reasons,
                    ExecutionPlan {
                        basis: crate::status::attempt_basis(
                            &Resolver::for_inspection(&ws),
                            pair,
                            entry,
                            cmd_name,
                            cmd,
                        ),
                        definitions: ws
                            .definition_revisions(pair)
                            .map(|(p, id)| (p.clone(), *id))
                            .collect(),
                    },
                ));
            }
        }
        if opts.dry_run {
            for (node, reasons, _) in planned {
                report.runs.push(RunReport {
                    id: node.pair.clone(),
                    command: node.command.clone(),
                    reasons,
                    status: None,
                    run: None,
                    content: None,
                    inputs: Vec::new(),
                    message: None,
                    duration_ms: 0,
                });
                changed.insert(node.clone());
                ran.insert(node);
            }
            continue;
        }
        let mut rules_changed = false;
        let results = run_level(layout, &ws, &planned, jobs, now);
        for (node, reasons, result, started) in results {
            let run = adopt(work, layout, &ws, &node, reasons, result, started, now);
            ran.insert(node.clone());
            if run.status == Some(RunStatus::Changed) {
                changed.insert(node.clone());
                rules_changed |= ws
                    .get(&node.pair)
                    .is_some_and(|p| p.file.definition_rule.is_some());
            }
            report.runs.push(run);
            // Later levels see what this run adopted.
            ws.reload_pair(layout, &node.pair);
        }
        let mut next = if rules_changed {
            work.discover_edits(now, blocked)?;
            Some(Workspace::load(layout)?)
        } else {
            None
        };
        let restored_rules = restore(
            work,
            next.as_mut().unwrap_or(&mut ws),
            &selected,
            &mut restored,
        )?;
        if let Some(next) = next {
            for member in next.pairs().iter().filter(|p| p.derivation.is_some()) {
                if ws.get(&member.id).is_none_or(|old| {
                    old.file != member.file || old.subject_path != member.subject_path
                }) {
                    changed_definitions.insert(member.id.clone());
                }
            }
            for target in &opts.targets {
                if let Ok(matches) = next.select(layout, cwd, std::slice::from_ref(target)) {
                    selected.extend(matches.into_iter().map(|pair| pair.id.clone()));
                }
            }
            ws = next;
        }
        if rules_changed || restored_rules {
            levels = ws.update_levels()?;
        }
    }

    let ran_pairs: HashSet<String> = ran.iter().map(|n| n.pair.clone()).collect();
    let changed_pairs: HashSet<String> = changed.iter().map(|n| n.pair.clone()).collect();
    report.affected = affected(&ws, &changed_pairs, &ran_pairs);
    report.restored = restored.into_iter().collect();
    report.restored.sort();
    report
        .skipped
        .retain(|s| s.code != "nothing-to-run" || !report.restored.contains(&s.id));
    for pair in ws
        .pairs()
        .iter()
        .filter(|p| (!explicit || selected.contains(&p.id)) && locked(p))
    {
        let shared_plain = pair
            .state
            .as_ref()
            .and_then(|s| s.pending.as_ref())
            .is_some_and(|p| matches!(p.source, crate::state::PendingSource::Public { .. }));
        report.skipped.push(Skipped {
            id: pair.id.clone(),
            code: "locked-snapshot".into(),
            message: if shared_plain {
                format!("{} needs its accepted plaintext snapshot", pair.id)
            } else {
                format!(
                    "{} needs the project key or exact input versions for its accepted snapshot",
                    pair.id
                )
            },
        });
    }
    let active_files: HashSet<_> = ws
        .pairs()
        .iter()
        .filter(|p| explicit && (selected.contains(&p.id) || ran_pairs.contains(&p.id)))
        .map(|p| Path::new(&p.evid_rel))
        .collect();
    report.diagnostics = ws
        .diagnostics
        .iter()
        .filter(|diagnostic| {
            !explicit
                || diagnostic
                    .file
                    .as_deref()
                    .is_some_and(|file| active_files.contains(file))
                || target_paths
                    .iter()
                    .any(|path| diagnostic_matches_path(layout, diagnostic, path))
        })
        .cloned()
        .collect();
    Ok(report)
}

fn diagnostic_matches_path(layout: &Layout, diagnostic: &Diagnostic, target: &Path) -> bool {
    diagnostic.file.as_ref().is_some_and(|file| {
        let file = layout.root().join(file);
        file == target
            || target.is_dir() && file.starts_with(target)
            || document::subject_path(&file).as_deref() == Some(target)
    })
}

fn locked(pair: &Pair) -> bool {
    pair.state.as_ref().is_some_and(|s| s.pending.is_some())
}

/// Pairs whose current version of a changed subject matters, that did not run.
fn affected(ws: &Workspace, changed: &HashSet<String>, ran: &HashSet<String>) -> Vec<String> {
    if changed.is_empty() {
        return Vec::new();
    }
    let dependents = ws.current_dependents_index();
    let mut seen = BTreeSet::new();
    let mut stack: Vec<_> = changed.iter().map(String::as_str).collect();
    while let Some(id) = stack.pop() {
        for dep in dependents.get(id).into_iter().flatten() {
            if seen.insert(dep.id.as_str()) {
                stack.push(&dep.id);
            }
        }
    }
    seen.into_iter()
        .filter(|id| !ran.contains(*id))
        .map(str::to_owned)
        .collect()
}

/// What the planner knows about this update so far.
struct Plan<'a> {
    changed_definitions: &'a HashSet<String>,
    selected: &'a HashSet<String>,
    explicit: bool,
    changed: &'a HashSet<Node>,
}

#[allow(clippy::too_many_arguments)]
fn decide(
    ws: &Workspace,
    node: &Node,
    pair: &Pair,
    entry: &EvidenceEntry,
    cmd_name: &str,
    cmd: &Command,
    plan: &Plan<'_>,
    opts: &UpdateOptions,
    now: Timestamp,
) -> Vec<RunReason> {
    let named = plan.explicit && plan.selected.contains(&pair.id);
    let member_of_selection = plan.explicit
        && !opts.isolated
        && pair
            .derivation
            .as_ref()
            .is_some_and(|source| plan.selected.contains(&source.rule));
    let upstream: Vec<RunReason> = ws
        .node_dependencies(node)
        .into_iter()
        .filter(|d| plan.changed.contains(d))
        .map(|d| {
            RunReason::new(
                "input-changed",
                format!("upstream `{}` changed in this run", d.pair),
            )
        })
        .collect();
    if !plan.explicit
        || named
        || member_of_selection
        || !opts.isolated && plan.changed_definitions.contains(&pair.id)
    {
        if opts.force && (!plan.explicit || named) {
            return vec![RunReason::new("forced", "forced")];
        }
        if named {
            return vec![RunReason::new("requested", "requested")];
        }
        if let Some(failure) = pair.state.as_ref().and_then(|s| s.failures.get(cmd_name))
            && failure.basis
                == Some(crate::status::attempt_basis(
                    &Resolver::for_inspection(ws),
                    pair,
                    entry,
                    cmd_name,
                    cmd,
                ))
            && !cmd.interval().is_some_and(|interval| {
                jiff::SignedDuration::try_from(interval.0)
                    .ok()
                    .and_then(|step| failure.at.checked_add(step).ok())
                    .is_some_and(|next| next <= now)
            })
        {
            return upstream;
        }
        let mut reasons: Vec<RunReason> = command_reasons(ws, pair, entry, cmd_name, cmd, now)
            .into_iter()
            .filter(|r| RUN_CODES.contains(&r.code))
            .map(|r| RunReason::new(r.code, r.message))
            .collect();
        if reasons.is_empty() && !upstream.is_empty() {
            reasons = upstream;
        }
        return reasons;
    }
    if opts.isolated {
        return Vec::new();
    }
    upstream
}

/// A run that finished successfully and waits to be adopted.
struct Staged {
    reacquired: bool,
    run: String,
    tmp: PathBuf,
    /// The new subject (in `tmp`) and its snapshot.
    output: Version,
    inputs: BTreeMap<String, InputVersion>,
    locator: BTreeMap<String, String>,
    plan: ExecutionPlan,
}

#[derive(Clone)]
struct ExecutionPlan {
    basis: ObjectId,
    definitions: BTreeMap<PathBuf, ObjectId>,
}

impl ExecutionPlan {
    fn definition(&self, path: &Path) -> Result<String, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if self.definitions.get(path) != Some(&ObjectId::of(text.as_bytes())) {
            return Err(format!(
                "{} changed during the run; nothing was adopted",
                path.display()
            ));
        }
        Ok(text)
    }

    fn validate(&self, pair: &Pair) -> Result<String, String> {
        for path in self
            .definitions
            .keys()
            .filter(|path| *path != &pair.evid_path)
        {
            self.definition(path)?;
        }
        if pair.derivation.is_some() {
            pair.definition_text().map_err(|e| e.to_string())
        } else {
            self.definition(&pair.evid_path)
        }
    }
}

type Ran = (Node, Vec<RunReason>, Result<Staged, Failure>, Instant);

/// A failed run: its id and why.
struct Failure {
    basis: ObjectId,
    run: String,
    message: String,
    inputs: BTreeMap<String, InputVersion>,
}

fn run_level(
    layout: &Layout,
    ws: &Workspace,
    planned: &[(Node, Vec<RunReason>, ExecutionPlan)],
    jobs: usize,
    now: Timestamp,
) -> Vec<Ran> {
    let mut out = Vec::new();
    for chunk in planned.chunks(jobs) {
        let results: Vec<Ran> = std::thread::scope(|scope| {
            let handles: Vec<_> = chunk
                .iter()
                .map(|(node, _, plan)| {
                    scope.spawn(move || {
                        let started = Instant::now();
                        (execute(layout, ws, node, plan, now), started)
                    })
                })
                .collect();
            handles
                .into_iter()
                .zip(chunk)
                .map(|(h, (node, reasons, plan))| {
                    let (result, started) = h.join().unwrap_or_else(|_| {
                        (
                            Err(Failure {
                                basis: plan.basis,
                                run: run_id(node, now),
                                message: "internal error: the run panicked".into(),
                                inputs: BTreeMap::new(),
                            }),
                            Instant::now(),
                        )
                    });
                    (node.clone(), reasons.clone(), result, started)
                })
                .collect()
        });
        out.extend(results);
    }
    out
}

fn run_id(node: &Node, now: Timestamp) -> String {
    let seed = format!(
        "{}\n{}\n{}\n{}",
        node.pair,
        node.command,
        now.as_nanosecond(),
        std::process::id()
    );
    let hex = ObjectId::of(seed.as_bytes()).to_hex();
    format!("run-{}", &hex[..16])
}

fn execute(
    layout: &Layout,
    ws: &Workspace,
    node: &Node,
    plan: &ExecutionPlan,
    now: Timestamp,
) -> Result<Staged, Failure> {
    let run = run_id(node, now);
    let tmp = layout.tmp_dir().join(&run);
    let mut inputs = BTreeMap::new();
    tracing::info!(id = %node.pair, command = %node.command, run = %run, "running");
    let result = stage(layout, ws, node, plan, &run, &tmp, &mut inputs);
    match result {
        Ok(staged) => Ok(staged),
        Err(message) => {
            let _ = std::fs::remove_dir_all(&tmp);
            tracing::warn!(id = %node.pair, command = %node.command, error = %message, "failed");
            Err(Failure {
                basis: plan.basis,
                run,
                message,
                inputs,
            })
        }
    }
}

fn file_name(pair: &Pair) -> std::ffi::OsString {
    pair.subject_path
        .file_name()
        .map_or_else(|| "subject".into(), std::ffi::OsStr::to_os_string)
}

/// Runs one command in `tmp` and checks its output. Nothing outside `tmp` and the object
/// store is changed.
#[allow(clippy::too_many_lines)]
fn stage(
    layout: &Layout,
    ws: &Workspace,
    node: &Node,
    plan: &ExecutionPlan,
    run: &str,
    tmp: &Path,
    used: &mut BTreeMap<String, InputVersion>,
) -> Result<Staged, String> {
    let pair = ws
        .get(&node.pair)
        .ok_or_else(|| format!("unknown evidence `{}`", node.pair))?;
    let (entry, cmd_name, Some(cmd)) = pair
        .file
        .subject_producer()
        .ok_or_else(|| format!("`{}` has no automated command `{}`", pair.id, node.command))?
    else {
        return Err(format!("`{}` has no command `{}`", pair.id, node.command));
    };
    if cmd_name != node.command {
        return Err(format!("`{}` has no command `{}`", pair.id, node.command));
    }
    let resolver = Resolver::new(ws);
    let store = ws.store();
    let io = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    std::fs::create_dir_all(tmp.join("out")).map_err(|e| io(tmp, e))?;
    plan.validate(pair)?;

    let prepared_schema =
        subject_schema::prepare(pair, layout.root()).map_err(|problem| problem.message)?;

    // Store each resolved input version, then materialize that version for the command.
    let mut read_only = exec::ReadOnlyInputs::default();
    let mut run_inputs = Vec::new();
    let mut versions = BTreeMap::new();
    for (alias, input) in entry.from.entries() {
        let name = FromRefs::input_name(alias, input);
        let version = resolver
            .version_of(pair, input)
            .map_err(|e| format!("input `{name}`: {e}"))?;
        let stored = resolver
            .keep(&version)
            .map_err(|e| format!("input `{name}`: {e}"))?;
        let snapshot = stored.snapshot();
        let storage = stored.storage();
        let fragment = resolver
            .fragment(&stored, input.path(), input.selector())
            .map_err(|e| format!("input `{name}`: {e}"))?;
        let target_pair = ws.resolve_ref(pair, input);
        let target_name = target_pair.map_or_else(|| "input".into(), file_name);
        let dir = tmp.join("inputs").join(&name);
        std::fs::create_dir_all(&dir).map_err(|e| io(&dir, e))?;
        let path = dir.join(target_name);
        stored
            .store(store)
            .materialize_ref(stored.object(), &path)
            .map_err(|e| format!("input `{name}`: {e}"))?;
        read_only.protect(&dir).map_err(|e| io(&dir, e))?;
        let path = match input.path() {
            Some(inner) => path.join(inner),
            None => path,
        };
        let resolved_id = target_pair.map_or_else(|| input.target.clone(), |p| p.id.clone());
        used.insert(
            name.clone(),
            InputVersion {
                directory: stored.object().kind == evidence_ledger::objects::ObjectKind::Tree,
                id: resolved_id.clone(),
                snapshot,
                storage,
                fragment,
                fixed: input.is_fixed(),
            },
        );
        versions.insert(name.clone(), stored);
        run_inputs.push(RunInput {
            id: resolved_id,
            name,
            path,
            snapshot: snapshot.to_string(),
            storage,
            reference: input.clone(),
            fixed: input.is_fixed(),
        });
    }

    let mut deps = storage_policy::subject_dependencies(pair, &mut |r| {
        if !r.is_fixed()
            && let Some(target_id) = pair.resolve_target(&r.target)
            && let Some(found) = used.values().find(|u| u.id == target_id && !u.fixed)
        {
            return found.storage;
        }
        storage_policy::reference_storage(&resolver, pair, r)
    });
    for input in used.values() {
        deps.add(&input.id, input.storage);
    }
    if cmd.uses_previous_subject()
        && let Some(content) = pair.state.as_ref().and_then(|s| s.content.as_ref())
        && content.storage != crate::state::SnapshotStorage::Plain
    {
        deps.add("previous subject", Some(content.storage));
    }
    let storage = deps.decide(&resolver, pair).map_err(|e| e.to_string())?;

    // The current version of the subject, materialized for `{subject}`.
    let subject_dir = tmp.join("subject");
    std::fs::create_dir_all(&subject_dir).map_err(|e| io(&subject_dir, e))?;
    let subject_copy = subject_dir.join(file_name(pair));
    let current = match resolver.current(pair) {
        Ok(version) => {
            version
                .read_store(store)
                .materialize_ref(version.object(), &subject_copy)
                .map_err(|e| format!("subject: {e}"))?;
            Some(version)
        }
        Err(ResolveError::NeverProduced(_) | ResolveError::SubjectMissing(_)) => None,
        Err(e) => return Err(format!("subject: {e}")),
    };

    let state = pair.state();
    let cache = layout.cache_dir(&pair.id);
    std::fs::create_dir_all(&cache).map_err(|e| io(&cache, e))?;
    let output = tmp.join("out").join(file_name(pair));
    let reconstruction = if state.runs.contains_key(cmd_name) || !cmd.can_reacquire() {
        None
    } else {
        AdoptedSubjects::for_id(layout, &pair.id)
            .map_err(|e| e.to_string())?
            .entry(&pair.id)
            .located()
            .filter(|a| a.command == cmd_name)
            .cloned()
    };
    let ctx = RunContext {
        id: pair.id.clone(),
        root: layout.root().to_path_buf(),
        dir: pair.evid_dir().to_path_buf(),
        subject: subject_copy,
        output: output.clone(),
        cache,
        context_file: tmp.join("context.json"),
        inputs: run_inputs,
        locators: reconstruction
            .as_ref()
            .map(|source| source.locator.clone())
            .unwrap_or_default(),
    };
    write_context(
        &ctx,
        pair,
        cmd_name,
        run,
        current.as_ref().map(Version::snapshot),
        state.runs.get(cmd_name).map(|r| &r.locator),
    )?;
    let timeout = layout.config().config.execution.timeout.map(|t| t.0);
    let exec_spec = if reconstruction.is_some()
        && let Some(repro) = &cmd.reproduce
    {
        repro.exec_spec(cmd)
    } else {
        cmd.exec_spec()
    };
    exec::run_spec(&ctx, exec_spec, Some(&output), timeout)?;

    let meta = std::fs::symlink_metadata(&output).map_err(|_| {
        format!(
            "`{}` succeeded but did not write {{output}} (use `stdout = true` to capture its output)",
            cmd.program()
        )
    })?;
    if meta.is_symlink() {
        return Err("command output must not be a symbolic link".into());
    }
    check_output_tree(&output)?;
    let snapshot_fn = || {
        evidence_ledger::objects::hash_path_filtered(&output, &snapshot_filter)
            .map_err(|e| e.to_string())
    };
    if let Err(problem) = subject_schema::well_formed(&output, pair.format()) {
        return Err(format!("output is not well-formed: {problem}"));
    }
    if let Some(schema) = &prepared_schema {
        let violations = schema.check_path(&output);
        if !violations.is_empty() {
            return Err(format!(
                "output violates declared schema: {}",
                violations.join("; ")
            ));
        }
    }
    if let Some(rule) = pair.file.definition_rule {
        let text = std::fs::read_to_string(&output).map_err(|e| io(&output, e))?;
        rule.evaluate(&text, ws, pair, storage)?;
    }
    let before_verify = snapshot_fn()?;
    if let Some(verify) = &cmd.verify {
        exec::run_spec(&ctx, verify.exec_spec(), None, timeout)
            .map_err(|e| format!("verification failed: {e}"))?;
    }
    let output_snapshot = snapshot_fn()?;
    if output_snapshot != before_verify {
        return Err("output changed during verification".into());
    }

    let reacquired = reconstruction.is_some();
    let locator = match reconstruction {
        Some(source) => {
            let proof = source.proof.ok_or(
                "the recorded acquisition has no content identity to verify; update it at the source",
            )?;
            if !proof
                .verifies(
                    layout,
                    &pair.id,
                    evidence_ledger::objects::ObjectRef {
                        digest: output_snapshot,
                        kind: if output.is_dir() {
                            evidence_ledger::objects::ObjectKind::Tree
                        } else {
                            evidence_ledger::objects::ObjectKind::Blob
                        },
                    },
                )
                .map_err(|error| error.to_string())?
            {
                return Err("reacquired content does not match the recorded acquisition".into());
            }
            source.locator
        }
        None => match &cmd.reproduce {
            Some(repro) if !repro.locate.is_empty() => exec::locate(&ctx, cmd, repro, timeout)?,
            _ => BTreeMap::new(),
        },
    };

    let new_subject = Version::Captured {
        snapshot: output_snapshot,
        path: output,
        bytes: None,
        storage,
    };
    Ok(Staged {
        reacquired,
        run: run.to_owned(),
        tmp: tmp.to_path_buf(),
        output: new_subject,
        inputs: used.clone(),
        locator,
        plan: plan.clone(),
    })
}

fn check_output_tree(path: &Path) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if meta.is_symlink() {
        return Err(format!(
            "command output contains a symbolic link at {}",
            path.display()
        ));
    }
    if meta.is_dir() {
        for entry in std::fs::read_dir(path).map_err(|e| format!("{}: {e}", path.display()))? {
            let entry = entry.map_err(|e| format!("{}: {e}", path.display()))?;
            check_output_tree(&entry.path())?;
        }
    }
    Ok(())
}

/// Adopts a staged run, or records a failed attempt, and reports it.
#[allow(clippy::too_many_arguments)]
fn adopt(
    work: &mut crate::history::Worktree,
    layout: &Layout,
    ws: &Workspace,
    node: &Node,
    reasons: Vec<RunReason>,
    result: Result<Staged, Failure>,
    started: Instant,
    now: Timestamp,
) -> RunReport {
    let pair = ws.get(&node.pair);
    let mut report = RunReport {
        id: node.pair.clone(),
        command: node.command.clone(),
        reasons,
        status: Some(RunStatus::Failed),
        run: None,
        content: None,
        inputs: Vec::new(),
        message: None,
        duration_ms: 0,
    };
    let Some(pair) = pair else {
        report.message = Some("the evidence disappeared during the run".into());
        return report;
    };
    let basis = match &result {
        Ok(staged) => staged.plan.basis,
        Err(failure) => failure.basis,
    };
    let finished = match result {
        Ok(staged) => {
            report.run = Some(staged.run.clone());
            report.inputs = inputs_used(&staged.inputs);
            let tmp = staged.tmp.clone();
            let adopted = adopt_staged(work, layout, ws, pair, node, &staged, now, &mut report);
            let _ = std::fs::remove_dir_all(&tmp);
            adopted
        }
        Err(failure) => {
            report.run = Some(failure.run.clone());
            report.inputs = inputs_used(&failure.inputs);
            Err(failure.message)
        }
    };
    report.duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    match finished {
        Ok(status) => report.status = Some(status),
        Err(message) => {
            report.status = Some(RunStatus::Failed);
            report.content = None;
            report.message = Some(message.clone());
            if let Err(e) = record_failure(
                layout,
                ws,
                pair,
                node,
                basis,
                report.run.as_deref(),
                &message,
                now,
            ) {
                tracing::warn!(id = %pair.id, error = %e, "recording a failed attempt");
            }
        }
    }
    report
}

fn inputs_used(inputs: &BTreeMap<String, InputVersion>) -> Vec<InputUsed> {
    inputs
        .iter()
        .map(|(name, v)| InputUsed {
            name: name.clone(),
            id: v.id.clone(),
            snapshot: v.snapshot.to_string(),
            fragment: v.fragment.map(|f| f.to_string()),
            fixed: v.fixed,
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn adopt_staged(
    work: &mut crate::history::Worktree,
    layout: &Layout,
    ws: &Workspace,
    pair: &Pair,
    node: &Node,
    staged: &Staged,
    now: Timestamp,
    report: &mut RunReport,
) -> Result<RunStatus, String> {
    let text = staged.plan.validate(pair)?;
    let (entry, cmd_name, Some(cmd)) = pair
        .file
        .subject_producer()
        .ok_or("the command disappeared during the run")?
    else {
        return Err("the command disappeared during the run".into());
    };
    if cmd_name != node.command {
        return Err("the command changed during the run".into());
    }
    let mut lock = AdoptedSubjects::for_id(layout, &pair.id).map_err(|e| e.to_string())?;
    let mut state = lock
        .state(layout, &pair.id)
        .and_then(crate::protection::writable)
        .map_err(|e| format!("{}: {e}", pair.evid_rel))?;
    let previous = lock.shared(&pair.id);
    let previous_state = state.clone();
    state.definition_source.clone_from(&pair.derivation);
    let resolver = Resolver::new(ws);

    let mut tx = layout.journal().begin("run").map_err(|e| e.to_string())?;
    let layout = &layout.staging(&mut tx).map_err(|e| e.to_string())?;
    let Version::Captured {
        path: output,
        snapshot,
        storage,
        ..
    } = &staged.output
    else {
        return Err("invalid staged output".into());
    };
    let executable = crate::snapshot::executable(output);
    let stored = resolver.keep(&staged.output).map_err(|e| e.to_string())?;
    if stored.snapshot() != *snapshot {
        return Err("the staged output changed during the run".into());
    }
    let published_subject = (stored.object(), stored.storage());
    let directory = stored.object().kind == evidence_ledger::objects::ObjectKind::Tree;
    let prev_snapshot = state.content.as_ref().map(|c| c.snapshot);
    let content_changed = prev_snapshot != Some(*snapshot)
        || state
            .content
            .as_ref()
            .is_some_and(|c| c.directory != directory);
    let changed = content_changed || state.content.as_ref().map(|c| c.storage) != Some(*storage);
    if disk_snapshot(&pair.subject_path) != Some(*snapshot)
        || pair.subject_path.is_dir() != directory
    {
        crate::snapshot::check_replaceable(&pair.subject_path).map_err(|e| e.to_string())?;
        // The command may produce a Git checkout. Only publish its captured subject.
        crate::snapshot::visit_excluded(output, |path| {
            let meta = std::fs::symlink_metadata(path).map_err(|e| Error::io(path, e))?;
            if meta.is_dir() {
                std::fs::remove_dir_all(path)
            } else {
                std::fs::remove_file(path)
            }
            .map_err(|e| Error::io(path, e))
        })
        .map_err(|e| e.to_string())?;
        tx.stage_path(&pair.subject_path, output)
            .map_err(|e| e.to_string())?;
    }
    state.content = Some(ContentRecord {
        directory,
        snapshot: *snapshot,
        storage: *storage,
        updated_at: if content_changed {
            now
        } else {
            state.content.as_ref().map_or(now, |c| c.updated_at)
        },
        command: Some(cmd_name.to_owned()),
        run: Some(staged.run.clone()),
    });
    state.shared_baseline = None;
    report.content = Some(ContentChange {
        changed: content_changed,
        snapshot: snapshot.to_string(),
        previous: prev_snapshot.map(|p| p.to_string()),
    });

    let fp = fingerprint::command(pair, entry, cmd_name, cmd, ws.root());
    {
        use crate::state::SubjectObservation;
        let prev_run = previous_state
            .runs
            .get(cmd_name)
            .filter(|run| run.fingerprint == fp && run.inputs == staged.inputs)
            .and_then(|run| {
                previous_state
                    .content
                    .as_ref()
                    .filter(|c| run.subject == Some(c.snapshot))
            });
        state.observation = Some(match prev_run {
            _ if staged.reacquired => SubjectObservation::Reacquired,
            Some(old) => {
                if old.snapshot == published_subject.0.digest
                    && old.directory
                        == (published_subject.0.kind == evidence_ledger::objects::ObjectKind::Tree)
                {
                    SubjectObservation::RerunMatched
                } else {
                    SubjectObservation::RerunDiffered
                }
            }
            _ => SubjectObservation::Executed,
        });
    }
    state.previous_subject.clone_from(&previous_state.content);
    state.previous_locator = previous_state.runs.get(cmd_name).map(|r| r.locator.clone());
    state.runs.insert(
        cmd_name.to_owned(),
        RunRecord {
            run: Some(staged.run.clone()),
            at: now,
            fingerprint: fp,
            subject: Some(*snapshot),
            subject_storage: Some(*storage),
            inputs: staged.inputs.clone(),
            locator: staged.locator.clone(),
        },
    );
    state.failures.remove(cmd_name);
    let version = Some(published_subject);
    let shared = if cmd.can_reacquire() {
        let previous_proof = previous
            .as_ref()
            .and_then(crate::adoption::SharedContent::located)
            .filter(|old| old.command == cmd_name && old.locator == staged.locator)
            .and_then(|old| old.proof.clone());
        let proof = match previous_proof {
            Some(proof)
                if previous_state.content.as_ref().is_none_or(|c| {
                    c.snapshot == *snapshot
                        && state.content.as_ref().is_some_and(|new| {
                            new.storage == c.storage && new.directory == c.directory
                        })
                }) =>
            {
                proof
            }
            _ => crate::replay::SnapshotProof::new(
                layout,
                pair,
                published_subject.0,
                state.content.as_ref().map(|c| c.storage),
            )
            .map_err(|error| error.to_string())?,
        };
        Some(crate::adoption::SharedContent::Located(
            crate::history::LocatedSource {
                command: cmd_name.to_owned(),
                locator: staged.locator.clone(),
                proof: Some(proof),
            },
        ))
    } else if let Some(snapshot) =
        crate::plain::publish(layout, ws.store(), pair, published_subject)
            .map_err(|e| e.to_string())?
    {
        Some(crate::adoption::SharedContent::Public {
            snapshot,
            run: None,
        })
    } else {
        crate::replay::publish(
            layout,
            &resolver,
            pair,
            &state,
            version,
            previous
                .as_ref()
                .and_then(crate::adoption::SharedContent::confidential)
                .map(|replay| (replay, &previous_state)),
        )
        .map_err(|e| e.to_string())?
        .map(crate::adoption::SharedContent::Confidential)
    };
    lock.stage_state(layout, &mut tx, &pair.id, &text, &state, shared, executable)
        .map_err(|e| format!("{}: {e}", pair.evid_rel))?;
    let status = if changed {
        RunStatus::Changed
    } else {
        RunStatus::Unchanged
    };
    let transition = work
        .stage_subject(
            pair,
            &text,
            state.content.as_ref().map(|c| c.snapshot),
            Some(published_subject.0),
            lock.entry(&pair.id),
            crate::history::RecordKind::Run,
            now,
            &mut tx,
        )
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    work.accept(transition);
    Ok(status)
}

/// Records a failed attempt. Adopted content, run records, and pins stay as they were.
#[allow(clippy::too_many_arguments)]
fn record_failure(
    layout: &Layout,
    ws: &Workspace,
    pair: &Pair,
    node: &Node,
    basis: ObjectId,
    run: Option<&str>,
    message: &str,
    now: Timestamp,
) -> Result<()> {
    let text = pair.definition_text()?;
    if ws.definition_revisions(pair).any(|(path, id)| {
        if path == &pair.evid_path {
            ObjectId::of(text.as_bytes()) != *id
        } else {
            std::fs::read(path).map_or(true, |b| ObjectId::of(&b) != *id)
        }
    }) {
        return Ok(());
    }
    let mut lock = AdoptedSubjects::for_id(layout, &pair.id)?;
    let mut state = lock
        .state(layout, &pair.id)
        .and_then(crate::protection::writable)
        .map_err(Error::Invalid)?;
    state.failures.insert(
        node.command.clone(),
        FailedAttempt {
            basis: Some(basis),
            at: now,
            run: run.map(str::to_owned),
            message: message.to_owned(),
        },
    );
    let shared = lock.shared(&pair.id);
    let mut tx = layout.journal().begin("failed-run")?;
    lock.stage_state(layout, &mut tx, &pair.id, &text, &state, shared, None)?;
    Ok(tx.commit()?)
}

/// Writes the `{context}` file with what a command needs to know about the run.
pub(crate) fn write_context(
    ctx: &RunContext,
    pair: &Pair,
    cmd_name: &str,
    run: &str,
    current: Option<ObjectId>,
    previous_locator: Option<&BTreeMap<String, String>>,
) -> Result<(), String> {
    #[derive(Serialize)]
    struct Previous<'a> {
        #[serde(skip_serializing_if = "Option::is_none")]
        snapshot: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        locator: Option<&'a BTreeMap<String, String>>,
    }
    #[derive(Serialize)]
    struct ContextFile<'a> {
        version: u32,
        id: &'a str,
        run: &'a str,
        command: &'a str,
        content: &'static str,
        #[serde(skip_serializing_if = "Option::is_none")]
        title: Option<&'a str>,
        subject: &'a Path,
        #[serde(skip_serializing_if = "Option::is_none")]
        subject_snapshot: Option<String>,
        evidence_file: &'a Path,
        output: &'a Path,
        inputs: &'a [RunInput],
        previous: Previous<'a>,
    }
    let title = pair
        .file
        .meta
        .get("title")
        .and_then(serde_json::Value::as_str);
    let evidence_file = if pair.derivation.is_some() {
        let path = ctx.context_file.with_file_name("definition.evid");
        std::fs::write(&path, pair.definition_text().map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        path
    } else {
        ctx.root.join(&pair.evid_rel)
    };
    let file = ContextFile {
        version: 2,
        id: &pair.id,
        run,
        command: cmd_name,
        content: match pair.file.origin() {
            KnowledgeOrigin::Written => "editable",
            KnowledgeOrigin::Generated => "produced",
        },
        title,
        subject: &ctx.subject,
        subject_snapshot: current.map(|c| c.to_string()),
        evidence_file: &evidence_file,
        output: &ctx.output,
        inputs: &ctx.inputs,
        previous: Previous {
            snapshot: current.map(|c| c.to_string()),
            locator: previous_locator,
        },
    };
    let text = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    std::fs::write(&ctx.context_file, text)
        .map_err(|e| format!("{}: {e}", ctx.context_file.display()))
}

impl Workspace {
    /// Re-reads one pair's evidence state (after an adoption changed its state).
    pub(crate) fn reload_pair(&mut self, layout: &Layout, id: &str) {
        let Ok(state) = crate::protection::state_in(layout, id) else {
            return;
        };
        if let Some(pair) = self.get_mut(id) {
            pair.state = (!state.is_empty()).then_some(state);
        }
    }
}
