//! Plans and runs automated commands and adopts their results for `evidence update`.
//!
//! Each run reads every input from the object store, capturing editable inputs first, and
//! records the versions the command read. A single journal transaction adopts the new
//! subject and run record after schema check, optional verification, and locator evaluation.
//! A failed run records only the failed attempt.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use evidence_ledger::objects::{ObjectId, hash_path_ref};
use jiff::Timestamp;
use serde::Serialize;

use crate::adoption::AdoptedSubjects;
use crate::error::{Error, Result};
use crate::exec::{self, RunContext, RunInput};
use crate::fingerprint;
use crate::format::{
    Command, Diagnostic, EvidenceEntry, FromRefs, KnowledgeOrigin, RefVersion, document,
};
use crate::layout::Layout;
use crate::snapshot::{ResolveError, Resolver, Version, disk_object, snapshot_filter};
use crate::state::{ContentRecord, FailedAttempt, InputVersion, Lineage, RunRecord, RunStatus};
use crate::status::command_reasons;
use crate::storage_policy;
use crate::subject_schema;
use crate::workspace::{Knowledge, Node, Workspace};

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
    /// Stable code: `requested`, `forced`, `due`, `never-run`, `command-changed`,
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

/// Selected knowledge that was not run, and why.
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
    /// Knowledge whose current inputs or references changed in this update but that did not run
    /// (their manual evidence entries may need a new pin).
    pub affected: Vec<String>,
    /// Selected knowledge that was not run.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<Skipped>,
    /// Records received from configured peers.
    #[serde(skip_serializing_if = "IS_ZERO")]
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

const IS_ZERO: fn(&usize) -> bool = |value| *value == 0;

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
            let knowledge = match ws.select(layout, cwd, std::slice::from_ref(target)) {
                Ok(knowledge) => knowledge,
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
            for knowledge in knowledge {
                if selected.insert(knowledge.id.clone())
                    && knowledge.definition.subject_producer().is_none()
                    && !ws.is_template_input(&knowledge.id)
                    && !locked(knowledge)
                {
                    report.skipped.push(Skipped {
                        id: knowledge.id.clone(),
                        code: "nothing-to-run".into(),
                        message: format!(
                            "nothing to run: `{}` has no automated command (its editable \
                             subject is maintained separately)",
                            knowledge.id
                        ),
                    });
                }
            }
            target_paths.extend(path);
        }
        selected
    } else {
        ws.knowledge().iter().map(|p| p.id.clone()).collect()
    };

    let jobs = opts
        .jobs
        .or(layout.config().config.execution.jobs)
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, std::num::NonZero::get))
        .max(1);

    let scope = |workspace: &Workspace, selected: &HashSet<String>| {
        (!blocked.is_empty() || opts.isolated && explicit).then(|| {
            workspace
                .knowledge()
                .iter()
                .filter(|knowledge| {
                    !blocked.contains(&knowledge.id)
                        && (!opts.isolated || !explicit || selected.contains(&knowledge.id))
                })
                .map(|knowledge| knowledge.id.clone())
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
            let expand = recovered
                .iter()
                .any(|id| !restored.contains(id) && ws.is_template_input(id));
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
            let Some(knowledge) = ws.get(&node.knowledge) else {
                continue;
            };
            if blocked.contains(&knowledge.id) || locked(knowledge) {
                continue;
            }
            if restored.contains(&knowledge.id) && !opts.force {
                continue;
            }
            let Some((entry, cmd_name, Some(cmd))) = knowledge.definition.subject_producer() else {
                continue;
            };
            if cmd_name != node.command {
                continue;
            }
            let plan = Plan {
                selected: &selected,
                changed_definitions: &changed_definitions,
                options: opts,
                changed: &changed,
            };
            let reasons = decide(&ws, &node, knowledge, entry, cmd, &plan, now);
            if reasons.is_empty() {
                tracing::debug!(id = %knowledge.id, command = %cmd_name, "up to date");
            } else {
                tracing::info!(id = %knowledge.id, command = %cmd_name, "planned");
                planned.push((
                    node,
                    reasons,
                    ExecutionPlan {
                        basis: crate::status::attempt_basis(
                            &Resolver::for_inspection(&ws),
                            knowledge,
                            entry,
                            cmd_name,
                            cmd,
                        ),
                        definitions: ws
                            .definition_revisions(knowledge)
                            .map(|(p, id)| (p.clone(), *id))
                            .collect(),
                    },
                ));
            }
        }
        if opts.dry_run {
            for (node, reasons, _) in planned {
                report.runs.push(RunReport {
                    id: node.knowledge.clone(),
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
            let run = adopt(work, &ws, &node, reasons, result, started, now);
            ran.insert(node.clone());
            if run.status == Some(RunStatus::Changed) {
                changed.insert(node.clone());
                rules_changed |= ws.is_template_input(&node.knowledge);
            }
            report.runs.push(run);
            // Later levels see what this run adopted.
            ws.reload_knowledge(layout, &node.knowledge);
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
            for member in next.knowledge().iter().filter(|p| p.derivation().is_some()) {
                if ws.get(&member.id).is_none_or(|old| {
                    old.definition != member.definition || old.subject_path != member.subject_path
                }) {
                    changed_definitions.insert(member.id.clone());
                }
            }
            for target in &opts.targets {
                if let Ok(matches) = next.select(layout, cwd, std::slice::from_ref(target)) {
                    selected.extend(matches.into_iter().map(|knowledge| knowledge.id.clone()));
                }
            }
            ws = next;
        }
        if rules_changed || restored_rules {
            levels = ws.update_levels()?;
        }
    }

    let ran_knowledge: HashSet<String> = ran.iter().map(|n| n.knowledge.clone()).collect();
    let changed_knowledge: HashSet<String> = changed.iter().map(|n| n.knowledge.clone()).collect();
    report.affected = affected(&ws, &changed_knowledge, &ran_knowledge);
    report.restored = restored.into_iter().collect();
    report.restored.sort();
    report
        .skipped
        .retain(|s| s.code != "nothing-to-run" || !report.restored.contains(&s.id));
    for knowledge in ws
        .knowledge()
        .iter()
        .filter(|p| (!explicit || selected.contains(&p.id)) && locked(p))
    {
        let shared_plain = knowledge
            .state
            .as_ref()
            .and_then(|s| s.pending.as_ref())
            .is_some_and(|p| matches!(p.source, crate::state::PendingSource::Public { .. }));
        report.skipped.push(Skipped {
            id: knowledge.id.clone(),
            code: "locked-snapshot".into(),
            message: if shared_plain {
                format!("{} needs its accepted plaintext snapshot", knowledge.id)
            } else {
                format!(
                    "{} needs the project key or exact input versions for its accepted snapshot",
                    knowledge.id
                )
            },
        });
    }
    let active_files: HashSet<_> = ws
        .knowledge()
        .iter()
        .filter(|p| explicit && (selected.contains(&p.id) || ran_knowledge.contains(&p.id)))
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

fn locked(knowledge: &Knowledge) -> bool {
    knowledge
        .state
        .as_ref()
        .is_some_and(|s| s.pending.is_some())
}

/// Knowledge to which the current version of a changed subject matters, that did not run.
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
    options: &'a UpdateOptions,
    changed: &'a HashSet<Node>,
}

fn decide(
    ws: &Workspace,
    node: &Node,
    knowledge: &Knowledge,
    entry: &EvidenceEntry,
    cmd: &Command,
    plan: &Plan<'_>,
    now: Timestamp,
) -> Vec<RunReason> {
    let cmd_name = &node.command;
    let opts = plan.options;
    let explicit = !opts.targets.is_empty();
    let named = explicit && plan.selected.contains(&knowledge.id);
    let member_of_selection = explicit
        && !opts.isolated
        && knowledge
            .derivation()
            .is_some_and(|source| plan.selected.contains(&source.input));
    let resolver = Resolver::for_inspection(ws);
    let adopted = knowledge
        .state
        .as_ref()
        .and_then(|s| s.adopted_run(cmd_name));
    let upstream: Vec<RunReason> = ws
        .node_dependencies(node)
        .into_iter()
        .filter(|d| plan.changed.contains(d))
        // A dry run has no candidate to inspect. Otherwise a change outside the
        // selected part cannot by itself force this command to run.
        .filter(|d| {
            opts.dry_run
                || adopted.is_none_or(|run| {
                    !crate::status::input_reasons(
                        &resolver,
                        knowledge,
                        entry,
                        run,
                        Some(&d.knowledge),
                    )
                    .is_empty()
                })
        })
        .map(|d| {
            RunReason::new(
                "input-changed",
                format!("upstream `{}` changed in this run", d.knowledge),
            )
        })
        .collect();
    if !explicit
        || named
        || member_of_selection
        || !opts.isolated && plan.changed_definitions.contains(&knowledge.id)
    {
        if opts.force && (!explicit || named) {
            return vec![RunReason::new("forced", "forced")];
        }
        if named {
            return vec![RunReason::new("requested", "requested")];
        }
        if let Some(failure) = knowledge
            .state
            .as_ref()
            .and_then(|s| s.failures.get(cmd_name))
            && failure.basis
                == Some(crate::status::attempt_basis(
                    &resolver, knowledge, entry, cmd_name, cmd,
                ))
            && crate::status::elapsed_interval(cmd, failure.at, now).is_none()
        {
            return Vec::new();
        }
        let mut reasons: Vec<RunReason> = command_reasons(ws, knowledge, entry, cmd_name, cmd, now)
            .into_iter()
            .filter_map(crate::status::CommandReason::for_update)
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
    fingerprint: ObjectId,
    reacquired: bool,
    run: String,
    tmp: PathBuf,
    /// The new subject (in `tmp`) and its snapshot.
    output: Version,
    inputs: BTreeMap<String, InputVersion>,
    locator: BTreeMap<String, String>,
    lineage: Option<Lineage>,
    plan: ExecutionPlan,
}

#[derive(Clone)]
struct ExecutionPlan {
    basis: ObjectId,
    definitions: BTreeMap<PathBuf, ObjectId>,
}

impl ExecutionPlan {
    fn checked_bytes(&self, path: &Path) -> Result<Vec<u8>, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if self.definitions.get(path) != Some(&ObjectId::of(&bytes)) {
            return Err(format!(
                "{} changed during the run; nothing was adopted",
                path.display()
            ));
        }
        Ok(bytes)
    }

    /// Checks that every source of the definition still has the revision it had when the
    /// run was planned, and returns the definition text.
    fn validate(&self, knowledge: &Knowledge) -> Result<String, String> {
        let own = knowledge.definition_path();
        for path in self
            .definitions
            .keys()
            .filter(|path| Some(path.as_path()) != own)
        {
            self.checked_bytes(path)?;
        }
        match own {
            Some(path) => String::from_utf8(self.checked_bytes(path)?).map_err(|e| e.to_string()),
            None => knowledge.definition_text().map_err(|e| e.to_string()),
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
        node.knowledge,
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
    tracing::info!(id = %node.knowledge, command = %node.command, run = %run, "running");
    let result = stage(layout, ws, node, plan, &run, &tmp, &mut inputs);
    match result {
        Ok(staged) => Ok(staged),
        Err(message) => {
            let _ = std::fs::remove_dir_all(&tmp);
            tracing::warn!(id = %node.knowledge, command = %node.command, error = %message, "failed");
            Err(Failure {
                basis: plan.basis,
                run,
                message,
                inputs,
            })
        }
    }
}

fn file_name(knowledge: &Knowledge) -> std::ffi::OsString {
    knowledge
        .subject_path
        .file_name()
        .map_or_else(|| "subject".into(), std::ffi::OsStr::to_os_string)
}

/// Runs one command in `tmp` and checks its output. Nothing outside `tmp` and the object
/// store is changed.
fn stage(
    layout: &Layout,
    ws: &Workspace,
    node: &Node,
    plan: &ExecutionPlan,
    run: &str,
    tmp: &Path,
    used: &mut BTreeMap<String, InputVersion>,
) -> Result<Staged, String> {
    let knowledge = ws
        .get(&node.knowledge)
        .ok_or_else(|| format!("unknown evidence `{}`", node.knowledge))?;
    let (entry, cmd_name, Some(cmd)) =
        knowledge.definition.subject_producer().ok_or_else(|| {
            format!(
                "`{}` has no automated command `{}`",
                knowledge.id, node.command
            )
        })?
    else {
        return Err(format!(
            "`{}` has no command `{}`",
            knowledge.id, node.command
        ));
    };
    if cmd_name != node.command {
        return Err(format!(
            "`{}` has no command `{}`",
            knowledge.id, node.command
        ));
    }
    let resolver = Resolver::new(ws);
    let store = ws.store();
    let io = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    std::fs::create_dir_all(tmp.join("out")).map_err(|e| io(tmp, e))?;
    plan.validate(knowledge)?;

    let prepared_schema =
        subject_schema::prepare(knowledge, layout.root()).map_err(|problem| problem.message)?;

    // Store each resolved input version, then materialize that version for the command.
    let mut read_only = exec::ReadOnlyInputs::default();
    let mut run_inputs = Vec::new();
    let mut versions = BTreeMap::new();
    for (alias, input) in entry.from.entries() {
        let name = FromRefs::input_name(alias, input);
        let version = resolver
            .version_of(knowledge, input)
            .map_err(|e| format!("input `{name}`: {e}"))?;
        let stored = resolver
            .keep(&version)
            .map_err(|e| format!("input `{name}`: {e}"))?;
        let snapshot = stored.snapshot();
        let storage = stored.storage();
        let fragment = resolver
            .fragment(&stored, input.path(), input.selector())
            .map_err(|e| format!("input `{name}`: {e}"))?;
        let target_knowledge = ws.resolve_ref(knowledge, input);
        let target_name = target_knowledge.map_or_else(|| "input".into(), file_name);
        let dir = tmp.join("inputs").join(&name);
        std::fs::create_dir_all(&dir).map_err(|e| io(&dir, e))?;
        let path = dir.join(&target_name);
        stored
            .store(store)
            .materialize_ref(stored.object(), &path)
            .map_err(|e| format!("input `{name}`: {e}"))?;
        read_only.protect(&dir).map_err(|e| io(&dir, e))?;
        let path = match input.path() {
            Some(inner) => path.join(inner),
            None => path,
        };
        let resolved_id = target_knowledge.map_or_else(|| input.target.clone(), |p| p.id.clone());
        used.insert(
            name.clone(),
            InputVersion {
                directory: stored.object().kind == evidence_ledger::objects::ObjectKind::Tree,
                id: resolved_id.clone(),
                file_name: target_name.to_str().map(str::to_owned),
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

    let mut deps = storage_policy::subject_dependencies(knowledge, &mut |r| {
        if !r.is_fixed()
            && let Some(target_id) = knowledge.resolve_target(&r.target)
            && let Some(found) = used.values().find(|u| u.id == target_id && !u.fixed)
        {
            return found.storage;
        }
        storage_policy::reference_storage(&resolver, knowledge, r)
    });
    for input in used.values() {
        deps.add(&input.id, input.storage);
    }
    if cmd.uses_previous_subject()
        && let Some(content) = knowledge.state.as_ref().and_then(|s| s.content.as_ref())
        && content.storage != crate::state::SnapshotStorage::Plain
    {
        deps.add("previous subject", Some(content.storage));
    }
    let storage = deps
        .decide(&resolver, knowledge)
        .map_err(|e| e.to_string())?;

    // The current version of the subject, materialized for `{subject}`.
    let subject_dir = tmp.join("subject");
    std::fs::create_dir_all(&subject_dir).map_err(|e| io(&subject_dir, e))?;
    let subject_copy = subject_dir.join(file_name(knowledge));
    let current = match resolver.current(knowledge) {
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

    let state = knowledge.state();
    let cache = layout.cache_dir(&knowledge.id);
    std::fs::create_dir_all(&cache).map_err(|e| io(&cache, e))?;
    let output = tmp.join("out").join(file_name(knowledge));
    let reconstruction = if state.runs.contains_key(cmd_name) || !cmd.can_reacquire() {
        None
    } else {
        AdoptedSubjects::for_id(layout, &knowledge.id)
            .map_err(|e| e.to_string())?
            .entry(&knowledge.id)
            .located()
            .filter(|a| a.command == cmd_name)
            .cloned()
    };
    let ctx = RunContext {
        id: knowledge.id.clone(),
        root: layout.root().to_path_buf(),
        dir: knowledge.evid_dir().to_path_buf(),
        subject: subject_copy,
        output: output.clone(),
        lineage: tmp.join("lineage.jsonl"),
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
        knowledge,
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
    let snapshot_fn = || hash_path_ref(&output, &snapshot_filter).map_err(|e| e.to_string());
    let before_verify = snapshot_fn()?;
    if let Err(problem) = subject_schema::well_formed(&output, knowledge.format()) {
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
    // Reacquiring a recorded version runs another command, which reports nothing.
    let lineage = (reconstruction.is_none() && cmd.reports_lineage())
        .then(|| {
            let inputs = entry
                .from
                .entries()
                .into_iter()
                .filter_map(|(alias, input)| {
                    let name = FromRefs::input_name(alias, input);
                    let text = resolver.text(versions.get(&name)?, input.path()).ok();
                    let selected = input.selector().cloned();
                    Some((name, crate::lineage::Source { text, selected }))
                })
                .collect();
            let text = std::fs::read_to_string(&output).ok();
            crate::lineage::read(&ctx.lineage, text.as_deref(), &inputs)
        })
        .transpose()?;
    // A candidate that templates read must render valid definitions before it is adopted.
    for template in ws.templates_reading(&knowledge.id) {
        let each = template.each();
        if each.from.version() != RefVersion::Current {
            continue;
        }
        let file = each
            .from
            .path()
            .map_or_else(|| output.clone(), |inner| output.join(inner));
        let input = std::fs::read(&file).map_err(|e| io(&file, e))?;
        let items = crate::derivation::items(each, &layout.readers, &input)
            .map_err(|e| format!("{}: {e}", template.rel))?;
        crate::derivation::evaluate(template, items, ws, knowledge, storage)
            .map_err(|e| format!("{}: {e}", template.rel))?;
    }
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
                .verifies(layout, &knowledge.id, output_snapshot)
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
        object: output_snapshot,
        path: output,
        bytes: None,
        storage,
    };
    Ok(Staged {
        fingerprint: fingerprint::command_with_schema(
            knowledge,
            entry,
            cmd_name,
            cmd,
            prepared_schema
                .as_ref()
                .map_or(&serde_json::Value::Null, |schema| &schema.signature),
        ),
        reacquired,
        run: run.to_owned(),
        tmp: tmp.to_path_buf(),
        output: new_subject,
        inputs: used.clone(),
        locator,
        lineage,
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
fn adopt(
    work: &mut crate::history::Worktree,
    ws: &Workspace,
    node: &Node,
    reasons: Vec<RunReason>,
    result: Result<Staged, Failure>,
    started: Instant,
    now: Timestamp,
) -> RunReport {
    let knowledge = ws.get(&node.knowledge);
    let mut report = RunReport {
        id: node.knowledge.clone(),
        command: node.command.clone(),
        reasons,
        status: Some(RunStatus::Failed),
        run: None,
        content: None,
        inputs: Vec::new(),
        message: None,
        duration_ms: 0,
    };
    let Some(knowledge) = knowledge else {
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
            let adopted = adopt_staged(work, ws, knowledge, &staged, now, &mut report);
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
            let attempt = FailedAttempt {
                basis: Some(basis),
                at: now,
                run: report.run.clone(),
                message,
            };
            if let Err(e) = record_failure(work.layout, ws, knowledge, &node.command, attempt) {
                tracing::warn!(id = %knowledge.id, error = %e, "recording a failed attempt");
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

fn adopt_staged(
    work: &mut crate::history::Worktree,
    ws: &Workspace,
    knowledge: &Knowledge,
    staged: &Staged,
    now: Timestamp,
    report: &mut RunReport,
) -> Result<RunStatus, String> {
    let layout = work.layout;
    let text = staged.plan.validate(knowledge)?;
    let (entry, cmd_name, Some(cmd)) = knowledge
        .definition
        .subject_producer()
        .ok_or("the command disappeared during the run")?
    else {
        return Err("the command disappeared during the run".into());
    };
    if cmd_name != report.command {
        return Err("the command changed during the run".into());
    }
    if staged.fingerprint != fingerprint::command(knowledge, entry, cmd_name, cmd, ws.root()) {
        return Err("the schema changed during the run; nothing was adopted".into());
    }
    let mut lock = AdoptedSubjects::for_id(layout, &knowledge.id).map_err(|e| e.to_string())?;
    let mut state = lock
        .state(layout, &knowledge.id)
        .and_then(crate::protection::writable)
        .map_err(|e| format!("{}: {e}", knowledge.evid_rel))?;
    let previous = lock.shared(&knowledge.id);
    let previous_state = state.clone();
    state.definition_source = knowledge.derivation().cloned();
    let resolver = Resolver::new(ws);

    let mut tx = layout.journal().begin("run").map_err(|e| e.to_string())?;
    let layout = &layout.staging(&mut tx).map_err(|e| e.to_string())?;
    let Version::Captured {
        path: output,
        object,
        storage,
        ..
    } = &staged.output
    else {
        return Err("invalid staged output".into());
    };
    let executable = crate::snapshot::executable(output);
    let stored = resolver.keep(&staged.output).map_err(|e| e.to_string())?;
    if stored.object() != *object {
        return Err("the staged output changed during the run".into());
    }
    let snapshot = &object.digest;
    let published_subject = (stored.object(), stored.storage());
    let directory = stored.object().kind == evidence_ledger::objects::ObjectKind::Tree;
    let prev_snapshot = state.content.as_ref().map(|c| c.snapshot);
    let content_changed = state.content.as_ref().is_none_or(|c| c.object() != *object);
    let changed = content_changed || state.content.as_ref().map(|c| c.storage) != Some(*storage);
    if disk_object(&knowledge.subject_path) != Some(*object) {
        crate::snapshot::check_replaceable(&knowledge.subject_path).map_err(|e| e.to_string())?;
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
        tx.stage_path(&knowledge.subject_path, output)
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

    let fp = staged.fingerprint;
    let prior_input = previous_state
        .content
        .as_ref()
        .filter(|_| cmd.uses_previous_subject());
    {
        use crate::state::SubjectObservation;
        let prev_run = previous_state
            .adopted_run(cmd_name)
            .filter(|run| {
                run.fingerprint == fp
                    && run.inputs == staged.inputs
                    && (!cmd.uses_previous_subject()
                        || run.execution.as_ref().is_some_and(|e| {
                            e.previous.as_ref().map(ContentRecord::object)
                                == prior_input.map(ContentRecord::object)
                        }))
            })
            .and(previous_state.content.as_ref());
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
    // A lineage describes the subject this run replaces.
    for run in state.runs.values_mut() {
        run.lineage = None;
    }
    state.runs.insert(
        cmd_name.to_owned(),
        RunRecord {
            run: Some(staged.run.clone()),
            at: now,
            fingerprint: fp,
            execution: Some(Box::new(crate::state::Execution {
                definition: ObjectId::of(text.as_bytes()),
                path: knowledge.evid_rel.clone(),
                command: cmd_name.to_owned(),
                directory,
                previous: prior_input.cloned().map(|mut c| {
                    c.run = None;
                    c
                }),
            })),
            subject: Some(*snapshot),
            subject_storage: Some(*storage),
            inputs: staged.inputs.clone(),
            locator: staged.locator.clone(),
            lineage: staged.lineage.clone(),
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
                knowledge,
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
        crate::plain::publish(layout, ws.store(), knowledge, published_subject)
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
            knowledge,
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
    lock.stage_state(layout, &mut tx, knowledge, &state, shared, executable)
        .map_err(|e| format!("{}: {e}", knowledge.evid_rel))?;
    let status = if changed {
        RunStatus::Changed
    } else {
        RunStatus::Unchanged
    };
    let transition = work
        .stage_subject(
            knowledge,
            &text,
            crate::history::SubjectRevision {
                content: published_subject.0,
                adoption: lock.entry(&knowledge.id),
                state: &state,
            },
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
fn record_failure(
    layout: &Layout,
    ws: &Workspace,
    knowledge: &Knowledge,
    command: &str,
    attempt: FailedAttempt,
) -> Result<()> {
    let text = knowledge.definition_text()?;
    if ws.definition_revisions(knowledge).any(|(path, id)| {
        if Some(path.as_path()) == knowledge.definition_path() {
            ObjectId::of(text.as_bytes()) != *id
        } else {
            std::fs::read(path).map_or(true, |b| ObjectId::of(&b) != *id)
        }
    }) {
        return Ok(());
    }
    let mut lock = AdoptedSubjects::for_id(layout, &knowledge.id)?;
    let mut state = lock
        .state(layout, &knowledge.id)
        .and_then(crate::protection::writable)
        .map_err(Error::Invalid)?;
    state.failures.insert(command.to_owned(), attempt);
    let shared = lock.shared(&knowledge.id);
    let mut tx = layout.journal().begin("failed-run")?;
    lock.stage_state(layout, &mut tx, knowledge, &state, shared, None)?;
    Ok(tx.commit()?)
}

/// Writes the `{context}` file with what a command needs to know about the run.
pub(crate) fn write_context(
    ctx: &RunContext,
    knowledge: &Knowledge,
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
    let title = knowledge
        .definition
        .meta
        .get("title")
        .and_then(serde_json::Value::as_str);
    let evidence_file = if knowledge.derivation().is_some() {
        let path = ctx.context_file.with_file_name("definition.evid");
        std::fs::write(
            &path,
            knowledge.definition_text().map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        path
    } else {
        ctx.root.join(&knowledge.evid_rel)
    };
    let file = ContextFile {
        version: 2,
        id: &knowledge.id,
        run,
        command: cmd_name,
        content: match knowledge.definition.origin() {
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
    /// Re-reads the evidence state of one piece of knowledge (after an adoption changed its state).
    pub(crate) fn reload_knowledge(&mut self, layout: &Layout, id: &str) {
        let Ok(state) = crate::protection::state_in(layout, id) else {
            return;
        };
        if let Some(knowledge) = self.get_mut(id) {
            knowledge.state = (!state.is_empty()).then_some(state);
        }
    }
}
