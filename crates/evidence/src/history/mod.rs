//! File-level versioning and synchronization.

mod inspect;
mod merge;
mod record;
mod worktree;
pub(crate) use worktree::current_line;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use evidence_ledger::objects::ObjectId;
use jiff::Timestamp;

use crate::layout::{Layer, Layout};
use crate::workspace::Workspace;
use crate::{Error, PinOptions, PinReport, Result, UpdateOptions, UpdateReport};

pub use inspect::{Difference, GcReport, LogEntry};
pub use record::{Record, RecordKind};
pub use worktree::{SyncIssue, SyncReport};

/// Access control and rate-limit configuration for serving a project's peer sync endpoint.
#[derive(Debug, Clone, Default)]
pub struct PeerPolicy {
    /// Whether peers are permitted to push new records and shared objects.
    pub receive: bool,
    /// Optional principal allow-list for read operations (`sha256:...`, `loopback`, or IP/CIDR).
    pub read_allow: Vec<String>,
    /// Per-branch write allow-lists (`"*"` matches any branch).
    pub write_allow: std::collections::BTreeMap<String, Vec<String>>,
    /// Maximum bytes accepted in a single push session.
    pub push_bytes: Option<u64>,
    /// Maximum cumulative bytes accepted per peer principal.
    pub peer_bytes: Option<u64>,
}

/// Loads the optional mTLS identity from `EVIDENCE_TLS_CA`, `EVIDENCE_TLS_CERT`, and
/// `EVIDENCE_TLS_KEY`.
pub(crate) fn tls_identity_from_env() -> Result<Option<evidence_ledger::transport::TlsIdentity>> {
    Ok(evidence_ledger::transport::TlsIdentity::from_env_vars(
        "EVIDENCE_TLS_CA",
        "EVIDENCE_TLS_CERT",
        "EVIDENCE_TLS_KEY",
    )?)
}

/// Serves an Evidence project (or bare peer store) over the peer synchronization protocol.
pub fn serve_peer(dir: &Path, listen: &str, policy: PeerPolicy) -> Result<()> {
    let root = Layout::discover(dir)?;
    let ledger = Layout::ledger_at(&root);
    let mut transport_policy = evidence_ledger::transport::Policy::new(
        policy.receive,
        policy.write_allow,
        policy.push_bytes,
        policy.peer_bytes,
    )?;
    if !policy.read_allow.is_empty() {
        transport_policy = transport_policy.with_read_allow(&policy.read_allow)?;
    }
    let identity = tls_identity_from_env()?;
    Ok(evidence_ledger::transport::serve(
        ledger,
        listen,
        transport_policy,
        identity,
    )?)
}

/// Reads the effective configuration of the project containing `dir` without exposing Ledger types.
pub fn peer_config(dir: &Path) -> Result<crate::LoadedConfig> {
    let root = Layout::discover(dir)?;
    crate::LoadedConfig::load(Some(&root))
}

pub(crate) use record::{LocatedSource, subject_relative};
pub(crate) use worktree::{DefinitionRevision, SubjectRevision, Worktree, bare};

/// Synchronization options for an update.
#[derive(Debug, Clone, Default)]
pub struct SyncOptions {
    /// Work from the records already stored locally.
    pub offline: bool,
    /// Fetch a different branch without adopting it in this working tree.
    pub branch: Option<String>,
}

/// Create a peer store without a worktree.
pub fn initialize_bare(dir: &Path) -> Result<PathBuf> {
    let root = crate::Project::initialize(dir)?;
    worktree::initialize_bare(&root)?;
    Ok(root)
}

/// Create a working copy, configure its origin, and update it.
pub fn clone_peer(
    cwd: &Path,
    remote: &str,
    destination: Option<&Path>,
) -> Result<(PathBuf, UpdateReport)> {
    clone_peer_with_readers(cwd, remote, destination, &crate::ItemReaders::default())
}

/// Clone and run the initial update with item readers supplied by the application.
pub fn clone_peer_with_readers(
    cwd: &Path,
    remote: &str,
    destination: Option<&Path>,
    readers: &crate::ItemReaders,
) -> Result<(PathBuf, UpdateReport)> {
    let remote = if remote.contains("://") {
        remote.to_owned()
    } else {
        let path = cwd.join(remote);
        std::fs::canonicalize(&path)
            .map_err(|error| Error::io(&path, error))?
            .to_string_lossy()
            .into_owned()
    };
    let default_dir = || {
        let name = remote
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or("evidence");
        cwd.join(if name.is_empty() || name.contains(':') {
            "evidence"
        } else {
            name
        })
    };
    let dir = destination.map_or_else(default_dir, |p| cwd.join(p));
    if dir.is_dir()
        && std::fs::read_dir(&dir)
            .map_err(|e| Error::io(&dir, e))?
            .next()
            .is_some()
    {
        return Err(Error::Usage(format!(
            "clone destination {} is not empty",
            dir.display()
        )));
    }
    let parent = dir.parent().unwrap_or(cwd);
    std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    let staging = tempfile::tempdir_in(parent).map_err(|e| Error::io(parent, e))?;
    let root = crate::Project::initialize(staging.path())?;
    let layout = Layout::open(&root)?;
    let quoted = toml_edit::Value::from(remote).to_string();
    layout
        .config()
        .set(Layer::Local, "remote.origin.url", &quoted)?;
    let mut project = crate::Project::open_with_readers(&root, readers)?;
    let report = project.update(&UpdateOptions::default())?;
    drop(project);
    std::fs::rename(staging.path(), &dir).map_err(|e| Error::io(&dir, e))?;
    Ok((
        std::fs::canonicalize(&dir).map_err(|e| Error::io(&dir, e))?,
        report,
    ))
}

pub(crate) fn push(layout: &Layout, remote: Option<&str>) -> Result<SyncReport> {
    worktree::push(layout, remote)
}

pub(crate) fn retained_snapshots(
    layout: &Layout,
    drop_history: bool,
) -> Result<Vec<(ObjectId, Option<evidence_ledger::objects::ObjectKind>)>> {
    Worktree::open_history(layout, None)?.local_snapshots(drop_history)
}

pub(crate) fn linked_objects(
    layout: &Layout,
    id: &str,
    namespace: Option<&str>,
) -> Result<crate::derived::ObjectLinks> {
    Ok(Worktree::open_history(layout, Some(id))?.linked_objects(id, namespace))
}

pub(crate) fn status(layout: &Layout, ws: &Workspace) -> Result<Vec<SyncIssue>> {
    Ok(Worktree::open(layout)?.issues(ws))
}

pub(crate) fn update(
    layout: &Layout,
    cwd: &Path,
    now: Timestamp,
    options: &UpdateOptions,
    sync: &SyncOptions,
) -> Result<UpdateReport> {
    let _guard = if options.dry_run {
        None
    } else {
        Some(layout.lock()?)
    };
    let read_guard = options
        .dry_run
        .then(|| layout.journal().read_lock())
        .transpose()?;
    if read_guard.as_ref().is_some_and(|r| r.pending() != 0) {
        return Err(Error::Conflict("update recovery is pending".into()));
    }
    let dry_layout;
    let layout = if options.dry_run || worktree::bare(layout.root()) {
        layout
    } else {
        dry_layout = layout.writable()?;
        dry_layout.journal().recover()?;
        &dry_layout
    };
    if options.dry_run {
        return update_locked(layout, cwd, now, options, sync);
    }
    if worktree::bare(layout.root()) {
        layout.journal().recover()?;
        return layout
            .journal()
            .operation(|| update_locked(layout, cwd, now, options, sync));
    }
    let report = layout
        .journal()
        .operation(|| update_locked(layout, cwd, now, options, sync))?;
    if layout.config().config.gc.auto {
        inspect::auto_gc(layout, sync.branch.as_deref())?;
    }
    Ok(report)
}

fn update_locked(
    layout: &Layout,
    cwd: &Path,
    now: Timestamp,
    options: &UpdateOptions,
    sync: &SyncOptions,
) -> Result<UpdateReport> {
    let mut wt = Worktree::open(layout)?;
    let branch = sync
        .branch
        .clone()
        .unwrap_or_else(|| wt.branch().to_owned());
    if !record::valid_name(&branch) {
        return Err(Error::Usage(format!("invalid branch `{branch}`")));
    }
    let bare = worktree::bare(layout.root());
    let use_worktree = branch == wt.branch() && !bare;
    let scope = worktree::targets(layout, cwd, &options.targets, false)?;
    if use_worktree && !options.dry_run {
        wt.discover_edits(now, &BTreeSet::new())?;
    }
    let mut fetched = 0;
    if !sync.offline {
        wt.connect(None)?;
        fetched = wt.fetch(&branch, scope.as_ref(), options.dry_run)?;
    }
    if !use_worktree {
        if !options.dry_run && !sync.offline {
            let selected = wt.records.select(&branch, scope.as_ref());
            for record in selected.values() {
                wt.fetch_objects(&record.adoption)?;
            }
        }
        return Ok(UpdateReport {
            dry_run: options.dry_run,
            fetched,
            ..UpdateReport::default()
        });
    }
    let (issues, blocked) = wt.prepared(scope.as_ref(), options.dry_run)?;
    let mut report = match crate::update::execute_plan(layout, cwd, now, options, &blocked, &mut wt)
    {
        Ok(report) => report,
        Err(Error::NotFound(_)) if !issues.is_empty() => UpdateReport {
            dry_run: options.dry_run,
            ..UpdateReport::default()
        },
        Err(error) => return Err(error),
    };
    report.fetched = fetched;
    report.distributed = issues;
    Ok(report)
}

pub(crate) fn pin(
    layout: &Layout,
    cwd: &Path,
    now: Timestamp,
    opts: &PinOptions,
    offline: bool,
) -> Result<PinReport> {
    let _guard = if opts.dry_run {
        None
    } else {
        Some(layout.lock()?)
    };
    let read_guard = opts
        .dry_run
        .then(|| layout.journal().read_lock())
        .transpose()?;
    if read_guard.as_ref().is_some_and(|r| r.pending() != 0) {
        return Err(Error::Conflict("pin recovery is pending".into()));
    }
    let writable;
    let layout = if opts.dry_run {
        layout
    } else {
        writable = layout.writable()?;
        writable.journal().recover()?;
        &writable
    };
    if opts.dry_run {
        return pin_locked(layout, cwd, now, opts, offline);
    }
    layout
        .journal()
        .operation(|| pin_locked(layout, cwd, now, opts, offline))
}

fn pin_locked(
    layout: &Layout,
    cwd: &Path,
    now: Timestamp,
    opts: &PinOptions,
    offline: bool,
) -> Result<PinReport> {
    if worktree::bare(layout.root()) {
        return Err(Error::Usage(
            "a bare peer has no working subjects to pin".into(),
        ));
    }
    let mut wt = Worktree::open(layout)?;
    let scope = worktree::targets(layout, cwd, &opts.targets, true)?;
    if !offline {
        wt.connect(None)?;
        let branch = wt.branch().to_owned();
        wt.fetch(&branch, scope.as_ref(), opts.dry_run)?;
    }
    let (issues, _) = wt.prepared(scope.as_ref(), opts.dry_run)?;
    let fatal: Vec<_> = issues
        .into_iter()
        .filter(|i| i.code == "local-edit" || i.code == "missing-object" || i.code == "waiting")
        .collect();
    if !fatal.is_empty() {
        return Err(Error::Conflict(
            fatal
                .iter()
                .map(|i| format!("{}: {}", i.id, i.message))
                .collect::<Vec<_>>()
                .join("\n"),
        ));
    }
    let ws = Workspace::load(layout)?;
    for knowledge in ws.knowledge() {
        if scope.as_ref().is_none_or(|ids| ids.contains(&knowledge.id))
            && wt.unresolved_markers(knowledge)
        {
            return Err(Error::Conflict(format!(
                "{} still contains conflict markers",
                knowledge.id
            )));
        }
    }
    crate::pin::pin(layout, cwd, now, opts, &mut wt)
}

pub(crate) fn branches(layout: &Layout) -> Result<(String, BTreeSet<String>)> {
    let wt = Worktree::open(layout)?;
    Ok((wt.branch().to_owned(), wt.branches()))
}

pub(crate) fn change_branch(
    layout: &Layout,
    name: &str,
    delete: bool,
    now: Timestamp,
) -> Result<()> {
    write(layout, |wt| {
        if delete {
            wt.delete_branch(name)
        } else {
            wt.discover_edits(now, &BTreeSet::new())?;
            wt.create_branch(name)
        }
    })
}

pub(crate) fn switch(layout: &Layout, branch: &str) -> Result<()> {
    write(layout, |wt| wt.switch(branch))
}

pub(crate) fn merge(layout: &Layout, branch: &str) -> Result<Vec<SyncIssue>> {
    write(layout, |wt| wt.merge_branch(branch))
}

pub(crate) fn resolve(
    layout: &Layout,
    id: &str,
    side: Option<&str>,
    now: Timestamp,
) -> Result<Option<ObjectId>> {
    write(layout, |wt| {
        wt.record_unresolved(id)?;
        if let Some(side) = side {
            let (parent, conflict) = wt.conflict(id)?;
            let version = match side {
                "ours" => wt
                    .applied(id)
                    .filter(|hash| conflict.parents.contains(hash)),
                "theirs" => conflict
                    .parents
                    .iter()
                    .copied()
                    .find(|hash| Some(*hash) != wt.applied(id)),
                _ => Some(wt.version(id, side)?).filter(|hash| conflict.parents.contains(hash)),
            }
            .ok_or_else(|| Error::Usage(format!("unknown side `{side}` for {id}")))?;
            return wt
                .adopt_version(version, parent, RecordKind::Resolve, now, true)
                .map(Some);
        }
        wt.resolve_markers(id)?;
        Ok(None)
    })
}

pub(crate) fn revert(
    layout: &Layout,
    id: &str,
    version: Option<&str>,
    now: Timestamp,
) -> Result<ObjectId> {
    write(layout, |wt| wt.revert(id, version, now))
}

fn write<T>(layout: &Layout, op: impl FnOnce(&mut Worktree<'_>) -> Result<T>) -> Result<T> {
    if worktree::bare(layout.root()) {
        return Err(Error::Usage("this operation requires a worktree".into()));
    }
    let _lock = layout.lock()?;
    let writable = layout.writable()?;
    writable.journal().recover()?;
    let mut worktree = Worktree::open_history(&writable, None)?;
    worktree.try_object_peers = true;
    op(&mut worktree)
}

pub(crate) use inspect::{diff, gc, log, verify};
