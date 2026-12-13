//! Typed bridge from the workbench to Evidence. This module has no dependency on GPUI.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Read as _;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use evidence_assess::report::{CoverageReport, UsageReport};
use evidence_assess::{Assess, AssessReport, AssessRequest, AssessmentFile};
use evidence_client::{
    AddOptions, Client, Currency, Diagnostic, Difference, Edge, Error, GcReport, Knowledge,
    KnowledgeOrigin, KnowledgeView, Layer, LogEntry, ObjectId, PinOptions, PinReport, Relation,
    Removed, Selector, SyncIssue, SyncOptions, SyncReport, UpdateOptions, UpdateReport,
};
use evidence_graph::{Graph, GraphReport, GraphRequest};
use serde_json::Value;

#[derive(Debug)]
pub(crate) struct Row {
    pub title: String,
    pub tags: Vec<String>,
    pub id: String,
    pub subject: String,
    pub content: KnowledgeOrigin,
    pub health: Option<Currency>,
    pub edges: Vec<Edge>,
}

#[derive(Debug)]
pub(crate) struct Workspace {
    pub root: PathBuf,
    pub bare: bool,
    pub branch: String,
    pub branches: BTreeSet<String>,
    pub rows: BTreeMap<String, Row>,
    pub incoming: BTreeMap<String, Vec<Edge>>,
    pub diagnostics: Vec<Diagnostic>,
    pub issues: Vec<SyncIssue>,
    pub pending: usize,
    pub review_complete: bool,
    pub peers: Vec<(String, String)>,
    pub branch_peer: Option<String>,
    pub config: Vec<(String, Value, String)>,
    pub config_files: Vec<(Layer, PathBuf)>,
    pub config_valid: bool,
}

impl Workspace {
    pub fn name(&self) -> String {
        self.root
            .file_name()
            .unwrap_or(self.root.as_os_str())
            .to_string_lossy()
            .into_owned()
    }

    pub fn open(directory: &Path) -> Result<Self> {
        let snapshot = Client::new(directory).snapshot()?;
        let config_valid = snapshot.config_error.is_none();
        let mut diagnostics = snapshot.problems;
        diagnostics.extend(snapshot.config_error);
        let branch = snapshot.branch;
        let branches = snapshot.branches;
        let mut rows = BTreeMap::new();
        let mut incoming: BTreeMap<String, Vec<Edge>> = BTreeMap::new();
        for knowledge in &snapshot.knowledge {
            let edges = knowledge_edges(knowledge);
            for edge in &edges {
                incoming.entry(edge.id.clone()).or_default().push(Edge {
                    id: knowledge.id.clone(),
                    ..edge.clone()
                });
            }
            rows.insert(
                knowledge.id.clone(),
                Row {
                    title: meta_string(&knowledge.definition.meta, "title")
                        .unwrap_or_else(|| knowledge.id.clone()),
                    tags: meta_tags(&knowledge.definition.meta),
                    id: knowledge.id.clone(),
                    subject: knowledge.subject_rel.clone(),
                    content: knowledge.definition.origin(),
                    health: None,
                    edges,
                },
            );
        }
        for edges in incoming.values_mut() {
            edges.sort_by(|a, b| a.id.cmp(&b.id).then(a.relation.cmp(&b.relation)));
        }
        let config = &snapshot.config;
        let workspace = Self {
            root: snapshot.root,
            bare: snapshot.bare,
            branch_peer: config
                .config
                .branch
                .get(&branch)
                .and_then(|b| b.remote.clone()),
            branch,
            branches,
            rows,
            incoming,
            diagnostics,
            issues: Vec::new(),
            pending: snapshot.pending_adoptions,
            review_complete: false,
            peers: config
                .config
                .remote
                .iter()
                .map(|(name, peer)| (name.clone(), display_endpoint(&peer.url)))
                .collect(),
            config: config
                .entries()
                .into_iter()
                .map(|(key, value, origin)| {
                    let value = match value {
                        Value::String(url)
                            if key.starts_with("remote.") && key.ends_with(".url") =>
                        {
                            Value::String(display_endpoint(&url))
                        }
                        value => value,
                    };
                    (key, value, origin)
                })
                .collect(),
            config_files: config.files().to_vec(),
            config_valid,
        };
        Ok(workspace)
    }

    pub fn apply_review(&mut self, review: evidence_client::StatusReport) {
        self.pending = review.pending_adoptions;
        self.issues = review.distributed;
        if self.pending != 0 {
            self.review_complete = false;
            for row in self.rows.values_mut() {
                row.health = None;
            }
            return;
        }

        let mut health: BTreeMap<_, _> = review
            .knowledge
            .into_iter()
            .map(|status| (status.id, (status.subject, status.currency)))
            .collect();
        for row in self.rows.values_mut() {
            row.health = health
                .remove(&row.id)
                .filter(|(path, _)| *path == row.subject)
                .map(|(_, currency)| currency);
        }
        // A moved, added or removed subject requires a refreshed listing.
        self.review_complete =
            health.is_empty() && self.rows.values().all(|row| row.health.is_some());
        self.diagnostics = review.diagnostics;
    }

    #[cfg(test)]
    pub fn load(directory: &Path) -> Result<Self> {
        let mut workspace = Self::open(directory)?;
        workspace.apply_review(inspect_review(&workspace.root)?);
        Ok(workspace)
    }

    pub fn changed_count(&self) -> usize {
        self.rows
            .values()
            .filter(|row| row.health.is_some_and(|health| health != Currency::Ok))
            .count()
    }

    pub fn neighbors(&self, id: &str, downstream: bool) -> &[Edge] {
        if downstream {
            self.incoming.get(id).map_or(&[], Vec::as_slice)
        } else {
            self.rows.get(id).map_or(&[], |row| row.edges.as_slice())
        }
    }

    pub fn initial_knowledge(&self) -> Option<String> {
        self.rows
            .keys()
            .max_by_key(|id| {
                let inputs = self.neighbors(id, false).len();
                let outputs = self.neighbors(id, true).len();
                (inputs.min(4).min(outputs), inputs.min(4) + outputs.min(4))
            })
            .cloned()
    }

    pub fn is_known(&self, id: &str) -> bool {
        self.rows.contains_key(id)
            || self.incoming.contains_key(id)
            || self.issues.iter().any(|issue| issue.id == id)
    }
}

pub(crate) fn inspect_review(root: &Path) -> Result<evidence_client::StatusReport> {
    Ok(Client::new(root).checked_statuses()?)
}

pub(crate) fn display_endpoint(value: &str) -> String {
    if let Ok(mut url) = url::Url::parse(value)
        && url.has_host()
    {
        let _ = url.set_username("");
        let _ = url.set_password(None);
        url.set_query(None);
        url.set_fragment(None);
        return url.into();
    }
    value.to_owned()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    Overview,
    Claims,
    Content,
    History,
    Coverage,
    Assessments,
}

impl Tab {
    pub const ALL: [Self; 6] = [
        Self::Overview,
        Self::Claims,
        Self::Content,
        Self::History,
        Self::Coverage,
        Self::Assessments,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Claims => "Claims",
            Self::Content => "Files",
            Self::History => "History",
            Self::Coverage => "Coverage",
            Self::Assessments => "Assessments",
        }
    }
}

pub(crate) struct History {
    pub versions: Vec<LogEntry>,
}

pub(crate) struct Coverage {
    pub subject: Result<CoverageReport>,
    pub usage: Result<UsageReport>,
}

pub(crate) enum Detail {
    Knowledge {
        knowledge: Box<KnowledgeView>,
        description: Option<String>,
        author: Option<String>,
        tags: Vec<String>,
        resolved_targets: BTreeMap<String, String>,
    },
    Assessments {
        knowledge: Box<KnowledgeView>,
        file: Result<Option<AssessmentFile>>,
    },
    Files {
        subject_path: PathBuf,
        source_path: PathBuf,
        rendered: bool,
        subject: Result<Preview>,
        definition: Result<Preview>,
    },
    History(History),
    Coverage(Box<Coverage>),
}

#[cfg(test)]
pub(crate) fn detail(root: &Path, id: &str, tab: Tab, all_branches: bool) -> Result<Detail> {
    inspect_knowledge(root, id, tab, all_branches)
}

pub(crate) fn inspect_knowledge(
    root: &Path,
    id: &str,
    tab: Tab,
    all_branches: bool,
) -> Result<Detail> {
    let mut client = Client::new(root);
    if tab == Tab::History {
        let versions = match client.version_log(id, None, all_branches) {
            Ok(versions) => versions,
            Err(Error::NotFound(_))
                if client
                    .snapshot()?
                    .knowledge
                    .iter()
                    .any(|knowledge| knowledge.id == id) =>
            {
                Vec::new()
            }
            Err(error) => return Err(error.into()),
        };
        return Ok(Detail::History(History { versions }));
    }
    let snapshot = client.snapshot()?;
    let knowledge = snapshot
        .knowledge
        .iter()
        .find(|knowledge| knowledge.id == id)
        .with_context(|| format!("No working definition for {id}"))?;
    Ok(match tab {
        Tab::Content => Detail::Files {
            subject_path: knowledge.subject_path.clone(),
            source_path: knowledge.evid_path.clone(),
            rendered: knowledge.definition_path().is_none(),
            subject: preview(&knowledge.subject_path),
            definition: match knowledge.definition_path() {
                Some(path) => preview(path),
                None => knowledge
                    .definition_text()
                    .map(|text| text_preview(&text, text.len() > 64 * 1024))
                    .map_err(Into::into),
            },
        },
        Tab::Coverage => {
            let assess = client.register(Assess::default());
            let AssessReport::Coverage { subject, usage } = client.call(
                assess,
                AssessRequest::Coverage {
                    target: id.to_owned(),
                },
            )?
            else {
                bail!("unexpected assess coverage response");
            };
            Detail::Coverage(Box::new(Coverage {
                subject: subject.map(|r| *r).map_err(|e| anyhow::anyhow!(e)),
                usage: usage.map(|r| *r).map_err(|e| anyhow::anyhow!(e)),
            }))
        }
        Tab::Assessments => {
            let assess = client.register(Assess::default());
            let file = client
                .call(
                    assess,
                    AssessRequest::ReadReport {
                        target: id.to_owned(),
                    },
                )
                .map_err(anyhow::Error::from)
                .and_then(|report| match report {
                    AssessReport::Report(file) => Ok(file.map(|f| *f)),
                    _ => bail!("unexpected assess report response"),
                });
            Detail::Assessments {
                knowledge: Box::new(client.show(id)?),
                file,
            }
        }
        _ => Detail::Knowledge {
            knowledge: Box::new(client.show(id)?),
            description: meta_string(&knowledge.definition.meta, "description"),
            author: meta_string(&knowledge.definition.meta, "author"),
            tags: meta_tags(&knowledge.definition.meta),
            resolved_targets: knowledge
                .definition
                .evidence
                .iter()
                .flat_map(|entry| entry.from.refs())
                .map(|reference| {
                    let resolved = knowledge
                        .resolve_target(reference.target())
                        .unwrap_or(reference.target())
                        .to_owned();
                    (reference.target().to_owned(), resolved)
                })
                .collect(),
        },
    })
}

fn knowledge_edges(knowledge: &Knowledge) -> Vec<Edge> {
    let mut edges = knowledge.edges();
    for entry in knowledge.definition.evidence.iter() {
        let relation = if entry.is_automated() {
            Relation::Input
        } else {
            Relation::Claim
        };
        for reference in entry.from.refs() {
            if knowledge.resolve_target(reference.target()).is_some() {
                continue;
            }
            let target = reference.target();
            if target == knowledge.id {
                continue;
            }
            let fixed = reference.is_fixed();
            match edges
                .iter_mut()
                .find(|edge| edge.id == target && edge.relation == relation)
            {
                Some(edge) => edge.fixed &= fixed,
                None => edges.push(Edge {
                    id: target.to_owned(),
                    relation,
                    fixed,
                }),
            }
        }
    }
    edges.sort_by(|a, b| a.id.cmp(&b.id).then(a.relation.cmp(&b.relation)));
    edges
}

fn meta_string(meta: &BTreeMap<String, Value>, key: &str) -> Option<String> {
    meta.get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn meta_tags(meta: &BTreeMap<String, Value>) -> Vec<String> {
    meta.get("tags")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Debug)]
pub(crate) enum Preview {
    Text(String, bool),
    Directory(Vec<PathBuf>, bool),
}

fn preview(path: &Path) -> Result<Preview> {
    let metadata = fs::metadata(path).with_context(|| path.display().to_string())?;
    if metadata.is_dir() {
        let mut paths = fs::read_dir(path)?
            .take(251)
            .map(|entry| entry.map(|file| file.path()))
            .collect::<std::io::Result<Vec<_>>>()?;
        paths.sort();
        let truncated = paths.len() > 250;
        paths.truncate(250);
        return Ok(Preview::Directory(paths, truncated));
    }
    if !metadata.is_file() {
        bail!("Preview is available for regular files and directories.");
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(64 * 1024 + 4)
        .read_to_end(&mut bytes)?;
    let truncated = metadata.len() > 64 * 1024;
    let text = match std::str::from_utf8(&bytes) {
        Ok(text) => text,
        Err(error) if truncated && error.error_len().is_none() => {
            std::str::from_utf8(&bytes[..error.valid_up_to()])?
        }
        Err(_) => bail!("This file is not UTF-8 text."),
    };
    if text.contains('\0') {
        bail!("This file is binary.");
    }
    Ok(text_preview(text, truncated))
}

fn text_preview(text: &str, truncated: bool) -> Preview {
    let mut end = text.len().min(64 * 1024);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    Preview::Text(text[..end].to_owned(), truncated)
}

#[derive(Debug, Clone)]
pub(crate) struct Excerpt {
    pub id: String,
    pub revision: Option<String>,
    pub path: Option<String>,
    pub select: Option<Selector>,
}

pub(crate) fn excerpt(root: &Path, request: Excerpt) -> Result<String> {
    let revision = request.revision.as_deref().map(str::parse).transpose()?;
    let text = Client::new(root).excerpt(
        &request.id,
        revision,
        request.path.as_deref(),
        request.select.as_ref(),
    )?;
    let mut chars = text.chars();
    let mut output = chars.by_ref().take(40_000).collect::<String>();
    if chars.next().is_some() {
        output.push_str("\n… excerpt truncated");
    }
    Ok(output)
}

pub(crate) fn diff(root: &Path, left: &str, right: Option<&str>) -> Result<Difference> {
    Ok(Client::new(root).version_diff(left, right)?)
}

pub(crate) fn query(root: &Path, query: &str) -> Result<GraphReport> {
    let mut client = Client::new(root);
    let graph = client.register(Graph);
    client
        .call(
            graph,
            GraphRequest {
                query: Some(query.to_owned()),
            },
        )
        .map(|result| result.report)
        .map_err(Into::into)
}

#[derive(Debug, Clone)]
pub(crate) enum Operation {
    Initialize(PathBuf, bool),
    Clone {
        remote: String,
        destination: PathBuf,
    },
    Update {
        target: Option<String>,
        dry_run: bool,
        offline: bool,
        force: bool,
        isolated: bool,
        branch: Option<String>,
        jobs: Option<usize>,
    },
    Pin {
        target: String,
        dry_run: bool,
    },
    Add(Box<AddOptions>),
    Remove(String),
    CreateBranch(String),
    Switch(String),
    Merge(String),
    DeleteBranch(String),
    Resolve {
        id: String,
        side: Option<String>,
    },
    Revert {
        id: String,
        version: String,
    },
    Push(String),
    SetConfig {
        layer: Layer,
        key: String,
        value: String,
    },
    Gc,
    Assess {
        target: String,
        record: bool,
        settings: Assess,
    },
}

#[derive(Debug, Clone)]
pub(crate) enum ReportDetail {
    None,
    Update(Box<UpdateReport>),
    Pin(Box<PinReport>),
    Sync(SyncReport),
    Gc(GcReport),
    Removed(Removed),
    Issues(Vec<SyncIssue>),
    Assess(Box<AssessReport>),
    Path(PathBuf),
    Version(Option<ObjectId>),
}

impl ReportDetail {
    pub(crate) fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }
}

#[derive(Debug)]
pub(crate) struct ActionReport {
    pub summary: String,
    pub detail: ReportDetail,
    pub needs_attention: bool,
    pub open: Option<PathBuf>,
}

impl ActionReport {
    fn new(summary: impl Into<String>, detail: ReportDetail, needs_attention: bool) -> Self {
        Self {
            summary: summary.into(),
            detail,
            needs_attention,
            open: None,
        }
    }

    fn message(summary: impl Into<String>) -> Self {
        Self::new(summary, ReportDetail::None, false)
    }
}

impl Operation {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Initialize(..) => "Initialize project",
            Self::Clone { .. } => "Clone peer",
            Self::Update { dry_run: true, .. } => "Preview update",
            Self::Update { .. } => "Apply update",
            Self::Pin { dry_run: true, .. } => "Preview pin",
            Self::Pin { .. } => "Pin evidence",
            Self::Add(_) => "Add evidence",
            Self::Remove(_) => "Remove definition",
            Self::CreateBranch(_) => "Create branch",
            Self::Switch(_) => "Switch branch",
            Self::Merge(_) => "Merge branch",
            Self::DeleteBranch(_) => "Delete branch",
            Self::Resolve { .. } => "Resolve conflict",
            Self::Revert { .. } => "Record revert",
            Self::Push(_) => "Push to peer",
            Self::SetConfig { .. } => "Save setting",
            Self::Gc => "Verify and clean store",
            Self::Assess { .. } => "Verify & assess",
        }
    }

    pub fn refreshes(&self) -> bool {
        !matches!(
            self,
            Self::Update {
                dry_run: true,
                offline: true,
                ..
            } | Self::Pin { dry_run: true, .. }
                | Self::Initialize(..)
                | Self::Clone { .. }
        )
    }

    pub fn run(self, directory: &Path) -> Result<ActionReport> {
        let client = Client::new(directory);
        let operation = match self {
            Self::Initialize(path, bare) => {
                let root = client.initialize(Some(&path), bare)?;
                return Ok(ActionReport {
                    open: Some(root),
                    ..ActionReport::message("Project initialized")
                });
            }
            Self::Clone {
                remote,
                destination,
            } => {
                let (root, report) = client.clone_peer(&remote, Some(&destination))?;
                let attention = report.needs_attention();
                return Ok(ActionReport {
                    open: Some(root),
                    ..ActionReport::new(
                        "Peer cloned",
                        ReportDetail::Update(Box::new(report)),
                        attention,
                    )
                });
            }
            Self::Assess {
                target,
                record,
                settings,
            } => {
                return assess(
                    client,
                    settings,
                    AssessRequest::Verify {
                        targets: vec![target],
                        record,
                        output: None,
                        no_coverage: false,
                        no_decision: false,
                        min_coverage: None,
                        narrow_min: None,
                        disallow_broad: false,
                        questions_per_request: Some(8),
                    },
                );
            }
            operation => operation,
        };
        match operation {
            Self::Update {
                target,
                dry_run,
                offline,
                force,
                isolated,
                branch,
                jobs,
            } => {
                let report = client.update(
                    &UpdateOptions {
                        targets: target.into_iter().collect(),
                        dry_run,
                        force,
                        isolated,
                        jobs,
                    },
                    &SyncOptions { offline, branch },
                )?;
                let attention = report.needs_attention();
                let mut summary = format!(
                    "{} · {} {} · {} affected · {} fetched · {} restored",
                    if dry_run { "Plan" } else { "Update" },
                    report.runs.len(),
                    if dry_run { "planned" } else { "runs" },
                    report.affected.len(),
                    report.fetched,
                    report.restored.len(),
                );
                let count = report.diagnostics.len();
                if count > 0 {
                    let suffix = if count == 1 { "" } else { "s" };
                    summary.push_str(&format!(" · {count} definition diagnostic{suffix}"));
                }
                Ok(ActionReport::new(
                    summary,
                    ReportDetail::Update(Box::new(report)),
                    attention,
                ))
            }
            Self::Pin { target, dry_run } => {
                let report = client.pin(
                    &PinOptions {
                        targets: vec![target],
                        dry_run,
                        by: None,
                    },
                    true,
                )?;
                let summary = if dry_run {
                    "Pin plan"
                } else if report.recorded {
                    "Pin recorded"
                } else {
                    "Pin not recorded"
                };
                let attention = report.has_failures();
                Ok(ActionReport::new(
                    summary,
                    ReportDetail::Pin(Box::new(report)),
                    attention,
                ))
            }
            Self::Add(opts) => Ok(ActionReport::new(
                "Definition created",
                ReportDetail::Path(client.add(&opts)?),
                false,
            )),
            Self::Remove(id) => Ok(ActionReport::new(
                format!("Removed definition for {id}"),
                ReportDetail::Removed(client.remove(&id, false, false)?),
                false,
            )),
            Self::CreateBranch(name) => {
                client.change_branch(&name, false)?;
                Ok(ActionReport::message(format!("Created branch {name}")))
            }
            Self::Switch(name) => {
                client.switch_branch(&name)?;
                Ok(ActionReport::message(format!("Switched to {name}")))
            }
            Self::Merge(name) => {
                let issues = client.merge_branch(&name)?;
                let attention = !issues.is_empty();
                Ok(ActionReport::new(
                    format!("Merged {name} · {} findings", issues.len()),
                    ReportDetail::Issues(issues),
                    attention,
                ))
            }
            Self::DeleteBranch(name) => {
                client.change_branch(&name, true)?;
                Ok(ActionReport::message(format!("Removed branch {name}")))
            }
            Self::Resolve { id, side } => {
                let result = client.resolve_version(&id, side.as_deref())?;
                Ok(ActionReport::new(
                    if result.is_some() {
                        "Resolution recorded"
                    } else {
                        "Working definition prepared for resolution"
                    },
                    ReportDetail::Version(result),
                    false,
                ))
            }
            Self::Revert { id, version } => {
                let (_, created) = client.revert_version(&format!("{id}@{version}"))?;
                Ok(ActionReport::new(
                    format!("Reverted {id} by recording a new version"),
                    ReportDetail::Version(Some(created)),
                    false,
                ))
            }
            Self::Push(peer) => {
                let report = client.push(Some(&peer))?;
                let attention = !report.unshared.is_empty();
                Ok(ActionReport::new(
                    format!(
                        "Sent {} records and {} objects to {peer}",
                        report.records, report.objects
                    ),
                    ReportDetail::Sync(report),
                    attention,
                ))
            }
            Self::SetConfig { layer, key, value } => Ok(ActionReport::new(
                format!("Saved {key}"),
                ReportDetail::Path(client.config_set(layer, &key, &value)?),
                false,
            )),
            Self::Gc => {
                let report = client.gc()?;
                let attention = !report.corrupt.is_empty();
                Ok(ActionReport::new(
                    format!(
                        "Checked {} · {} corrupt · {} removed",
                        report.checked,
                        report.corrupt.len(),
                        report.removed
                    ),
                    ReportDetail::Gc(report),
                    attention,
                ))
            }
            _ => unreachable!("operations handled before opening a worktree"),
        }
    }
}

fn assess(mut client: Client, settings: Assess, request: AssessRequest) -> Result<ActionReport> {
    let handle = client.register(settings);
    let report = client.call(handle, request)?;
    let (summary, attention) = match &report {
        AssessReport::Verify { passed, knowledge } => {
            let checked = knowledge
                .iter()
                .filter(|item| item.report.has_observations())
                .count();
            let skipped = knowledge.len() - checked;
            (
                format!("Assessed {checked} subject(s) · {skipped} skipped"),
                !passed,
            )
        }
        AssessReport::Decision { passed, results } => {
            (format!("Evaluated {} claim(s)", results.len()), !passed)
        }
        AssessReport::Coverage { .. } | AssessReport::Report(_) => {
            ("Assessment loaded".to_owned(), false)
        }
    };
    Ok(ActionReport::new(
        summary,
        ReportDetail::Assess(Box::new(report)),
        attention,
    ))
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
