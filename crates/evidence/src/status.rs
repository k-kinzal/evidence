//! Status of knowledge, commands, and manual evidence entries.
//!
//! Evaluation compares current versions with records without writing. Run success,
//! matching pins, elapsed intervals, outside modifications, schema compliance, and
//! differences between fixed revisions and current versions are reported separately.
//! Notices never change health.

use std::collections::BTreeSet;
use std::fmt;

use evidence_ledger::objects::ObjectId;
use jiff::Timestamp;
use serde::Serialize;

use crate::fingerprint;
use crate::format::{
    Command, EvidenceEntry, FromRefs, Interval, KnowledgeOrigin, RefVersion, Reference,
};
use crate::reliability::{Node, UnreliableGround};
use crate::snapshot::{ResolveError, Resolver, Version, disk_object};
use crate::state::{RunRecord, SnapshotStorage};
use crate::storage_policy;
use crate::subject_schema;
use crate::workspace::{Knowledge, Workspace};

/// Overall health of a piece of knowledge, ordered from best to worst.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Currency {
    /// Nothing to do.
    Ok,
    /// A command's refresh interval elapsed.
    Due,
    /// A query of an evidence entry selects knowledge that did not exist when it was pinned.
    Suspect,
    /// Something changed since it was last recorded: an input, a definition, a cited or
    /// referenced range, or an evidence entry was never pinned.
    Stale,
    /// A produced subject was changed outside the tool since it was adopted.
    Modified,
    /// The last attempt of a command failed.
    Failed,
    /// The subject does not exist.
    Missing,
    /// Something cannot be resolved (unknown references, unresolvable ranges or revisions,
    /// or subject schema violations).
    Broken,
}

impl Currency {
    /// Lowercase name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Due => "due",
            Self::Suspect => "suspect",
            Self::Stale => "stale",
            Self::Modified => "modified",
            Self::Failed => "failed",
            Self::Missing => "missing",
            Self::Broken => "broken",
        }
    }
}

impl fmt::Display for Currency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One reason contributing to a health.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reason {
    /// Health this reason implies.
    pub currency: Currency,
    /// Stable code.
    pub code: &'static str,
    /// Explanation.
    pub message: String,
}

impl Reason {
    pub(crate) fn new(currency: Currency, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            currency,
            code,
            message: message.into(),
        }
    }
}

/// Information that never changes health (e.g. a fixed revision differs from the current
/// version of its target).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Notice {
    /// Stable code.
    pub code: &'static str,
    /// Refinement of the code (`fragment-differs`, `other-revision`, …).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<&'static str>,
    /// Explanation.
    pub message: String,
}

/// Status of a manual evidence entry, ordered by display priority (the worst status wins
/// where entries overlap).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ClaimState {
    /// Everything resolves and matches the pin. (The recorded versions still apply; this does
    /// not prove the statement true.)
    Matched,
    /// Everything pinned still matches, but a query selects something new: the statement may
    /// need to take it into account.
    Suspect,
    /// Needs a new pin: never pinned, or the definition, covered range, or a referenced range
    /// changed.
    Stale,
    /// Something cannot be resolved.
    Broken,
}

impl ClaimState {
    /// Lowercase name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Matched => "matched",
            Self::Suspect => "suspect",
            Self::Stale => "stale",
            Self::Broken => "broken",
        }
    }
}

impl fmt::Display for ClaimState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A cause of an evidence entry's health.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClaimReason {
    /// Health this cause implies.
    pub state: ClaimState,
    /// Stable code (`unpinned`, `definition-changed`, `subject-changed`, `reference-changed`,
    /// `newly-selected`, `query-invalid`, `range-unresolvable`, `unknown-evidence`, `revision-missing`, …).
    pub code: &'static str,
    /// Explanation.
    pub message: String,
}

/// One direct citation of a claim, as resolved now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReferenceStatus {
    /// Typed reference, including the selected path and range.
    #[serde(skip)]
    pub reference: Reference,
    /// Version confirmed by the matching pin.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pinned_snapshot: Option<ObjectId>,
    #[serde(skip)]
    pub(crate) pinned_storage: Option<SnapshotStorage>,
    #[serde(skip)]
    pub(crate) pinned_directory: bool,
    /// Reference key.
    pub key: String,
    /// Resolved Ledger evidence id (or declared target string when unresolved).
    pub id: String,
    /// The fixed revision, when the reference names one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    /// The snapshot it resolves to now (`None` when it cannot be resolved).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<String>,
}

/// Status of one claim.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClaimStatus {
    /// Version of the subject when this entry was confirmed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pinned_subject: Option<ObjectId>,
    /// Entry explicit id or derived key.
    pub id: String,
    /// Health (the worst cause).
    pub state: ClaimState,
    /// Lines of the subject the entry is about (1-based, inclusive), when resolvable.
    pub lines: Option<(usize, usize)>,
    /// Reference keys.
    pub evidence: Vec<String>,
    /// References, resolved.
    pub references: Vec<ReferenceStatus>,
    /// Every cause (empty when matched).
    pub reasons: Vec<ClaimReason>,
    /// Information that does not change health.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notices: Vec<Notice>,
    /// Suggested fix (e.g. the new location of moved text). Never applied automatically.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<String>,
    /// Note from the definition.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Why the definition marks this entry unreliable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unreliable: Option<String>,
    /// Entries marked unreliable that this one rests on.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unreliable_grounds: Vec<UnreliableGround>,
    /// When the pin was recorded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pinned_at: Option<Timestamp>,
    /// Who recorded the pin.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pinned_by: Option<String>,
    /// The run that recorded the pin.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pinned_run: Option<String>,
}

impl ClaimStatus {
    fn push(&mut self, state: ClaimState, code: &'static str, message: impl Into<String>) {
        self.state = self.state.max(state);
        self.reasons.push(ClaimReason {
            state,
            code,
            message: message.into(),
        });
    }
}

/// Status of one automated command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommandStatus {
    /// Command name.
    pub name: String,
    /// Reasons to run it (empty when nothing changed).
    pub reasons: Vec<Reason>,
    /// When it last succeeded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub succeeded_at: Option<Timestamp>,
    /// When it last failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed_at: Option<Timestamp>,
    /// Why the definition marks what the command yields unreliable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unreliable: Option<String>,
    /// Entries marked unreliable that its inputs rest on.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unreliable_grounds: Vec<UnreliableGround>,
}

/// Status of a piece of knowledge.
#[derive(Debug, Clone, Serialize)]
pub struct KnowledgeStatus {
    /// The latest local recovery or execution observation for the adopted subject.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub observation: Option<crate::state::SubjectObservation>,
    /// Evidence id.
    pub id: String,
    /// Whether the subject is editable or produced.
    pub origin: KnowledgeOrigin,
    /// Overall health (the worst reason).
    pub currency: Currency,
    /// Reasons (empty when `ok`).
    pub reasons: Vec<Reason>,
    /// Information that does not change health.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notices: Vec<Notice>,
    /// Subject path relative to the project root.
    pub subject: String,
    /// Project-relative definition address. Addresses of template-rendered definitions are logical.
    pub evid: String,
    /// Grounds of a definition rendered by a template.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub derivation: Option<crate::Derivation>,
    /// The current version of the subject (adopted, or captured from the file).
    pub snapshot: Option<String>,
    /// Automated commands.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<CommandStatus>,
    /// Manual evidence entries.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub claims: Vec<ClaimStatus>,
}

impl KnowledgeStatus {
    fn push(&mut self, reason: Reason) {
        self.currency = self.currency.max(reason.currency);
        self.reasons.push(reason);
    }
}

/// Maximum size of covered text kept as a re-anchoring hint.
pub(crate) const ANCHOR_LIMIT: usize = 4096;

/// Computes the status of all knowledge.
pub(crate) fn statuses(ws: &Workspace, now: Timestamp) -> Vec<KnowledgeStatus> {
    statuses_with(&Resolver::for_inspection(ws), now)
}

pub(crate) fn statuses_with(resolver: &Resolver<'_>, now: Timestamp) -> Vec<KnowledgeStatus> {
    resolver
        .ws
        .knowledge()
        .iter()
        .map(|p| status_with(resolver, p, now))
        .collect()
}

/// Computes the status of one piece of knowledge at time `now`.
pub(crate) fn status(ws: &Workspace, knowledge: &Knowledge, now: Timestamp) -> KnowledgeStatus {
    status_with(&Resolver::for_inspection(ws), knowledge, now)
}

fn status_with(resolver: &Resolver<'_>, knowledge: &Knowledge, now: Timestamp) -> KnowledgeStatus {
    let ws = resolver.ws;
    let file = &knowledge.definition;
    let state = knowledge.state();
    let mode = file.origin();
    let mut out = KnowledgeStatus {
        observation: state.observation,
        id: knowledge.id.clone(),
        origin: mode,
        currency: Currency::Ok,
        reasons: Vec::new(),
        notices: Vec::new(),
        subject: knowledge.subject_rel.clone(),
        evid: knowledge.evid_rel.clone(),
        derivation: knowledge.derivation().cloned(),
        snapshot: None,
        commands: Vec::new(),
        claims: Vec::new(),
    };

    if let Some((entry, cmd_name, cmd)) = file.subject_producer() {
        for r in entry.from.refs() {
            if !r.is_fixed() && ws.resolve_ref(knowledge, r).is_none() {
                out.push(Reason::new(
                    Currency::Broken,
                    "unknown-ref",
                    format!("input `{}` is unknown evidence", r.target),
                ));
            }
        }
        if let Some(cmd) = cmd {
            let reasons: Vec<_> =
                command_reasons_with(resolver, knowledge, entry, cmd_name, cmd, now)
                    .into_iter()
                    .map(CommandReason::report)
                    .collect();
            let record = state.runs.get(cmd_name);
            let failure = state.failures.get(cmd_name);
            for r in &reasons {
                out.push(Reason::new(
                    r.currency,
                    r.code,
                    format!("{cmd_name}: {}", r.message),
                ));
            }
            let (unreliable_grounds, notices) = reliability(resolver, knowledge, entry);
            out.notices.extend(notices.into_iter().map(|n| Notice {
                message: format!("{cmd_name}: {}", n.message),
                ..n
            }));
            out.commands.push(CommandStatus {
                name: cmd_name.to_owned(),
                reasons,
                succeeded_at: record.map(|r| r.at),
                failed_at: failure.map(|f| f.at),
                unreliable: entry.unreliable.clone(),
                unreliable_grounds,
            });
        }
    }

    if mode == KnowledgeOrigin::Written && !knowledge.subject_path.exists() {
        out.push(Reason::new(
            Currency::Missing,
            "subject-missing",
            "subject file does not exist",
        ));
    }

    if file.schema.is_some() {
        for diag in subject_schema::check_knowledge(knowledge, ws.root()) {
            out.push(Reason::new(
                Currency::Broken,
                "subject-schema",
                diag.message,
            ));
        }
    }

    let evals = evaluate_claims_at(resolver, knowledge, now);
    for eval in &evals {
        let c = &eval.status;
        let causes = || {
            c.reasons
                .iter()
                .map(|r| r.message.as_str())
                .collect::<Vec<_>>()
                .join("; ")
        };
        match c.state {
            ClaimState::Broken => out.push(Reason::new(
                Currency::Broken,
                "claim-broken",
                format!("evidence `{}`: {}", c.id, causes()),
            )),
            ClaimState::Stale => out.push(Reason::new(
                Currency::Stale,
                "claim-stale",
                format!("evidence `{}`: {}", c.id, causes()),
            )),
            ClaimState::Suspect => out.push(Reason::new(
                Currency::Suspect,
                "claim-suspect",
                format!("evidence `{}`: {}", c.id, causes()),
            )),
            ClaimState::Matched => {}
        }
        for n in &c.notices {
            out.notices.push(Notice {
                code: n.code,
                detail: n.detail,
                message: format!("evidence `{}`: {}", c.id, n.message),
            });
        }
    }
    out.claims = evals.into_iter().map(|e| e.status).collect();
    out.snapshot = resolver.current_snapshot(knowledge).map(|s| s.to_string());
    out
}

/// Facts about one command. Codes and messages are the public report of a fact.
/// The planner also considers requests, upstream changes and retry suppression.
pub(crate) enum CommandReason {
    NeverRun { missing: bool },
    CommandChanged(&'static str),
    InputChanged(String),
    StorageChanged(String),
    Due(Interval, Timestamp),
    OutputMissing,
    Modified(ObjectId),
    Waiting,
    InputMissing(String),
    Failed(String),
}

impl CommandReason {
    fn report(self) -> Reason {
        match self {
            Self::NeverRun { missing } => Reason::new(
                if missing {
                    Currency::Missing
                } else {
                    Currency::Stale
                },
                "never-run",
                "never run; run `evidence update`",
            ),
            Self::CommandChanged(message) => {
                Reason::new(Currency::Stale, "command-changed", message)
            }
            Self::InputChanged(message) => Reason::new(Currency::Stale, "input-changed", message),
            Self::StorageChanged(message) => {
                Reason::new(Currency::Stale, "storage-changed", message)
            }
            Self::Due(interval, at) => Reason::new(
                Currency::Due,
                "due",
                format!("interval {interval} elapsed since {at}"),
            ),
            Self::OutputMissing => Reason::new(
                Currency::Missing,
                "output-missing",
                "subject was deleted; `evidence update` restores it",
            ),
            Self::Modified(adopted) => Reason::new(
                Currency::Modified,
                "modified",
                format!(
                    "subject differs from the adopted version {}; `evidence update` replaces it",
                    adopted.short()
                ),
            ),
            Self::Waiting => Reason::new(
                Currency::Missing,
                "waiting",
                "waiting for the content or exact inputs of the accepted version",
            ),
            Self::InputMissing(message) => Reason::new(Currency::Stale, "input-missing", message),
            Self::Failed(message) => Reason::new(Currency::Failed, "run-failed", message),
        }
    }

    pub(crate) fn for_update(self) -> Option<Reason> {
        match self {
            Self::Waiting | Self::InputMissing(_) | Self::Failed(_) => None,
            Self::NeverRun { .. }
            | Self::CommandChanged(_)
            | Self::InputChanged(_)
            | Self::StorageChanged(_)
            | Self::Due(..)
            | Self::OutputMissing
            | Self::Modified(_) => Some(self.report()),
        }
    }

    pub(crate) fn storage_changed(&self) -> bool {
        matches!(self, Self::StorageChanged(_))
    }
}

pub(crate) fn elapsed_interval(cmd: &Command, at: Timestamp, now: Timestamp) -> Option<Interval> {
    cmd.interval().filter(|interval| {
        jiff::SignedDuration::try_from(interval.0)
            .ok()
            .and_then(|step| at.checked_add(step).ok())
            .is_some_and(|next| next <= now)
    })
}

pub(crate) fn command_reasons(
    ws: &Workspace,
    knowledge: &Knowledge,
    entry: &EvidenceEntry,
    cmd_name: &str,
    cmd: &Command,
    now: Timestamp,
) -> Vec<CommandReason> {
    command_reasons_with(&Resolver::new(ws), knowledge, entry, cmd_name, cmd, now)
}

pub(crate) fn attempt_basis(
    resolver: &Resolver<'_>,
    knowledge: &Knowledge,
    entry: &EvidenceEntry,
    name: &str,
    command: &Command,
) -> ObjectId {
    let method = fingerprint::command(knowledge, entry, name, command, resolver.ws.root());
    let inputs: Vec<_> = entry
        .from
        .entries()
        .into_iter()
        .map(|(_, input)| {
            resolver
                .version_of(knowledge, input)
                .and_then(|v| {
                    let fragment = resolver.fragment(&v, input.path(), input.selector())?;
                    let target = knowledge.resolve_target(&input.target);
                    Ok((
                        target,
                        v.directory(),
                        fragment.unwrap_or(v.snapshot()),
                        v.storage(),
                    ))
                })
                .map_err(|error| error.code())
        })
        .collect();
    ObjectId::of(serde_json::json!([method, inputs]).to_string().as_bytes())
}

fn command_reasons_with(
    resolver: &Resolver<'_>,
    knowledge: &Knowledge,
    entry: &EvidenceEntry,
    cmd_name: &str,
    cmd: &Command,
    now: Timestamp,
) -> Vec<CommandReason> {
    let state = knowledge.state();
    let last_success = state.runs.get(cmd_name);
    let mut out = Vec::new();
    if let Some(failure) = state.failures.get(cmd_name)
        && last_success.is_none_or(|r| failure.at >= r.at)
    {
        out.push(CommandReason::Failed(format!(
            "last attempt at {} failed: {}",
            failure.at, failure.message
        )));
        if last_success.is_none() {
            if let Some(basis) = failure.basis {
                if basis != attempt_basis(resolver, knowledge, entry, cmd_name, cmd) {
                    out.push(CommandReason::InputChanged(
                        "the method or its inputs changed since the failed attempt".into(),
                    ));
                }
                if let Some(interval) = elapsed_interval(cmd, failure.at, now) {
                    out.push(CommandReason::Due(interval, failure.at));
                }
            }
            return out;
        }
    }

    if let Some(record) = state.adopted_run(cmd_name) {
        if record.fingerprint
            != fingerprint::command(knowledge, entry, cmd_name, cmd, resolver.ws.root())
        {
            out.push(CommandReason::CommandChanged(
                "the command definition changed since the last run",
            ));
        }
        if let Some(interval) = elapsed_interval(cmd, record.at, now) {
            out.push(CommandReason::Due(interval, record.at));
        }
        out.extend(input_reasons(resolver, knowledge, entry, record, None));
    } else if state.pending.is_some() {
        out.push(CommandReason::Waiting);
        return out;
    } else if last_success.is_some() {
        // The same command name may have succeeded before another producer took over.
        out.push(CommandReason::CommandChanged(
            "the adopted subject was produced by a different run",
        ));
    } else if let Some(definition) = state.shared_baseline {
        if crate::plain::definition_id(knowledge) != Some(definition) {
            out.push(CommandReason::CommandChanged(
                "the public definition changed since the restored snapshot was accepted",
            ));
        } else if !entry.from.is_empty() {
            out.push(CommandReason::InputChanged(
                "the restored snapshot has no record of its command inputs".into(),
            ));
        }
    } else {
        out.push(CommandReason::NeverRun {
            missing: !knowledge.subject_path.exists(),
        });
        return out;
    }

    if let Some(content) = &state.content
        && content.storage == SnapshotStorage::Plain
        && let Some(record) = state.adopted_run(content.command.as_deref().unwrap_or(cmd_name))
    {
        let mut deps = storage_policy::subject_dependencies(knowledge, &mut |r| {
            storage_policy::reference_storage(resolver, knowledge, r)
        });
        for input in record.inputs.values() {
            deps.add(&input.id, input.storage);
        }
        if deps.decide(resolver, knowledge) != Ok(SnapshotStorage::Plain) {
            out.push(CommandReason::StorageChanged(
                "the subject's visibility policy or evidence dependencies changed".into(),
            ));
        }
    }
    if !knowledge.subject_path.exists() {
        out.push(CommandReason::OutputMissing);
    } else if let Some(adopted) = &state.content
        && disk_object(&knowledge.subject_path) != Some(adopted.object())
    {
        out.push(CommandReason::Modified(adopted.snapshot));
    }
    out
}

/// If a producer is given, consider only inputs supplied by that producer.
pub(crate) fn input_reasons(
    resolver: &Resolver<'_>,
    knowledge: &Knowledge,
    entry: &EvidenceEntry,
    record: &RunRecord,
    producer: Option<&str>,
) -> Vec<CommandReason> {
    let mut out = Vec::new();
    for (alias, input) in entry.from.entries() {
        let name = FromRefs::input_name(alias, input);
        let used = record.inputs.get(&name);
        if input.is_fixed()
            || producer.is_some_and(|id| knowledge.resolve_target(&input.target) != Some(id))
        {
            // A fixed input changes only when its definition does (a command change).
            continue;
        }
        let Some(target) = resolver.ws.resolve_ref(knowledge, input) else {
            out.push(CommandReason::InputMissing(format!(
                "input `{name}` is unavailable"
            )));
            continue;
        };
        // Not produced yet: the upstream command is pending, not this one.
        let now = match resolver.version_of(knowledge, input) {
            Ok(version) => version,
            Err(e @ ResolveError::StorageConflict(_)) => {
                out.push(CommandReason::StorageChanged(e.to_string()));
                continue;
            }
            Err(e) => {
                if used.is_some() {
                    out.push(CommandReason::InputMissing(e.to_string()));
                }
                continue;
            }
        };
        let changed = match used {
            None => true,
            Some(used) if used.id != target.id => true,
            Some(used) if used.storage.is_some() && used.storage != now.storage() => true,
            Some(used) => !resolver
                .fragment(&now, input.path(), input.selector())
                .is_ok_and(|f| {
                    now.matches_selection(f, used.snapshot, used.directory, used.fragment)
                }),
        };
        if changed {
            out.push(CommandReason::InputChanged(format!(
                "input `{name}` changed ({} -> {})",
                used.map_or_else(|| "none".to_owned(), |u| u.snapshot.short()),
                now.snapshot().short()
            )));
        }
    }
    out
}

/// The current version of a subject and its UTF-8 text (if text).
pub(crate) fn subject_version_and_text(
    resolver: &Resolver<'_>,
    knowledge: &Knowledge,
) -> Result<(Version, Result<String, ResolveError>), ResolveError> {
    let version = resolver.current(knowledge)?;
    let text = resolver.text(&version, None);
    Ok((version, text))
}

/// Evaluates the current ranges and freshness of the claims on a piece of knowledge.
pub(crate) fn evaluate_claims_at(
    resolver: &Resolver<'_>,
    knowledge: &Knowledge,
    now: Timestamp,
) -> Vec<crate::ClaimSelection> {
    let claims = knowledge.definition.claims();
    if claims.is_empty() {
        return Vec::new();
    }
    let subject = subject_version_and_text(resolver, knowledge);
    claims
        .into_iter()
        .map(|entry| evaluate_entry(resolver, knowledge, entry, &subject, now))
        .collect()
}

fn evaluate_entry(
    resolver: &Resolver<'_>,
    knowledge: &Knowledge,
    entry: &EvidenceEntry,
    subject: &Result<(Version, Result<String, ResolveError>), ResolveError>,
    now: Timestamp,
) -> crate::ClaimSelection {
    let state = knowledge.state();
    let key = entry.key();
    let pin = state.pins.get(&key);
    let refs = entry.from.refs();
    let mut status = ClaimStatus {
        pinned_subject: pin.map(|p| p.content.snapshot),
        id: key,
        state: ClaimState::Matched,
        lines: None,
        evidence: refs.iter().map(|r| r.key()).collect(),
        references: Vec::new(),
        reasons: Vec::new(),
        notices: Vec::new(),
        suggestion: None,
        note: entry.note.clone(),
        unreliable: entry.unreliable.clone(),
        unreliable_grounds: Vec::new(),
        pinned_at: pin.map(|p| p.recorded_at),
        pinned_by: pin.and_then(|p| p.recorded_by.clone()),
        pinned_run: pin.and_then(|p| p.run.clone()),
    };

    // The subject side: always the current version of this knowledge.
    let mut span = None;
    let mut claimed: Option<ObjectId> = None;
    match subject {
        Err(e) => status.push(
            ClaimState::Broken,
            "subject-unavailable",
            format!("subject: {e}"),
        ),
        Ok((version, text_res)) => match &entry.at {
            Some(selector) => match text_res {
                Ok(text) => match resolver.selections.select(selector, text) {
                    Ok((s, content)) => {
                        status.lines = Some((*s.lines.start(), *s.lines.end()));
                        claimed = Some(ObjectId::of(content.as_bytes()));
                        span = Some(s);
                    }
                    Err(e) => status.push(
                        ClaimState::Broken,
                        "range-unresolvable",
                        format!("range {selector}: {e}"),
                    ),
                },
                Err(e) => status.push(
                    ClaimState::Broken,
                    "subject-unavailable",
                    format!("subject: {e}"),
                ),
            },
            None => match text_res {
                Ok(text) => {
                    let s = span_select::Span::from_bytes(text, 0..text.len());
                    status.lines = Some((*s.lines.start(), *s.lines.end()));
                    claimed = Some(ObjectId::of(text.as_bytes()));
                    span = Some(s);
                }
                Err(_) => {
                    claimed = Some(version.snapshot());
                }
            },
        },
    }

    // The reference side.
    let pinned_reference = |index: usize, reference: &Reference| {
        let records = &pin?.evidence;
        let key = reference.key();
        // A pin records references in declaration order. Do not reuse another slot
        // for a missing one. Older pins used the display form as their key.
        records
            .get(index)
            .filter(|p| p.key == key || p.key == reference.to_string())
    };
    let mut citations = Vec::new();
    for (index, reference) in refs.iter().enumerate() {
        let r = resolver.resolve(knowledge, reference);
        let ref_key = reference.key();
        let pinned = pinned_reference(index, reference);
        let resolved_id = knowledge
            .resolve_target(&reference.target)
            .unwrap_or(&reference.target)
            .to_owned();
        status.references.push(ReferenceStatus {
            reference: (*reference).clone(),
            pinned_snapshot: pinned.map(|v| v.snapshot),
            pinned_storage: pinned.and_then(|v| v.storage),
            pinned_directory: pinned.is_some_and(|v| v.directory),
            key: ref_key,
            id: resolved_id,
            revision: reference.revision().map(|r| r.to_string()),
            snapshot: r.as_ref().ok().map(|r| r.version.snapshot().to_string()),
        });
        match &r {
            Err(e) => status.push(
                ClaimState::Broken,
                e.code(),
                format!("`{}`: {e}", reference.key()),
            ),
            Ok(found) => {
                status
                    .notices
                    .extend(current_difference(resolver, knowledge, reference, found));
                status
                    .notices
                    .extend(pending_reference(resolver, knowledge, reference, now));
            }
        }
        citations.push(r);
    }

    let mut selected = BTreeSet::new();
    for query in entry.from.queries() {
        match resolver.select(query) {
            Ok(found) => selected.extend(found.into_iter().filter(|t| t.id != knowledge.id)),
            Err(e) => status.push(
                ClaimState::Broken,
                "query-invalid",
                format!("query `{query}`: {e}"),
            ),
        }
    }

    match pin {
        None if state.pins_locked => status.push(
            ClaimState::Broken,
            "pin-locked",
            "the shared pin record is encrypted and unavailable in this worktree",
        ),
        None => status.push(
            ClaimState::Stale,
            "unpinned",
            "not pinned yet; run `evidence update --pin`",
        ),
        Some(pin) => {
            if pin.definition == fingerprint::claim(entry) {
                for target in selected.difference(&pin.selected) {
                    let subject = resolver
                        .ws
                        .get(&target.id)
                        .map_or(&target.id, |p| &p.subject_rel);
                    let name = match &target.entry {
                        Some(key) => format!("{subject}#{key}"),
                        None => subject.clone(),
                    };
                    status.push(
                        ClaimState::Suspect,
                        "newly-selected",
                        format!("`{name}` is newly selected since the pin"),
                    );
                }
            } else {
                status.push(
                    ClaimState::Stale,
                    "definition-changed",
                    "the evidence definition changed since it was pinned",
                );
            }
            if let Some(claimed) = claimed
                && (claimed != pin.content.fragment
                    || entry.at.is_none()
                        && subject
                            .as_ref()
                            .is_ok_and(|(v, _)| v.directory() != pin.content.directory))
            {
                status.push(
                    ClaimState::Stale,
                    "subject-changed",
                    "the covered range changed since it was pinned",
                );
            }
            if claimed.is_none_or(|c| c != pin.content.fragment)
                && let Some(anchor) = &pin.anchor
                && let Ok((_, Ok(text))) = subject
                && let Ok(found) = span_select::find_unique(text, anchor)
            {
                let (a, b) = (*found.lines.start(), *found.lines.end());
                if status.lines != Some((a, b)) {
                    status.suggestion = Some(format!(
                        "the pinned text is now at lines {a}-{b}; use at = \"lines:{a}-{b}\" or a heading/marker selector"
                    ));
                }
            }
            for (index, (reference, found)) in refs.iter().zip(&citations).enumerate() {
                let Ok(found) = found else { continue };
                let ref_key = reference.key();
                let agrees = pinned_reference(index, reference).is_some_and(|pinned| {
                    let target_matches = reference.is_fixed()
                        || pinned.target_id.as_deref().is_none_or(|id| {
                            knowledge.resolve_target(&reference.target) == Some(id)
                        });
                    target_matches
                        && found.version.matches_selection(
                            found.fragment,
                            pinned.snapshot,
                            pinned.directory,
                            pinned.fragment,
                        )
                });
                if !agrees {
                    status.push(
                        ClaimState::Stale,
                        "reference-changed",
                        format!("`{ref_key}` changed since the pin"),
                    );
                }
            }
        }
    }
    let (grounds, notices) = reliability(resolver, knowledge, entry);
    status.unreliable_grounds = grounds;
    status.notices.extend(notices);
    crate::ClaimSelection { status, span }
}

/// The marked entries `entry` rests on, and notices about them and its own mark.
fn reliability(
    resolver: &Resolver<'_>,
    knowledge: &Knowledge,
    entry: &EvidenceEntry,
) -> (Vec<UnreliableGround>, Vec<Notice>) {
    let notice = |code, message| Notice {
        code,
        detail: None,
        message,
    };
    let found = resolver.reliability();
    let node = Node::of(knowledge, entry);
    let grounds = found.grounds(&node);
    let mut notices: Vec<_> = entry
        .unreliable
        .iter()
        .map(|reason| notice("unreliable", format!("marked unreliable: {reason}")))
        .collect();
    notices.extend(grounds.iter().map(|g| {
        notice(
            "unreliable-ground",
            format!(
                "rests on `{}#{}`, marked unreliable: {}{}",
                g.id,
                g.entry,
                g.reason,
                g.extent()
            ),
        )
    }));
    notices.extend(found.undetermined(&node).map(|key| {
        notice(
            "reliability-unknown",
            format!(
                "`{key}` is fixed to another version than the one the `unreliable` marks of its target describe"
            ),
        )
    }));
    (grounds, notices)
}

/// For a fixed reference: how its revision differs from the target's current version.
fn current_difference(
    resolver: &Resolver<'_>,
    from_knowledge: &Knowledge,
    reference: &Reference,
    fixed: &crate::snapshot::Resolved,
) -> Option<Notice> {
    let RefVersion::Revision(_) = reference.version() else {
        return None;
    };
    let notice = |detail, message: String| Notice {
        code: "reference-current-diff",
        detail: Some(detail),
        message,
    };
    let key = reference.key();
    let Some(target) = resolver.ws.resolve_ref(from_knowledge, reference) else {
        return Some(notice(
            "current-unavailable",
            format!(
                "`{key}`: `{}` is no longer in the project",
                reference.target
            ),
        ));
    };
    let current = match resolver.current(target) {
        Ok(v) => v,
        Err(e) => {
            return Some(notice(
                "current-unavailable",
                format!("`{key}`: the current version cannot be read: {e}"),
            ));
        }
    };
    if current.object() == fixed.version.object() {
        return None;
    }
    let short = current.snapshot().short();
    match resolver.fragment(&current, reference.path(), reference.selector()) {
        Err(e) => Some(notice(
            "range-missing",
            format!("`{key}`: the current version {short} has no such range ({e})"),
        )),
        Ok(None) => Some(notice(
            "fragment-differs",
            format!("`{key}`: the current version is {short}"),
        )),
        Ok(f) if f != fixed.fragment => Some(notice(
            "fragment-differs",
            format!("`{key}`: the selected part differs in the current version {short}"),
        )),
        Ok(_) => Some(notice(
            "other-revision",
            format!(
                "`{key}`: the current version {short} is another revision, with the same selected part"
            ),
        )),
    }
}

/// For a current reference: the referenced knowledge's own command is waiting to run.
fn pending_reference(
    resolver: &Resolver<'_>,
    from_knowledge: &Knowledge,
    reference: &Reference,
    now: Timestamp,
) -> Option<Notice> {
    if reference.is_fixed() {
        return None;
    }
    let target = resolver.ws.resolve_ref(from_knowledge, reference)?;
    let (entry, cmd_name, cmd) = target.definition.subject_producer()?;
    let cmd = cmd?;
    let reasons = command_reasons_with(resolver, target, entry, cmd_name, cmd, now);
    if reasons
        .iter()
        .any(|reason| matches!(reason, CommandReason::Failed(_)))
    {
        return None;
    }
    let pending: Vec<_> = reasons
        .into_iter()
        .filter(|r| {
            matches!(
                r,
                CommandReason::InputChanged(_)
                    | CommandReason::StorageChanged(_)
                    | CommandReason::Due(..)
                    | CommandReason::CommandChanged(_)
            )
        })
        .map(|r| r.report().code)
        .collect();
    (!pending.is_empty()).then(|| Notice {
        code: "reference-pending",
        detail: None,
        message: format!(
            "`{}` is waiting to be produced again ({}); the entry still matches its adopted version",
            target.id,
            pending.join(", ")
        ),
    })
}
