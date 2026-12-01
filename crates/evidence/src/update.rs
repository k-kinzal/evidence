//! Plans and runs productions and adopts their results for `evidence update`.
//!
//! Each run reads every input from the object store, capturing editable inputs first, and
//! records the versions the command read. A single journal transaction adopts the new
//! subject, run record, generated claims, and their pins after a successful run. A failed
//! run records only the failed attempt.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use evidence_ledger::objects::ObjectId;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::adoption::AdoptedSubjects;
use crate::error::{Error, Result};
use crate::exec::{self, RunContext, RunInput};
use crate::fingerprint;
use crate::format::{
    Claim, ContentMode, ContentRecord, Diagnostic, FailedAttempt, InputVersion, Output, PinRecord,
    Production, Reference, RunRecord, RunStatus, document,
};
use crate::history::{self, Event, PinEvent};
use crate::layout::Layout;
use crate::membership::{self, MemberAction, MemberChange};
use crate::pin::{self, PinSource};
use crate::snapshot::{ResolveError, Resolver, Version, capture, disk_snapshot, snapshot_filter};
use crate::status::{member_changed, production_reasons};
use crate::storage_policy;
use crate::subject_schema;
use crate::workspace::{Node, Pair, Workspace};

/// Options of [`update`].
#[derive(Debug, Clone, Default)]
pub struct UpdateOptions {
    /// Ids or paths to update. Empty means the whole project (only productions with a reason
    /// to run).
    pub targets: Vec<String>,
    /// Run every selected production regardless of interval and freshness, using any
    /// fixed input revisions declared in the definition.
    pub force: bool,
    /// Do not re-run dependents outside the selection; only report them.
    pub isolated: bool,
    /// Print the plan without running anything.
    pub dry_run: bool,
    /// Parallelism (defaults to the config, then the number of CPUs).
    pub jobs: Option<usize>,
}

/// A reason to run a production.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RunReason {
    /// Stable code: `requested`, `forced`, `due`, `never-run`, `production-changed`,
    /// `input-changed`, `output-missing`, `modified`, `member-changed`.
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

/// What a run did to its generated claims.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ClaimChanges {
    /// Claims that did not exist before.
    pub added: Vec<String>,
    /// Claims whose definition changed.
    pub updated: Vec<String>,
    /// Claims no longer returned (deleted together with their pins).
    pub removed: Vec<String>,
    /// Claims returned unchanged.
    pub unchanged: Vec<String>,
}

/// An input as a run used it.
#[derive(Debug, Clone, Serialize)]
pub struct InputUsed {
    /// Input name.
    pub name: String,
    /// Evidence id.
    pub id: String,
    /// Snapshot read.
    pub snapshot: String,
    /// Hash of the selected part.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fragment: Option<String>,
    /// The reference names a fixed revision.
    pub fixed: bool,
}

/// What happened to one production.
#[derive(Debug, Clone, Serialize)]
pub struct RunReport {
    /// Evidence id.
    pub id: String,
    /// Production name.
    pub production: String,
    /// What the production writes.
    pub writes: Vec<Output>,
    /// Why it ran.
    pub reasons: Vec<RunReason>,
    /// Result (`None` in a dry run).
    pub status: Option<RunStatus>,
    /// Run id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// Subject result (for productions that write the subject).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<ContentChange>,
    /// Claim results (for productions that write claims).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub claims: Option<ClaimChanges>,
    /// Claims pinned automatically (the claims the run returned).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pinned: Vec<String>,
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

/// Result of [`update`].
#[derive(Debug, Clone, Default, Serialize)]
pub struct UpdateReport {
    /// Whether this was a dry run.
    pub dry_run: bool,
    /// Runs in execution order.
    pub runs: Vec<RunReport>,
    /// Pairs whose current inputs or references changed in this update but that did not run
    /// (their claims may need a new pin).
    pub affected: Vec<String>,
    /// Selected pairs that were not run.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<Skipped>,
    /// Members of lists that were added, moved, or removed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<MemberChange>,
    /// Records received from configured peers.
    #[serde(skip_serializing_if = "is_zero")]
    pub fetched: usize,
    /// Incoming changes and distributed worktree problems.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub distributed: Vec<crate::distributed::Issue>,
    /// Accepted encrypted snapshots recovered from their exact inputs during this update.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub restored: Vec<String>,
    /// Schema problems still present in the working tree after the update.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub schema_issues: Vec<SchemaIssue>,
    /// Problems found while discovering and validating definitions in scope.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
}

/// A schema or working subject that needs attention.
#[derive(Debug, Clone, Serialize)]
pub struct SchemaIssue {
    /// Evidence id.
    pub id: String,
    /// Schema and subject diagnostics for the pair.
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

    /// Whether the update left failures, invalid definitions, or schema issues to review.
    pub fn needs_attention(&self) -> bool {
        self.has_failures()
            || self.diagnostics.iter().any(Diagnostic::is_error)
            || !self.schema_issues.is_empty()
    }
}

const RUN_CODES: &[&str] = &[
    "due",
    "never-run",
    "production-changed",
    "input-changed",
    "storage-changed",
    "output-missing",
    "modified",
    "member-changed",
];

/// Updates evidence. See [`UpdateOptions`] for selection and propagation rules.
pub(crate) fn execute_plan(
    layout: &Layout,
    cwd: &Path,
    now: Timestamp,
    opts: &UpdateOptions,
    blocked: &BTreeSet<String>,
    work: &mut crate::distributed::Worktree,
) -> Result<UpdateReport> {
    let load_workspace = || Workspace::load(layout);
    let mut ws = load_workspace()?;
    let mut report = UpdateReport {
        dry_run: opts.dry_run,
        ..UpdateReport::default()
    };
    let explicit = !opts.targets.is_empty();
    let mut target_paths = Vec::new();
    let selected: HashSet<String> = if explicit {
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
                    && pair.file.productions.is_empty()
                    && !locked(pair)
                {
                    report.skipped.push(Skipped {
                        id: pair.id.clone(),
                        code: "nothing-to-run".into(),
                        message: format!(
                            "nothing to run: `{}` has no productions (its editable \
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

    // Lists may already be ahead of their members (a new `[members]`, a checkout).
    if !opts.dry_run {
        let parents: Vec<String> = ws
            .pairs()
            .iter()
            .filter(|p| p.file.members.is_some())
            .map(|p| p.id.clone())
            .collect();
        if sync_members(work, layout, &ws, &parents, now, &mut report) {
            ws = load_workspace()?;
        }
    }
    let jobs = opts
        .jobs
        .or(layout.config().config.execution.jobs)
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, std::num::NonZero::get))
        .max(1);

    let eligible: HashSet<_> = ws
        .pairs()
        .iter()
        .filter(|p| {
            !blocked.contains(&p.id) && (!opts.isolated || !explicit || selected.contains(&p.id))
        })
        .map(|p| p.id.clone())
        .collect();
    let isolated = (!blocked.is_empty() || opts.isolated && explicit).then_some(&eligible);
    let mut tried_replay = BTreeMap::new();
    let mut restored = if opts.dry_run {
        HashSet::new()
    } else {
        let mut restored = HashSet::new();
        loop {
            let found = crate::plain::restore_available(work, &mut ws, isolated)?;
            let lists: Vec<_> = found
                .iter()
                .filter(|id| ws.get(id).is_some_and(|p| p.file.members.is_some()))
                .cloned()
                .collect();
            restored.extend(found);
            if lists.is_empty() {
                break;
            }
            sync_members(work, layout, &ws, &lists, now, &mut report);
            ws = load_workspace()?;
        }
        restored.extend(crate::replay::restore_available(
            work,
            &mut ws,
            isolated,
            &mut tried_replay,
        )?);
        restored
    };
    let mut levels = ws.run_levels()?;
    let mut changed: HashSet<Node> = HashSet::new();
    let mut ran: HashSet<Node> = HashSet::new();
    let mut visited: HashSet<Node> = HashSet::new();
    let mut next = 0;
    while next < levels.len() {
        let level: Vec<Node> = levels[next]
            .iter()
            .filter(|n| !visited.contains(*n))
            .cloned()
            .collect();
        next += 1;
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
            let Some(production) = pair.file.production(&node.production) else {
                continue;
            };
            let plan = Plan {
                selected: &selected,
                explicit,
                changed: &changed,
                ran: &ran,
            };
            let reasons = decide(&ws, &node, pair, production, &plan, opts, now);
            if reasons.is_empty() {
                tracing::debug!(id = %pair.id, production = %production.name, "up to date");
            } else {
                tracing::info!(id = %pair.id, production = %production.name, "planned");
                planned.push((
                    node,
                    reasons,
                    ExecutionPlan {
                        definitions: ws
                            .definition_revisions(pair)
                            .map(|(p, id)| (p.clone(), *id))
                            .collect(),
                        schema_signature: subject_schema::production_signature(pair, production),
                    },
                ));
            }
        }
        if opts.dry_run {
            for (node, reasons, _) in planned {
                let writes = ws
                    .get(&node.pair)
                    .and_then(|p| p.file.production(&node.production))
                    .map(|p| p.writes.clone())
                    .unwrap_or_default();
                report.runs.push(RunReport {
                    id: node.pair.clone(),
                    production: node.production.clone(),
                    writes,
                    reasons,
                    status: None,
                    run: None,
                    content: None,
                    claims: None,
                    pinned: Vec::new(),
                    inputs: Vec::new(),
                    message: None,
                    duration_ms: 0,
                });
                changed.insert(node.clone());
                ran.insert(node);
            }
            continue;
        }
        let results = run_level(layout, &ws, &planned, jobs, now);
        let mut lists = Vec::new();
        for (node, reasons, result, started) in results {
            let run = adopt(work, layout, &ws, &node, reasons, result, started, now);
            ran.insert(node.clone());
            if run.status == Some(RunStatus::Changed) {
                changed.insert(node.clone());
            }
            let writes_subject = run.writes.contains(&Output::Subject);
            if run.status != Some(RunStatus::Failed)
                && writes_subject
                && ws.get(&node.pair).is_some_and(|p| p.file.members.is_some())
            {
                lists.push(node.pair.clone());
            }
            report.runs.push(run);
            // Later levels see what this run adopted.
            ws.reload_pair(layout, &node.pair);
        }
        let recovered =
            crate::replay::restore_available(work, &mut ws, isolated, &mut tried_replay)?;
        restored.extend(recovered);
        if sync_members(work, layout, &ws, &lists, now, &mut report) {
            ws = load_workspace()?;
            levels = ws.run_levels()?;
            next = 0;
        }
    }

    let ran_pairs: HashSet<String> = ran.iter().map(|n| n.pair.clone()).collect();
    report.schema_issues = ws
        .pairs()
        .iter()
        .filter(|pair| !explicit || selected.contains(&pair.id) || ran_pairs.contains(&pair.id))
        .filter_map(|pair| {
            let diagnostics = subject_schema::check_pair(pair);
            (!diagnostics.is_empty()).then(|| SchemaIssue {
                id: pair.id.clone(),
                diagnostics,
            })
        })
        .collect();
    let changed_pairs: HashSet<String> = changed
        .iter()
        .filter(|n| {
            ws.get(&n.pair)
                .and_then(|p| p.file.production(&n.production))
                .is_some_and(Production::writes_subject)
        })
        .map(|n| n.pair.clone())
        .collect();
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
            .file
            .state
            .as_ref()
            .and_then(|s| s.pending.as_ref())
            .is_some_and(|p| p.plain.is_some());
        report.skipped.push(Skipped {
            id: pair.id.clone(),
            code: "locked-snapshot".into(),
            message: if shared_plain {
                format!("{} needs its accepted plaintext snapshot", pair.id)
            } else {
                format!(
                    "{} needs the exact input versions for its accepted snapshot",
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
    pair.file
        .state
        .as_ref()
        .and_then(|s| s.pending.as_ref())
        .is_some_and(|p| p.replay.is_some() || p.plain.is_some())
}

/// Brings the members of `parents` in step with their lists. Returns whether any evidence
/// file was added, moved, or removed (the workspace must then be reloaded).
fn sync_members(
    work: &mut crate::distributed::Worktree,
    layout: &Layout,
    ws: &Workspace,
    parents: &[String],
    now: Timestamp,
    report: &mut UpdateReport,
) -> bool {
    let mut touched = false;
    for parent in parents {
        for change in membership::sync(work, layout, ws, parent, now) {
            touched |= matches!(
                change.action,
                MemberAction::Added | MemberAction::Moved | MemberAction::Removed
            );
            let seen = report.members.iter().any(|c| {
                (&c.parent, &c.key, c.action) == (&change.parent, &change.key, change.action)
            });
            if !seen {
                report.members.push(change);
            }
        }
    }
    touched
}

/// Pairs whose current version of a changed subject matters, that did not run. A member
/// reached only through its list counts only when its own entry changed.
fn affected(ws: &Workspace, changed: &HashSet<String>, ran: &HashSet<String>) -> Vec<String> {
    if changed.is_empty() {
        return Vec::new();
    }
    let dependents = ws.current_dependents_index();
    let mut seen = BTreeSet::new();
    let mut stack: Vec<_> = changed.iter().map(String::as_str).collect();
    while let Some(id) = stack.pop() {
        for dep in dependents.get(id).into_iter().flatten() {
            let list_only = dep.membership.as_ref().is_some_and(|m| m.parent == id)
                && !dep
                    .edges()
                    .iter()
                    .any(|e| e.id == id && e.relation != crate::workspace::Relation::Member);
            if list_only && !member_changed(dep) {
                continue;
            }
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
    selected: &'a HashSet<String>,
    explicit: bool,
    changed: &'a HashSet<Node>,
    ran: &'a HashSet<Node>,
}

fn decide(
    ws: &Workspace,
    node: &Node,
    pair: &Pair,
    production: &Production,
    plan: &Plan<'_>,
    opts: &UpdateOptions,
    now: Timestamp,
) -> Vec<RunReason> {
    let named = plan.explicit && plan.selected.contains(&pair.id);
    // A member its list no longer has only runs when named.
    if pair
        .membership
        .as_ref()
        .is_some_and(|m| m.listed == Some(false))
        && !named
    {
        return Vec::new();
    }
    let upstream: Vec<RunReason> = ws
        .node_dependencies(node)
        .into_iter()
        .filter(|d| plan.changed.contains(d))
        .map(|d| {
            if d.pair == pair.id {
                RunReason::new("input-changed", "the subject changed in this run")
            } else {
                RunReason::new(
                    "input-changed",
                    format!("upstream `{}` changed in this run", d.pair),
                )
            }
        })
        .collect();
    if !plan.explicit || named {
        if opts.force {
            return vec![RunReason::new("forced", "forced")];
        }
        if named {
            return vec![RunReason::new("requested", "requested")];
        }
        if !upstream.is_empty() {
            return upstream;
        }
        return production_reasons(ws, pair, production, now)
            .into_iter()
            .filter(|r| RUN_CODES.contains(&r.code))
            .map(|r| RunReason::new(r.code, r.message))
            .collect();
    }
    if opts.isolated {
        return Vec::new();
    }
    let mut reasons = upstream;
    // Members of a list that ran: new entries and changed entries.
    let parent_ran = pair
        .membership
        .as_ref()
        .is_some_and(|m| plan.ran.iter().any(|n| n.pair == m.parent));
    if parent_ran {
        reasons.extend(
            production_reasons(ws, pair, production, now)
                .into_iter()
                .filter(|r| matches!(r.code, "never-run" | "member-changed" | "output-missing"))
                .map(|r| RunReason::new(r.code, r.message)),
        );
    }
    reasons
}

/// A run that finished successfully and waits to be adopted.
struct Staged {
    reacquired: bool,
    run: String,
    tmp: PathBuf,
    /// The new subject (in `tmp`) and its snapshot.
    output: Option<Version>,
    pinned_editable: Option<Version>,
    inputs: BTreeMap<String, InputVersion>,
    claims: Option<Vec<Claim>>,
    pins: BTreeMap<String, PinRecord>,
    locator: BTreeMap<String, String>,
    plan: ExecutionPlan,
}

#[derive(Clone)]
struct ExecutionPlan {
    definitions: BTreeMap<PathBuf, ObjectId>,
    schema_signature: serde_json::Value,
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
        self.definition(&pair.evid_path)
    }
}

type Ran = (Node, Vec<RunReason>, Result<Staged, Failure>, Instant);

/// A failed run: its id and why.
struct Failure {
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
                .map(|(h, (node, reasons, _))| {
                    let (result, started) = h.join().unwrap_or_else(|_| {
                        (
                            Err(Failure {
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
        node.production,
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
    tracing::info!(id = %node.pair, production = %node.production, run = %run, "running");
    let result = stage(layout, ws, node, plan, &run, &tmp, &mut inputs);
    match result {
        Ok(staged) => Ok(staged),
        Err(message) => {
            let _ = std::fs::remove_dir_all(&tmp);
            tracing::warn!(id = %node.pair, production = %node.production, error = %message, "failed");
            Err(Failure {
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

/// Runs one production in `tmp` and checks everything it returned. Nothing outside `tmp`
/// and the object store is changed.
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
    let production = pair
        .file
        .production(&node.production)
        .ok_or_else(|| format!("`{}` has no production `{}`", pair.id, node.production))?;
    let schema = if subject_schema::checks_subject(pair, production) {
        subject_schema::prepare(pair).map_err(|problem| problem.message)?
    } else {
        None
    };
    let resolver = Resolver::new(ws);
    let store = ws.store();
    let io = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    std::fs::create_dir_all(tmp.join("out")).map_err(|e| io(tmp, e))?;
    plan.validate(pair)?;
    if schema
        .as_ref()
        .map_or(&serde_json::Value::Null, |s| &s.signature)
        != &plan.schema_signature
    {
        return Err("the subject schema changed before execution".into());
    }

    // Store each resolved input version, then materialize that version for the command.
    let mut run_inputs = Vec::new();
    let mut versions = BTreeMap::new();
    for input in &production.inputs {
        let name = input.name().to_owned();
        let version = resolver
            .version_of(input)
            .map_err(|e| format!("input `{name}`: {e}"))?;
        let stored = resolver
            .keep(&version)
            .map_err(|e| format!("input `{name}`: {e}"))?;
        let snapshot = stored.snapshot();
        let storage = stored.storage();
        let fragment = resolver
            .fragment(&stored, input.path(), input.selector())
            .map_err(|e| format!("input `{name}`: {e}"))?;
        let target_name = ws.get(input.id()).map_or_else(|| "input".into(), file_name);
        let dir = tmp.join("inputs").join(&name);
        std::fs::create_dir_all(&dir).map_err(|e| io(&dir, e))?;
        let path = dir.join(target_name);
        stored
            .store(store)
            .materialize_ref(stored.object(), &path)
            .map_err(|e| format!("input `{name}`: {e}"))?;
        if !input.is_fixed()
            && let Some(source) = ws.get(input.id())
            && source.file.content_mode() == ContentMode::Editable
            && let Some(schema) = subject_schema::prepare(source)
                .map_err(|problem| format!("input `{name}`: {}", problem.message))?
        {
            check_schema(
                &format!("input `{name}`"),
                source,
                &schema.check_path(&path),
            )?;
        }
        let path = match input.path() {
            Some(inner) => path.join(inner),
            None => path,
        };
        used.insert(
            name.clone(),
            InputVersion {
                directory: Some(stored.object().kind == evidence_ledger::objects::ObjectKind::Tree),
                id: input.id().to_owned(),
                snapshot,
                storage,
                fragment,
                fixed: input.is_fixed(),
            },
        );
        versions.insert(name.clone(), stored);
        run_inputs.push(RunInput {
            id: input.id().to_owned(),
            name,
            path,
            snapshot: snapshot.to_string(),
            storage,
            reference: input.clone(),
            fixed: input.is_fixed(),
        });
    }

    let supplied_version = |r: &Reference| {
        production
            .inputs
            .iter()
            .find(|i| i.id() == r.id() && !i.is_fixed())
            .and_then(|i| versions.get(i.name()))
    };
    let replaces_claims = production
        .writes_claims()
        .then_some(production.name.as_str());
    let mut deps = storage_policy::subject_dependencies(pair, replaces_claims, &mut |r| {
        if let Some(version) = (!r.is_fixed()).then(|| supplied_version(r)).flatten() {
            return version.storage();
        }
        storage_policy::reference_storage(&resolver, r)
    });
    for input in used.values() {
        deps.add(&input.id, input.storage);
    }
    if production.writes_subject()
        && production.uses_previous_subject()
        && let Some(content) = pair.file.state.as_ref().and_then(|s| s.content.as_ref())
        && content.storage != Some(crate::format::SnapshotStorage::Plain)
    {
        deps.add("previous subject", content.storage);
    }
    let preliminary_storage = deps.decide(&resolver, pair).map_err(|e| e.to_string())?;

    // The current version of the subject, materialized for `{subject}`.
    let subject_dir = tmp.join("subject");
    std::fs::create_dir_all(&subject_dir).map_err(|e| io(&subject_dir, e))?;
    let subject_copy = subject_dir.join(file_name(pair));
    let current = match match pair.file.content_mode() {
        ContentMode::Produced => resolver.current(pair),
        ContentMode::Editable => {
            capture(&pair.subject_path, &pair.subject_rel, preliminary_storage)
        }
    } {
        Ok(version) => {
            match &version {
                Version::Captured {
                    bytes: Some(bytes), ..
                } => {
                    std::fs::write(&subject_copy, bytes.as_slice())
                        .map_err(|e| io(&subject_copy, e))?;
                }
                Version::Captured { path, .. } => {
                    let id = store
                        .put_path_filtered(path, &snapshot_filter)
                        .map_err(|e| format!("subject: {e}"))?;
                    store
                        .materialize(&id, &subject_copy)
                        .map_err(|e| format!("subject: {e}"))?;
                }
                Version::Stored(_, _) | Version::Frozen(_, _) => {
                    version
                        .read_store(store)
                        .materialize_ref(version.object(), &subject_copy)
                        .map_err(|e| format!("subject: {e}"))?;
                }
            }
            Some(version)
        }
        Err(ResolveError::NeverProduced(_) | ResolveError::SubjectMissing(_)) => None,
        Err(e) => return Err(format!("subject: {e}")),
    };

    let state = pair.file.state();
    if !production.writes_subject()
        && let Some(schema) = &schema
    {
        check_schema("subject", pair, &schema.check_path(&subject_copy))?;
    }
    let cache = layout.cache_dir(&pair.id);
    std::fs::create_dir_all(&cache).map_err(|e| io(&cache, e))?;
    let output = tmp.join("out").join(file_name(pair));
    let claims_path = tmp.join("claims.json");
    let reconstruction =
        if state.runs.contains_key(&production.name) || production.reconstruct.is_empty() {
            None
        } else {
            AdoptedSubjects::for_id(layout, &pair.id)
                .map_err(|e| e.to_string())?
                .entry(&pair.id)
                .acquisition
                .filter(|a| a.production == production.name)
        };
    let ctx = RunContext {
        id: pair.id.clone(),
        root: layout.root().to_path_buf(),
        dir: pair.evid_dir().to_path_buf(),
        subject: subject_copy.clone(),
        output: output.clone(),
        claims: claims_path.clone(),
        cache,
        context_file: tmp.join("context.json"),
        inputs: run_inputs,
        reconstruction: reconstruction
            .as_ref()
            .map(|source| source.locator.clone())
            .unwrap_or_default(),
    };
    write_context(
        &ctx,
        pair,
        production,
        run,
        current.as_ref().map(Version::snapshot),
        &state,
    )?;
    let timeout = layout.config().config.execution.timeout.map(|t| t.0);
    let mut action = production.action();
    if reconstruction.is_some() {
        action.run.clone_from(&production.reconstruct);
    }
    let stdout_to = if production.writes_subject() {
        &output
    } else {
        &claims_path
    };
    exec::run_action(&ctx, &action, Some(stdout_to), timeout)?;

    if let Some(name) = &production.marker_input {
        let input = production
            .inputs
            .iter()
            .find(|input| input.name() == name)
            .ok_or_else(|| format!("unknown marker input `{name}`"))?;
        let version = versions
            .get(name)
            .ok_or_else(|| format!("missing captured marker input `{name}`"))?;
        let source = resolver
            .text(version, input.path())
            .map_err(|e| format!("marker input `{name}`: {e}"))?;
        finish_command_markers(&output, &source)?;
    }

    let output_snapshot = if production.writes_subject() {
        if !output.exists() {
            return Err(format!(
                "`{}` succeeded but did not write {{output}} (use `stdout = true` to capture its output)",
                production.program()
            ));
        }
        let snapshot = || {
            evidence_ledger::objects::hash_path_filtered(&output, &snapshot_filter)
                .map_err(|e| e.to_string())
        };
        let checked_snapshot = if let Some(schema) = &schema {
            let text = std::fs::read_to_string(&output).map_err(|e| io(&output, e))?;
            check_schema("output", pair, &schema.check_text(&text))?;
            Some(ObjectId::of(text.as_bytes()))
        } else if let Err(problem) = subject_schema::well_formed(&output, pair.format()) {
            return Err(format!("output is not well-formed: {problem}"));
        } else {
            None
        };
        if let Some(verify) = &pair.file.verify {
            exec::run_action(&ctx, verify, None, timeout)
                .map_err(|e| format!("verification failed: {e}"))?;
        }
        let after = snapshot()?;
        if checked_snapshot.is_some_and(|before| before != after) {
            return Err("output changed during validation".into());
        }
        Some(after)
    } else {
        None
    };
    let reacquired = reconstruction.is_some();
    let locator = match reconstruction {
        Some(source) => {
            let snapshot = output_snapshot.ok_or("reconstruction did not produce a subject")?;
            let proof = source.proof.ok_or("the recorded acquisition has no content identity to verify; update it at the source")?;
            if !proof
                .verifies(
                    layout,
                    &pair.id,
                    evidence_ledger::objects::ObjectRef {
                        digest: snapshot,
                        kind: if output.is_dir() {
                            evidence_ledger::objects::ObjectKind::Tree
                        } else {
                            evidence_ledger::objects::ObjectKind::Blob
                        },
                    },
                )
                .map_err(|error| error.to_string())?
            {
                return Err("reconstructed content does not match the recorded acquisition".into());
            }
            source.locator
        }
        None => exec::locator(&ctx, &action, timeout)?,
    };

    let claims = if production.writes_claims() {
        let returned = read_claims(&claims_path, production)?;
        check_claims(pair, production, &returned)?;
        Some(returned)
    } else {
        None
    };
    let other_version = |r: &Reference| {
        if r.is_fixed() {
            resolver.version_of(r)
        } else {
            supplied_version(r)
                .cloned()
                .ok_or_else(|| ResolveError::UnknownEvidence(r.id().to_owned()))
        }
    };
    let mut claim_versions = BTreeMap::new();
    for reference in claims.iter().flatten().flat_map(|claim| &claim.evidence) {
        if reference.id() != pair.id || reference.is_fixed() {
            let version = claim_versions
                .entry((reference.id(), reference.version()))
                .or_insert_with(|| other_version(reference));
            deps.add(
                reference.id(),
                version.as_ref().ok().and_then(Version::storage),
            );
        }
    }
    let storage = deps.decide(&resolver, pair).map_err(|e| e.to_string())?;
    let new_subject = output_snapshot.map(|snapshot| Version::Captured {
        snapshot,
        path: output,
        bytes: None,
        storage,
    });
    let mut pinned_editable = None;
    let mut pins = BTreeMap::new();
    if let Some(returned) = &claims {
        let subject_version = new_subject
            .clone()
            .or(current)
            .ok_or_else(|| "claims need a subject, and it does not exist".to_owned())?;
        let subject_version = match subject_version {
            Version::Captured {
                snapshot, bytes, ..
            } if new_subject.is_none() => {
                let captured = Version::Captured {
                    snapshot,
                    path: subject_copy,
                    bytes,
                    storage,
                };
                pinned_editable = Some(captured.clone());
                captured
            }
            Version::Frozen(snapshot, _) if new_subject.is_none() => {
                let captured = Version::Frozen(snapshot, storage);
                pinned_editable = Some(captured.clone());
                captured
            }
            v => v,
        };
        let text = resolver
            .text(&subject_version, None)
            .map_err(|e| format!("claims: subject: {e}"))?;
        let by = format!("production:{}", production.name);
        let source = PinSource {
            at: Timestamp::now(),
            by: Some(&by),
            run: Some(run),
        };
        let mut problems = Vec::new();
        for claim in returned {
            let version_of = |r: &Reference| -> std::result::Result<Version, ResolveError> {
                if r.id() == pair.id && !r.is_fixed() {
                    return Ok(subject_version.clone());
                }
                claim_versions
                    .get(&(r.id(), r.version()))
                    .cloned()
                    .ok_or_else(|| ResolveError::UnknownEvidence(r.id().to_owned()))?
            };
            match pin::build(
                &resolver,
                claim,
                &subject_version,
                &text,
                &version_of,
                &source,
            ) {
                Ok(record) => {
                    pins.insert(claim.id.clone(), record);
                }
                Err(e) => problems.push(format!("claim `{}`: {}", claim.id, e.join("; "))),
            }
        }
        if !problems.is_empty() {
            return Err(format!(
                "claims contract violated (nothing adopted): {}",
                problems.join("; ")
            ));
        }
    }
    Ok(Staged {
        reacquired,
        run: run.to_owned(),
        tmp: tmp.to_path_buf(),
        output: new_subject,
        pinned_editable,
        inputs: used.clone(),
        claims,
        pins,
        locator,
        plan: plan.clone(),
    })
}

fn check_schema(label: &str, pair: &Pair, problems: &[String]) -> Result<(), String> {
    if let Some(spec) = &pair.file.schema
        && !problems.is_empty()
    {
        return Err(format!(
            "{label} does not match schema {}: {}",
            subject_schema::label(spec),
            problems.join("; ")
        ));
    }
    Ok(())
}

/// Replaces the command's range list with the marked document before it can be adopted.
fn finish_command_markers(output: &Path, source: &str) -> Result<(), String> {
    if !std::fs::symlink_metadata(output).is_ok_and(|meta| meta.is_file()) {
        return Err("command markers: expected a JSON range list in {output}".into());
    }
    let ranges = std::fs::read_to_string(output)
        .map_err(|e| format!("command markers: cannot read {{output}}: {e}"))?;
    let marked = span_select::with_command_markers(source, &ranges).map_err(|e| e.to_string())?;
    // Remove the command's file before writing so even a hard-linked output is left intact
    // at its other paths.
    std::fs::remove_file(output).map_err(|e| format!("command markers: {e}"))?;
    std::fs::write(output, marked).map_err(|e| format!("command markers: {e}"))
}

/// The JSON a claims-writing production returns.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ClaimsOutput {
    claims: Vec<Claim>,
}

fn read_claims(path: &Path, production: &Production) -> Result<Vec<Claim>, String> {
    let text = std::fs::read_to_string(path).map_err(|_| {
        format!(
            "`{}` succeeded but did not write {{claims}} (an empty set is `{{\"claims\": []}}`)",
            production.program()
        )
    })?;
    let parsed: ClaimsOutput = serde_json::from_str(&text)
        .map_err(|e| format!("claims contract violated: {{claims}} is not valid: {e}"))?;
    Ok(parsed.claims)
}

/// Checks that generated claims belong to the production's namespace and that claim IDs
/// remain unique after replacing the previous set. Generated claims may reference the
/// subject, the production's inputs, and fixed revisions.
fn check_claims(pair: &Pair, production: &Production, claims: &[Claim]) -> Result<(), String> {
    let mut problems = Vec::new();
    let mut seen = HashSet::new();
    let state = pair.file.state();
    for claim in claims {
        if !production.owns(&claim.id) {
            problems.push(format!(
                "`{}` is outside the namespace `{}`",
                claim.id,
                production.namespace.as_deref().unwrap_or_default()
            ));
        }
        if !seen.insert(claim.id.as_str()) {
            problems.push(format!("`{}` is returned twice", claim.id));
        }
        if pair.file.claims.iter().any(|c| c.id == claim.id)
            || state
                .generated
                .iter()
                .any(|(p, cs)| *p != production.name && cs.iter().any(|c| c.id == claim.id))
        {
            problems.push(format!("`{}` collides with another claim", claim.id));
        }
        if claim.evidence.is_empty() {
            problems.push(format!("`{}` has no evidence", claim.id));
        }
        for r in &claim.evidence {
            if r.detail().alias.is_some() {
                problems.push(format!("`{}`: `as` is only for inputs", claim.id));
            }
            let allowed = r.is_fixed()
                || r.id() == pair.id
                || production
                    .inputs
                    .iter()
                    .any(|i| i.id() == r.id() && !i.is_fixed());
            if !allowed {
                problems.push(format!(
                    "`{}` references `{}`, which is neither the subject, an input of `{}`, nor a \
                     fixed revision (input-contract)",
                    claim.id,
                    r.key(),
                    production.name
                ));
            }
            if r.is_fixed() && r.revision().is_none() {
                problems.push(format!(
                    "`{}`: a fixed reference needs an explicit revision",
                    claim.id
                ));
            }
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "claims contract violated (nothing adopted): {}",
            problems.join("; ")
        ))
    }
}

/// Adopts a staged run, or records a failed attempt, and reports it.
#[allow(clippy::too_many_arguments)]
fn adopt(
    work: &mut crate::distributed::Worktree,
    layout: &Layout,
    ws: &Workspace,
    node: &Node,
    reasons: Vec<RunReason>,
    result: Result<Staged, Failure>,
    started: Instant,
    now: Timestamp,
) -> RunReport {
    let pair = ws.get(&node.pair);
    let writes = pair
        .and_then(|p| p.file.production(&node.production))
        .map(|p| p.writes.clone())
        .unwrap_or_default();
    let mut report = RunReport {
        id: node.pair.clone(),
        production: node.production.clone(),
        writes,
        reasons,
        status: Some(RunStatus::Failed),
        run: None,
        content: None,
        claims: None,
        pinned: Vec::new(),
        inputs: Vec::new(),
        message: None,
        duration_ms: 0,
    };
    let Some(pair) = pair else {
        report.message = Some("the evidence disappeared during the run".into());
        return report;
    };
    let versions: Vec<_> = match &result {
        Ok(staged) => &staged.inputs,
        Err(failure) => &failure.inputs,
    }
    .values()
    .map(|i| (i.snapshot.to_string(), i.storage))
    .collect();
    let mut event = Event::new(now, "run", "failed");
    event.versions = versions;
    event.production = Some(node.production.clone());
    event.duration_ms = Some(u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX));
    let finished = match result {
        Ok(staged) => {
            report.run = Some(staged.run.clone());
            report.inputs = inputs_used(&staged.inputs);
            let tmp = staged.tmp.clone();
            let adopted = adopt_staged(
                work,
                layout,
                ws,
                pair,
                node,
                &staged,
                now,
                &mut report,
                &mut event,
            );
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
            report.claims = None;
            report.pinned.clear();
            report.message = Some(message.clone());
            event.status = "failed".into();
            fill_event(&mut event, &report);
            if let Err(e) = record_failure(
                layout,
                ws,
                pair,
                node,
                report.run.as_deref(),
                &message,
                now,
                &event,
            ) {
                tracing::warn!(id = %pair.id, error = %e, "recording a failed attempt");
            }
        }
    }
    report
}

fn fill_event(event: &mut Event, report: &RunReport) {
    event.run.clone_from(&report.run);
    event.snapshot = report.content.as_ref().map(|c| c.snapshot.clone());
    event.previous = report.content.as_ref().and_then(|c| c.previous.clone());
    event.inputs = report
        .inputs
        .iter()
        .map(|i| (i.name.clone(), i.snapshot.clone()))
        .collect();
    event.claims.clone_from(&report.pinned);
    event.message.clone_from(&report.message);
}

fn finish_event(event: &mut Event, pair: &Pair, report: &RunReport, state: &crate::format::State) {
    fill_event(event, report);
    if report.content.is_some() {
        event.versions.extend(
            pair.file
                .state
                .as_ref()
                .and_then(|s| s.content.as_ref())
                .map(|c| (c.snapshot.to_string(), c.storage)),
        );
        event.versions.extend(
            state
                .content
                .as_ref()
                .map(|c| (c.snapshot.to_string(), c.storage)),
        );
    }
    event.locator = state
        .runs
        .get(&report.production)
        .map(|r| r.locator.clone())
        .unwrap_or_default();
    event.pins = report
        .pinned
        .iter()
        .filter_map(|c| state.pins.get(c).map(|p| PinEvent::of(c, p)))
        .collect();
    event.versions.extend(
        report
            .pinned
            .iter()
            .filter_map(|id| state.pins.get(id))
            .flat_map(pin::recorded_versions),
    );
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
    work: &mut crate::distributed::Worktree,
    layout: &Layout,
    ws: &Workspace,
    pair: &Pair,
    node: &Node,
    staged: &Staged,
    now: Timestamp,
    report: &mut RunReport,
    event: &mut Event,
) -> Result<RunStatus, String> {
    let text = staged.plan.validate(pair)?;
    let production = pair
        .file
        .production(&node.production)
        .ok_or("the production disappeared during the run")?;
    if subject_schema::production_signature(pair, production) != staged.plan.schema_signature {
        return Err("the subject schema changed during the run; nothing was adopted".into());
    }
    let mut lock = AdoptedSubjects::for_id(layout, &pair.id).map_err(|e| e.to_string())?;
    let mut state = lock
        .state(layout, &text)
        .and_then(crate::protection::writable)
        .map_err(|e| format!("{}: {e}", pair.evid_rel))?;
    if state.pins_locked && !staged.pins.is_empty() {
        return Err(
            "the existing shared pins are encrypted; open them before replacing them".into(),
        );
    }
    let previous = lock.shared(&text).map_err(|e| e.to_string())?;
    let previous_state = state.clone();
    let mut changed = false;
    let resolver = Resolver::new(ws);

    let mut published_subject = staged
        .pinned_editable
        .as_ref()
        .map(|v| (v.object(), v.storage()));
    let mut tx = layout.journal().begin("run").map_err(|e| e.to_string())?;
    let layout = &layout.staging(&mut tx).map_err(|e| e.to_string())?;
    if let Some(
        version @ Version::Captured {
            path: output,
            snapshot,
            storage,
            ..
        },
    ) = &staged.output
    {
        let stored = resolver.keep(version).map_err(|e| e.to_string())?;
        if stored.snapshot() != *snapshot {
            return Err("the staged output changed during the run".into());
        }
        published_subject = Some((stored.object(), stored.storage()));
        let directory = stored.object().kind == evidence_ledger::objects::ObjectKind::Tree;
        let previous = state.content.as_ref().map(|c| c.snapshot);
        let content_changed = previous != Some(*snapshot)
            || state
                .content
                .as_ref()
                .and_then(|c| c.directory)
                .is_some_and(|old| old != directory);
        changed |=
            content_changed || state.content.as_ref().and_then(|c| c.storage) != Some(*storage);
        if disk_snapshot(&pair.subject_path) != Some(*snapshot)
            || pair.subject_path.is_dir() != directory
        {
            tx.stage_path(&pair.subject_path, output)
                .map_err(|e| e.to_string())?;
        }
        state.content = Some(ContentRecord {
            directory: Some(directory),
            snapshot: *snapshot,
            storage: Some(*storage),
            updated_at: if content_changed {
                now
            } else {
                state.content.as_ref().map_or(now, |c| c.updated_at)
            },
            production: Some(production.name.clone()),
            run: Some(staged.run.clone()),
        });
        state.shared_baseline = None;
        report.content = Some(ContentChange {
            changed: content_changed,
            snapshot: snapshot.to_string(),
            previous: previous.map(|p| p.to_string()),
        });
    }
    if let Some(version) = &staged.pinned_editable {
        resolver.keep(version).map_err(|e| e.to_string())?;
        state.shared_baseline = None;
    }
    if let Some(claims) = &staged.claims {
        let old = state.generated.remove(&production.name).unwrap_or_default();
        let mut changes = ClaimChanges::default();
        for c in claims {
            match old.iter().find(|o| o.id == c.id) {
                None => changes.added.push(c.id.clone()),
                Some(o) if fingerprint::claim(o) != fingerprint::claim(c) => {
                    changes.updated.push(c.id.clone());
                }
                Some(_) => changes.unchanged.push(c.id.clone()),
            }
        }
        for o in &old {
            if !claims.iter().any(|c| c.id == o.id) {
                changes.removed.push(o.id.clone());
                state.pins.remove(&o.id);
            }
        }
        changed |=
            !changes.added.is_empty() || !changes.updated.is_empty() || !changes.removed.is_empty();
        for (id, record) in &staged.pins {
            state.pins.insert(id.clone(), record.clone());
        }
        report.pinned = staged.pins.keys().cloned().collect();
        if !claims.is_empty() {
            state
                .generated
                .insert(production.name.clone(), claims.clone());
        }
        report.claims = Some(changes);
    }
    let fingerprint =
        fingerprint::production(&pair.file, production, &staged.plan.schema_signature);
    if let Some((output, _)) = published_subject
        && staged.output.is_some()
        && production.writes_subject()
    {
        use crate::format::SubjectObservation;
        let previous = previous_state
            .runs
            .get(&production.name)
            .filter(|run| run.fingerprint == fingerprint && run.inputs == staged.inputs)
            .and_then(|run| {
                previous_state
                    .content
                    .as_ref()
                    .filter(|c| run.subject == Some(c.snapshot))
            });
        state.observation = Some(match previous {
            _ if staged.reacquired => SubjectObservation::Reacquired,
            Some(old) if old.directory.is_some() => {
                if old.snapshot == output.digest
                    && old.directory
                        == Some(output.kind == evidence_ledger::objects::ObjectKind::Tree)
                {
                    SubjectObservation::RerunMatched
                } else {
                    SubjectObservation::RerunDiffered
                }
            }
            _ => SubjectObservation::Executed,
        });
    }
    state.runs.insert(
        production.name.clone(),
        RunRecord {
            run: Some(staged.run.clone()),
            at: now,
            fingerprint,
            subject: staged.output.as_ref().map(Version::snapshot),
            subject_storage: staged.output.as_ref().and_then(Version::storage),
            inputs: staged.inputs.clone(),
            claims: staged
                .claims
                .as_ref()
                .map(|cs| cs.iter().map(|c| c.id.clone()).collect()),
            namespace: production.namespace.clone(),
            locator: staged.locator.clone(),
        },
    );
    state.failures.remove(&production.name);
    if let Some(current) = pair.membership.as_ref().and_then(|m| m.current.clone()) {
        state.member = Some(current);
    }
    let version = if let Some(subject) = published_subject {
        Some(subject)
    } else if let Some(content) = &state.content {
        resolver
            .stored(content.snapshot, content.storage, content.directory)
            .ok()
            .map(|v| (v.object(), v.storage()))
    } else {
        None
    };
    let replay = crate::replay::publish(
        layout,
        &resolver,
        pair,
        &state,
        version,
        previous
            .replay
            .as_ref()
            .map(|replay| (replay, &previous_state)),
    )
    .map_err(|e| e.to_string())?;
    let plain = if let Some(subject) = published_subject {
        crate::plain::publish(layout, ws.store(), pair, subject).map_err(|e| e.to_string())?
    } else {
        previous.plain
    };
    let acquisition = if production.is_acquisition() && !production.reconstruct.is_empty() {
        let snapshot = state
            .content
            .as_ref()
            .ok_or("acquisition did not produce a subject")?
            .snapshot;
        let previous_proof = previous
            .acquisition
            .filter(|old| old.production == production.name && old.locator == staged.locator)
            .and_then(|old| old.proof);
        let proof = match previous_proof {
            Some(proof)
                if previous_state.content.as_ref().is_none_or(|c| {
                    c.snapshot == snapshot
                        && state.content.as_ref().is_some_and(|new| {
                            new.storage == c.storage && new.directory == c.directory
                        })
                }) =>
            {
                proof
            }
            _ => crate::replay::AcquisitionProof::new(
                layout,
                pair,
                published_subject.ok_or("missing acquired subject")?.0,
                state.content.as_ref().and_then(|c| c.storage),
            )
            .map_err(|error| error.to_string())?,
        };
        Some(crate::distributed::Acquisition {
            production: production.name.clone(),
            locator: staged.locator.clone(),
            proof: Some(proof),
        })
    } else if production.writes_subject() {
        None
    } else {
        previous.acquisition
    };
    let shared = crate::protection::SharedSnapshots {
        replay,
        plain,
        acquisition,
    };
    lock.stage_state(layout, &mut tx, &text, &state, shared)
        .map_err(|e| format!("{}: {e}", pair.evid_rel))?;
    let status = if changed {
        RunStatus::Changed
    } else {
        RunStatus::Unchanged
    };
    event.status = status.as_str().into();
    finish_event(event, pair, report, &state);
    history::stage(layout, &mut tx, &pair.id, event).map_err(|e| e.to_string())?;
    let observation = record_observation(
        layout,
        pair,
        &text,
        &state,
        &node.production,
        version.map(|(object, _)| object),
    )
    .map_err(|e| e.to_string())?;
    let transition = work
        .stage_subject(
            pair,
            &text,
            state.content.as_ref().map(|c| c.snapshot),
            version.map(|(object, _)| object),
            lock.entry(&crate::adoption::identity(&text).map_err(|e| e.to_string())?),
            crate::distributed::RecordKind::Run,
            Some(observation),
            now,
            &mut tx,
        )
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    work.accept(transition);
    Ok(status)
}

/// Publish the producer's observation separately from the participant's decision to adopt it.
fn record_observation(
    layout: &Layout,
    pair: &Pair,
    definition: &str,
    state: &crate::format::State,
    production: &str,
    output: Option<evidence_ledger::objects::ObjectRef>,
) -> Result<crate::distributed::ObservationRef> {
    use crate::format::SnapshotStorage;
    use evidence_ledger::Domain;
    let run = state
        .runs
        .get(production)
        .ok_or_else(|| Error::Invalid("missing execution observation".into()))?;
    let public = run.subject_storage == Some(SnapshotStorage::Plain)
        && run
            .inputs
            .values()
            .all(|input| input.storage == Some(SnapshotStorage::Plain))
        && pair.file.storage.as_ref().and_then(|s| s.encryption) != Some(true)
        && !pair
            .file
            .production(production)
            .is_some_and(Production::is_acquisition);
    let mut observed = run.clone();
    observed.run = None;
    if public {
        observed.claims = None;
    }
    // Locators can contain credentials. They belong to the protected acquisition contract.
    observed.locator.clear();
    let body = zeroize::Zeroizing::new(serde_json::to_vec(&serde_json::json!({
        "version": 1, "id": pair.id, "definition": ObjectId::of(definition.as_bytes()),
        "production": production, "run": observed, "output": output, "observation": state.observation
    })).map_err(|e| Error::Invalid(e.to_string()))?);
    let shared = layout.shared_objects();
    let object = if public {
        shared.put(Domain::Plain, body.as_slice())?
    } else {
        let key = layout
            .definition_key(true)?
            .ok_or_else(|| Error::Invalid("missing observation key".into()))?;
        let encrypted = key
            .seal(pair.id.as_bytes(), &body)
            .map_err(|e| Error::io(&pair.evid_path, e))?;
        shared.put(Domain::Replay, encrypted.as_slice())?
    };
    Ok(crate::distributed::ObservationRef {
        object,
        sealed: !public,
    })
}

/// Records a failed attempt. Adopted content, run records, claims, and pins stay as they were.
#[allow(clippy::too_many_arguments)]
fn record_failure(
    layout: &Layout,
    ws: &Workspace,
    pair: &Pair,
    node: &Node,
    run: Option<&str>,
    message: &str,
    now: Timestamp,
    event: &Event,
) -> Result<()> {
    let text =
        std::fs::read_to_string(&pair.evid_path).map_err(|e| Error::io(&pair.evid_path, e))?;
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
        .state(layout, &text)
        .and_then(crate::protection::writable)
        .map_err(Error::Invalid)?;
    state.failures.insert(
        node.production.clone(),
        FailedAttempt {
            at: now,
            run: run.map(str::to_owned),
            message: message.to_owned(),
        },
    );
    let shared = lock.shared(&text)?;
    let mut tx = layout.journal().begin("failed-run")?;
    lock.stage_state(layout, &mut tx, &text, &state, shared)?;

    history::stage(layout, &mut tx, &pair.id, event)?;
    Ok(tx.commit()?)
}

/// Writes the `{context}` file with what a command (e.g. an AI agent) needs to know
/// about the run.
fn write_context(
    ctx: &RunContext,
    pair: &Pair,
    production: &Production,
    run: &str,
    current: Option<ObjectId>,
    state: &crate::format::State,
) -> Result<(), String> {
    #[derive(Serialize)]
    struct Previous<'a> {
        #[serde(skip_serializing_if = "Option::is_none")]
        snapshot: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        locator: Option<&'a BTreeMap<String, String>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        claims: Option<&'a Vec<Claim>>,
    }
    #[derive(Serialize)]
    struct ContextFile<'a> {
        version: u32,
        id: &'a str,
        run: &'a str,
        production: &'a str,
        writes: &'a [Output],
        #[serde(skip_serializing_if = "Option::is_none")]
        namespace: Option<&'a str>,
        content: crate::format::ContentMode,
        #[serde(skip_serializing_if = "Option::is_none")]
        title: Option<&'a str>,
        subject: &'a Path,
        #[serde(skip_serializing_if = "Option::is_none")]
        subject_snapshot: Option<String>,
        evidence_file: &'a Path,
        output: &'a Path,
        claims: &'a Path,
        inputs: &'a [RunInput],
        previous: Previous<'a>,
    }
    let file = ContextFile {
        version: 1,
        id: &pair.id,
        run,
        production: &production.name,
        writes: &production.writes,
        namespace: production.namespace.as_deref(),
        content: pair.file.content_mode(),
        title: pair.file.title.as_deref(),
        subject: &ctx.subject,
        subject_snapshot: current.map(|c| c.to_string()),
        evidence_file: &pair.evid_path,
        output: &ctx.output,
        claims: &ctx.claims,
        inputs: &ctx.inputs,
        previous: Previous {
            snapshot: state.content.as_ref().map(|c| c.snapshot.to_string()),
            locator: state.runs.get(&production.name).map(|r| &r.locator),
            claims: state.generated.get(&production.name),
        },
    };
    let text = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    std::fs::write(&ctx.context_file, text)
        .map_err(|e| format!("{}: {e}", ctx.context_file.display()))
}

impl Workspace {
    /// Re-reads one pair's evidence file (after an adoption changed its state).
    pub(crate) fn reload_pair(&mut self, layout: &Layout, id: &str) {
        let Some(pair) = self.get(id) else { return };
        let Ok(text) = std::fs::read_to_string(&pair.evid_path) else {
            return;
        };
        let Ok(state) = crate::protection::state_in(layout, id, &text) else {
            return;
        };
        if let Some(pair) = self.get_mut(id) {
            pair.file.state = (!state.is_empty()).then_some(state);
        }
    }
}
