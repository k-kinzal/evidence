//! Typed bridge from the workbench to Evidence. This module has no dependency on GPUI.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Read as _;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use evidence_assess::report::{self, CoverageReport, UsageReport};
use evidence_assess::{
    Assess, AssessReport, AssessRequest, AssessmentFile, AssessmentOutcome, Assessments, Provider,
};
use evidence_client::{
    AddOptions, Client, ContentMode, Diagnostic, DiffFilter, Difference, Edge, Error, Health,
    Issue, Layer, LogEntry, ObjectId, Pair, PairView, PinOptions, Project, RefVersion, Relation,
    Selector, SyncOptions, UpdateOptions,
};
use evidence_graph::{GraphExtension, GraphReport, GraphRequest};
use serde::Serialize;
use serde_json::Value;

#[derive(Debug)]
pub(crate) struct Row {
    pub title: String,
    pub tags: Vec<String>,
    pub id: String,
    pub subject: String,
    pub content: ContentMode,
    pub health: Option<Health>,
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
    pub issues: Vec<Issue>,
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

    pub fn open(directory: &Path) -> Result<(Self, Project)> {
        let (project, config_error) = Client::new(directory).project_for_status()?;
        let config_valid = config_error.is_none();
        let mut diagnostics = project.problems().to_vec();
        diagnostics.extend(config_error);
        let (branch, branches) = project.branches()?;
        let mut rows = BTreeMap::new();
        let mut incoming: BTreeMap<String, Vec<Edge>> = BTreeMap::new();
        for pair in project.pairs() {
            let edges = pair_edges(pair);
            for edge in &edges {
                incoming.entry(edge.id.clone()).or_default().push(Edge {
                    id: pair.id.clone(),
                    ..edge.clone()
                });
            }
            rows.insert(
                pair.id.clone(),
                Row {
                    title: meta_string(&pair.file.meta, "title")
                        .unwrap_or_else(|| pair.id.clone()),
                    tags: meta_tags(&pair.file.meta),
                    id: pair.id.clone(),
                    subject: pair.subject_rel.clone(),
                    content: pair.file.content_mode(),
                    health: None,
                    edges,
                },
            );
        }
        for edges in incoming.values_mut() {
            edges.sort_by(|a, b| a.id.cmp(&b.id).then(a.relation.cmp(&b.relation)));
        }
        let config = project.config();
        let workspace = Self {
            root: project.root().to_owned(),
            bare: project.is_bare(),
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
            pending: project.pending_adoptions(),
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
        Ok((workspace, project))
    }

    pub fn apply_review(&mut self, review: Review) {
        for (id, health) in review.health {
            if let Some(row) = self.rows.get_mut(&id) {
                row.health = Some(health);
            }
        }
        self.diagnostics
            .retain(|diagnostic| diagnostic.code == "config" && diagnostic.file.is_none());
        self.diagnostics.extend(review.diagnostics);
        self.issues = review.issues;
        self.review_complete = true;
    }

    #[cfg(test)]
    pub fn load(directory: &Path) -> Result<Self> {
        let (mut workspace, project) = Self::open(directory)?;
        workspace.apply_review(inspect_review(&project)?);
        Ok(workspace)
    }

    pub fn changed_count(&self) -> usize {
        self.rows
            .values()
            .filter(|row| row.health.is_some_and(|health| health != Health::Ok))
            .count()
    }

    pub fn neighbors(&self, id: &str, downstream: bool) -> &[Edge] {
        if downstream {
            self.incoming.get(id).map_or(&[], Vec::as_slice)
        } else {
            self.rows.get(id).map_or(&[], |row| row.edges.as_slice())
        }
    }

    pub fn initial_pair(&self) -> Option<String> {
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

pub(crate) struct Review {
    health: Vec<(String, Health)>,
    diagnostics: Vec<Diagnostic>,
    issues: Vec<Issue>,
}

pub(crate) fn inspect_review(project: &Project) -> Result<Review> {
    let health = project
        .statuses()
        .into_iter()
        .map(|status| (status.id, status.health))
        .collect();
    Ok(Review {
        health,
        diagnostics: project.validate(&[])?,
        issues: project.distributed_status()?,
    })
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
    Pair {
        pair: Box<PairView>,
        description: Option<String>,
        author: Option<String>,
        tags: Vec<String>,
        resolved_targets: BTreeMap<String, String>,
    },
    Assessments {
        pair: Box<PairView>,
        file: Result<Option<AssessmentFile>>,
    },
    Files {
        subject_path: PathBuf,
        definition_path: PathBuf,
        subject: Result<Preview>,
        definition: Result<Preview>,
    },
    History(History),
    Coverage(Box<Coverage>),
}

#[cfg(test)]
pub(crate) fn detail(root: &Path, id: &str, tab: Tab, all_branches: bool) -> Result<Detail> {
    let (project, _) = Client::new(root).project_for_status()?;
    inspect_pair(&project, id, tab, all_branches)
}

pub(crate) fn inspect_pair(
    project: &Project,
    id: &str,
    tab: Tab,
    all_branches: bool,
) -> Result<Detail> {
    if tab == Tab::History {
        let versions = match project.version_log(id, None, all_branches) {
            Ok(versions) => versions,
            Err(Error::NotFound(_)) if project.pair(id).is_some() => Vec::new(),
            Err(error) => return Err(error.into()),
        };
        return Ok(Detail::History(History { versions }));
    }
    let pair = project
        .pair(id)
        .with_context(|| format!("No working definition for {id}"))?;
    Ok(match tab {
        Tab::Content => Detail::Files {
            subject_path: pair.subject_path.clone(),
            definition_path: pair.evid_path.clone(),
            subject: preview(&pair.subject_path),
            definition: preview(&pair.evid_path),
        },
        Tab::Coverage => {
            let usage = report::usage(project, &[(pair, None)], None)?
                .into_iter()
                .next()
                .context("No usage report")?
                .1
                .map_err(Into::into);
            Detail::Coverage(Box::new(Coverage {
                subject: report::coverage(project, pair).map_err(Into::into),
                usage,
            }))
        }
        Tab::Assessments => Detail::Assessments {
            pair: Box::new(project.show(pair)),
            file: Assessments::new(project).file(pair).map_err(Into::into),
        },
        _ => Detail::Pair {
            pair: Box::new(project.show(pair)),
            description: meta_string(&pair.file.meta, "description"),
            author: meta_string(&pair.file.meta, "author"),
            tags: meta_tags(&pair.file.meta),
            resolved_targets: pair
                .file
                .evidence
                .iter()
                .flat_map(|entry| entry.from.refs())
                .map(|reference| {
                    let resolved = pair
                        .resolve_target(reference.target())
                        .unwrap_or(reference.target())
                        .to_owned();
                    (reference.target().to_owned(), resolved)
                })
                .collect(),
        },
    })
}

fn pair_edges(pair: &Pair) -> Vec<Edge> {
    let mut edges = pair.edges();
    for entry in pair.file.evidence.iter() {
        let relation = if entry.is_automated() {
            Relation::Input
        } else {
            Relation::Claim
        };
        for reference in entry.from.refs() {
            if pair.resolve_target(reference.target()).is_some() {
                continue;
            }
            let target = reference.target();
            if target == pair.id {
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
    let mut end = text.len().min(64 * 1024);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    Ok(Preview::Text(text[..end].to_owned(), truncated))
}

#[derive(Debug, Clone)]
pub(crate) struct Excerpt {
    pub id: String,
    pub revision: Option<String>,
    pub path: Option<String>,
    pub select: Option<Selector>,
}

pub(crate) fn excerpt(root: &Path, request: Excerpt) -> Result<String> {
    let project = Client::new(root).project()?;
    let text = if let Some(revision) = request.revision {
        project.revision_text(
            &request.id,
            revision.parse()?,
            request.path.as_deref(),
            false,
        )?
    } else {
        project
            .inspect()
            .subject(&request.id, RefVersion::Current)?
            .text(request.path.as_deref())?
    };
    let text = match request.select {
        Some(select) => select.extract(&text)?,
        None => &text,
    };
    let mut chars = text.chars();
    let mut output = chars.by_ref().take(40_000).collect::<String>();
    if chars.next().is_some() {
        output.push_str("\n… excerpt truncated");
    }
    Ok(output)
}

pub(crate) fn diff(root: &Path, left: &str, right: Option<&str>) -> Result<Difference> {
    Ok(Client::new(root).version_diff(left, right, DiffFilter::default())?)
}

pub(crate) fn query(root: &Path, query: &str) -> Result<GraphReport> {
    let mut client = Client::new(root);
    let graph = client.register(GraphExtension);
    client.call(
        graph,
        GraphRequest {
            query: Some(query.to_owned()),
        },
    )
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
        settings: Assess,
    },
    Replay {
        target: String,
        run: ObjectId,
    },
}

pub(crate) struct Outcome {
    pub summary: String,
    pub data: Value,
    pub needs_attention: bool,
    pub open: Option<PathBuf>,
}

impl Outcome {
    fn report(
        summary: impl Into<String>,
        data: impl Serialize,
        needs_attention: bool,
    ) -> Result<Self> {
        Ok(Self {
            summary: summary.into(),
            data: serde_json::to_value(data)?,
            needs_attention,
            open: None,
        })
    }

    fn message(summary: impl Into<String>) -> Result<Self> {
        Self::report(summary, (), false)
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
            Self::Assess { .. } => "Assess citations",
            Self::Replay { .. } => "Replay assessment",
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

    pub fn run(self, directory: &Path) -> Result<Outcome> {
        let client = Client::new(directory);
        let operation = match self {
            Self::Initialize(path, bare) => {
                let root = client.initialize(Some(&path), bare)?;
                return Ok(Outcome {
                    open: Some(root),
                    ..Outcome::message("Project initialized")?
                });
            }
            Self::Clone {
                remote,
                destination,
            } => {
                let (root, report) = client.clone_peer(&remote, Some(&destination))?;
                let attention = report.needs_attention();
                return Ok(Outcome {
                    open: Some(root),
                    ..Outcome::report("Peer cloned", report, attention)?
                });
            }
            Self::Assess { target, settings } => {
                return assess(
                    client,
                    settings,
                    AssessRequest::CitationCorrectness {
                        targets: vec![target],
                        questions_per_request: 8,
                    },
                );
            }
            Self::Replay { target, run } => {
                let project = client.project()?;
                let pair = project.find(&target)?;
                let archive = Assessments::new(&project).archive(pair, run)?;
                let connection = &archive.exchange["connection"];
                let settings = Assess {
                    provider: connection
                        .get("provider")
                        .and_then(|v| serde_json::from_value::<Provider>(v.clone()).ok()),
                    endpoint: connection
                        .get("endpoint")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    model: connection
                        .get("model")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    ..Assess::default()
                };
                return assess(client, settings, AssessRequest::Replay { target, run });
            }
            operation => operation,
        };
        let mut project = client.project()?;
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
                let report = project.update_with_sync(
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
                    "{} · {} {} · {} to review · {} fetched · {} restored",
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
                Outcome::report(summary, report, attention)
            }
            Self::Pin { target, dry_run } => {
                let report = project.pin_with_sync(
                    &PinOptions {
                        targets: vec![target],
                        dry_run,
                        by: None,
                    },
                    true,
                )?;
                let summary = if dry_run { "Pin plan" } else { "Pin recorded" };
                let attention = report.has_failures();
                Outcome::report(summary, report, attention)
            }
            Self::Add(opts) => Outcome::report("Definition created", project.add(&opts)?, false),
            Self::Remove(id) => Outcome::report(
                format!("Removed definition for {id}"),
                project.remove(&id, true, false)?,
                false,
            ),
            Self::CreateBranch(name) => {
                project.change_branch(&name, false)?;
                Outcome::message(format!("Created branch {name}"))
            }
            Self::Switch(name) => {
                project.switch_branch(&name)?;
                Outcome::message(format!("Switched to {name}"))
            }
            Self::Merge(name) => {
                let issues = project.merge_branch(&name)?;
                let attention = !issues.is_empty();
                Outcome::report(
                    format!("Merged {name} · {} findings", issues.len()),
                    issues,
                    attention,
                )
            }
            Self::DeleteBranch(name) => {
                project.change_branch(&name, true)?;
                Outcome::message(format!("Removed branch {name}"))
            }
            Self::Resolve { id, side } => {
                let result = project.resolve_version(&id, side.as_deref())?;
                Outcome::report(
                    if result.is_some() {
                        "Resolution recorded"
                    } else {
                        "Working definition prepared for resolution"
                    },
                    result,
                    false,
                )
            }
            Self::Revert { id, version } => Outcome::report(
                format!("Reverted {id} by recording a new version"),
                project.revert_version(&id, Some(&version))?,
                false,
            ),
            Self::Push(peer) => {
                let report = project.push(Some(&peer))?;
                let attention = !report.unshared.is_empty();
                Outcome::report(
                    format!(
                        "Sent {} records and {} objects to {peer}",
                        report.records, report.objects
                    ),
                    report,
                    attention,
                )
            }
            Self::SetConfig { layer, key, value } => Outcome::report(
                format!("Saved {key}"),
                project.config().set(layer, &key, &value)?,
                false,
            ),
            Self::Gc => {
                let report = project.gc()?;
                let attention = !report.corrupt.is_empty();
                Outcome::report(
                    format!(
                        "Checked {} · {} corrupt · {} removed",
                        report.checked,
                        report.corrupt.len(),
                        report.removed
                    ),
                    report,
                    attention,
                )
            }
            _ => unreachable!("operations handled before opening a worktree"),
        }
    }
}

fn assess(mut client: Client, settings: Assess, request: AssessRequest) -> Result<Outcome> {
    let handle = client.register(settings);
    match client.call(handle, request)? {
        AssessReport::Evaluation { id, results } => {
            let needs_attention = results
                .iter()
                .any(|result| !matches!(result.outcome, AssessmentOutcome::Assessed { .. }));
            Outcome::report(
                format!("Recorded {} assessments", results.len()),
                serde_json::json!({ "run": id, "results": results }),
                needs_attention,
            )
        }
    }
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
