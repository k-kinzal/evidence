//! Records the versions a manual evidence entry was confirmed against.
//!
//! [`build`] creates pins from versions provided by the caller. Explicit pinning updates
//! only the requested pins and commits all planned pairs together or not at all.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use evidence_ledger::objects::ObjectId;
use jiff::Timestamp;
use serde::Serialize;

use crate::adoption::AdoptedSubjects;
use crate::error::{Error, Result};
use crate::fingerprint;
use crate::format::{KnowledgeOrigin, EvidenceEntry, Reference};
use crate::state::{PinRecord, PinnedContent, PinnedReference, PinnedTarget, SnapshotStorage};
use crate::layout::Layout;
use crate::snapshot::{ResolveError, Resolver, Version, capture, disk_snapshot};
use crate::status::ANCHOR_LIMIT;
use crate::storage_policy;
use crate::workspace::{Pair, Workspace};

/// Who and what recorded a pin.
pub(crate) struct PinSource<'a> {
    pub(crate) at: Timestamp,
    pub(crate) by: Option<&'a str>,
    pub(crate) run: Option<&'a str>,
}

/// Builds the pin of a manual `entry`: the subject `version` and its optional UTF-8 `text`,
/// and the version of each reference from `version_of`. Every version must already be in the
/// object store.
pub(crate) fn build(
    resolver: &Resolver<'_>,
    pair: &Pair,
    entry: &EvidenceEntry,
    subject: &Version,
    text: Option<&str>,
    version_of: &dyn Fn(&Reference) -> std::result::Result<Version, ResolveError>,
    source: &PinSource<'_>,
) -> std::result::Result<PinRecord, Vec<String>> {
    let mut problems = Vec::new();
    let (fragment, anchor) = match &entry.at {
        Some(selector) => {
            if let Some(text) = text {
                match resolver.selections.select(selector, text) {
                    Ok((span, content)) => {
                        let claimed = span.text(text);
                        (
                            Some(ObjectId::of(content.as_bytes())),
                            (claimed.len() <= ANCHOR_LIMIT).then(|| claimed.to_owned()),
                        )
                    }
                    Err(e) => {
                        problems.push(format!("range {selector}: {e}"));
                        (None, None)
                    }
                }
            } else {
                problems.push("subject is not UTF-8 text".into());
                (None, None)
            }
        }
        None => match text {
            Some(text) => (
                Some(ObjectId::of(text.as_bytes())),
                (text.len() <= ANCHOR_LIMIT).then(|| text.to_owned()),
            ),
            None => (Some(subject.snapshot()), None),
        },
    };

    let mut evidence = Vec::new();
    for reference in entry.from.refs() {
        let resolved = version_of(reference).and_then(|v| {
            let fragment = resolver.fragment(&v, reference.path(), reference.selector())?;
            Ok((v, fragment))
        });
        match resolved {
            Ok((version, fragment)) => evidence.push(PinnedReference {
                directory: version.object().kind == evidence_ledger::objects::ObjectKind::Tree,
                key: reference.key(),
                target_id: pair.resolve_target(&reference.target).map(str::to_owned),
                snapshot: version.snapshot(),
                storage: version.storage(),
                fragment,
            }),
            Err(e) => problems.push(format!("`{}`: {e}", reference.key())),
        }
    }
    let mut selected = BTreeSet::new();
    for query in entry.from.queries() {
        match resolver.select(query) {
            Ok(found) => selected.extend(found.into_iter().filter(|t| t.id != pair.id)),
            Err(e) => problems.push(format!("query `{query}`: {e}")),
        }
    }
    let Some(fragment) = fragment else {
        return Err(problems);
    };
    if !problems.is_empty() {
        return Err(problems);
    }
    Ok(PinRecord {
        recorded_at: source.at,
        recorded_by: source.by.map(str::to_owned),
        run: source.run.map(str::to_owned),
        definition: fingerprint::evidence_entry(entry),
        content: PinnedContent {
            directory: subject.object().kind == evidence_ledger::objects::ObjectKind::Tree,
            snapshot: subject.snapshot(),
            storage: subject.storage(),
            fragment,
        },
        anchor,
        evidence,
        selected,
    })
}

/// Options for explicit evidence pinning.
#[derive(Debug, Clone, Default)]
pub struct PinOptions {
    /// Ids or paths, each optionally followed by `#<entry key or id>`. Required.
    pub targets: Vec<String>,
    /// Who pins (defaults to `user.name` from the config).
    pub by: Option<String>,
    /// Resolve and check everything, but record nothing.
    pub dry_run: bool,
}

/// One pinned reference, as reported.
#[derive(Debug, Clone, Serialize)]
pub struct PinnedVersion {
    /// Reference key.
    pub key: String,
    /// Snapshot pinned.
    pub snapshot: String,
    /// Hash of the selected part.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fragment: Option<String>,
}

/// One pinned evidence entry, as reported.
#[derive(Debug, Clone, Serialize)]
pub struct PinnedClaim {
    /// Entry id or derived key.
    pub claim: String,
    /// Subject snapshot pinned.
    pub subject: String,
    /// Hash of the covered range.
    pub fragment: String,
    /// Reference versions pinned.
    pub evidence: Vec<PinnedVersion>,
    /// What the queries selected.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub selected: BTreeSet<PinnedTarget>,
}

/// An evidence entry that could not be pinned.
#[derive(Debug, Clone, Serialize)]
pub struct PinFailure {
    /// Entry key (`None`: the whole pair).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub claim: Option<String>,
    /// Why.
    pub reasons: Vec<String>,
}

/// Pins of one pair.
#[derive(Debug, Clone, Serialize)]
pub struct PairPins {
    /// Evidence id.
    pub id: String,
    /// Entries pinned (or, in a dry run or when anything failed, that would be pinned).
    pub pinned: Vec<PinnedClaim>,
    /// Entries that could not be pinned.
    pub failed: Vec<PinFailure>,
}

/// Result of [`crate::Project::pin`].
#[derive(Debug, Clone, Default, Serialize)]
pub struct PinReport {
    /// Nothing was recorded because this was a dry run.
    pub dry_run: bool,
    /// Whether the pins were recorded (false in a dry run and when anything failed).
    pub recorded: bool,
    /// Per pair.
    pub pairs: Vec<PairPins>,
}

impl PinReport {
    /// Whether any entry could not be pinned.
    pub fn has_failures(&self) -> bool {
        self.pairs.iter().any(|p| !p.failed.is_empty())
    }
}

/// A target split into the pair part and an optional entry key.
fn split_target<'t>(
    ws: &Workspace,
    layout: &Layout,
    cwd: &Path,
    target: &'t str,
) -> (&'t str, Option<&'t str>) {
    if ws.select(layout, cwd, &[target.to_owned()]).is_ok() {
        return (target, None);
    }
    match target.rsplit_once('#') {
        Some((pair, entry)) if !entry.is_empty() => (pair, Some(entry)),
        _ => (target, None),
    }
}

struct Planned<'a> {
    pair: &'a Pair,
    /// The evidence file text the pins are computed from.
    text: String,
    /// The captured subject of an editable pair.
    captured: Option<ObjectId>,
    /// Referenced editable subjects verified at commit time against disk changes.
    referenced_editables: Vec<(std::path::PathBuf, String, ObjectId)>,
    subject: Version,
    publish_plain: bool,
    pins: BTreeMap<String, PinRecord>,
}

/// Pins the selected entries against the versions resolved now. All selected entries are
/// recorded together or not at all.
pub(crate) fn pin(
    layout: &Layout,
    cwd: &Path,
    now: Timestamp,
    opts: &PinOptions,
    work: &mut crate::history::Worktree,
) -> Result<PinReport> {
    if opts.targets.is_empty() {
        return Err(Error::Usage(
            "`--pin` needs targets: `<path or id>` or `<path or id>#<entry>`".into(),
        ));
    }
    if !opts.dry_run {
        work.discover_edits(now, &std::collections::BTreeSet::new())?;
    }
    let ws = Workspace::load(layout)?;
    let resolver = Resolver::for_inspection(&ws);
    let by = opts
        .by
        .clone()
        .or_else(|| layout.config().config.user.name.clone());

    // Pair -> selected entry keys (None: all).
    let mut selection: Vec<(&Pair, Option<Vec<String>>)> = Vec::new();
    for target in &opts.targets {
        let (pair_part, entry_key) = split_target(&ws, layout, cwd, target);
        let pairs = ws.select(layout, cwd, &[pair_part.to_owned()])?;
        for pair in pairs {
            if let Some(key) = entry_key
                && pair.file.citation(key).is_none()
            {
                return Err(Error::NotFound(format!("{}#{key}", pair.id)));
            }
            match selection.iter_mut().find(|(p, _)| p.id == pair.id) {
                Some((_, sel)) => match (sel.as_mut(), entry_key) {
                    (Some(list), Some(k)) => list.push(k.to_owned()),
                    (_, None) => *sel = None,
                    (None, Some(_)) => {}
                },
                None => selection.push((pair, entry_key.map(|k| vec![k.to_owned()]))),
            }
        }
    }
    let mut report = PinReport {
        dry_run: opts.dry_run,
        ..PinReport::default()
    };
    let mut planned: Vec<Planned<'_>> = Vec::new();
    for (pair, only) in &selection {
        let mut out = PairPins {
            id: pair.id.clone(),
            pinned: Vec::new(),
            failed: Vec::new(),
        };
        let text = pair.definition_text()?;
        let entries: Vec<_> = pair
            .file
            .citations()
            .into_iter()
            .filter(|entry| only.as_ref().is_none_or(|ids| ids.contains(&entry.key())))
            .collect();
        let needs_text = entries.iter().any(|e| e.at.is_some());
        let subject = match subject_for_pin(&resolver, pair, !entries.is_empty(), needs_text) {
            Ok(s) => s,
            Err(why) => {
                out.failed.push(PinFailure {
                    claim: None,
                    reasons: vec![why],
                });
                report.pairs.push(out);
                continue;
            }
        };
        let (mut version, body) = subject;
        if pair.file.origin() == KnowledgeOrigin::Written && pair.file.schema.is_some() {
            let reasons = match crate::subject_schema::prepare(pair, layout.root()) {
                Ok(Some(schema)) => match resolver.text(&version, None) {
                    Ok(text) => schema.check_text(&text),
                    Err(error) => vec![error.to_string()],
                },
                Ok(None) => Vec::new(),
                Err(problem) => vec![problem.message],
            };
            if !reasons.is_empty() {
                out.failed.push(PinFailure {
                    claim: None,
                    reasons,
                });
                report.pairs.push(out);
                continue;
            }
        }
        let mut references = BTreeMap::new();
        let mut referenced_editables = Vec::new();
        for reference in entries.iter().flat_map(|entry| entry.from.refs()) {
            let resolved_id = pair.resolve_target(&reference.target);
            if resolved_id != Some(pair.id.as_str()) || reference.is_fixed() {
                let resolved = references
                    .entry((reference.target.as_str(), reference.version()))
                    .or_insert_with(|| resolver.version_of(pair, reference));
                if !reference.is_fixed()
                    && let Ok(ver) = resolved
                    && let Some(ref_pair) = ws.resolve_ref(pair, reference)
                    && ref_pair.file.origin() == KnowledgeOrigin::Written
                {
                    referenced_editables.push((
                        ref_pair.subject_path.clone(),
                        ref_pair.subject_rel.clone(),
                        ver.snapshot(),
                    ));
                }
            }
        }
        let mut deps = storage_policy::subject_dependencies(pair, &mut |r| match references
            .get(&(r.target.as_str(), r.version()))
        {
            Some(version) => version.as_ref().ok().and_then(Version::storage),
            None => storage_policy::reference_storage(&resolver, pair, r),
        });
        for ((target, _), version) in &references {
            let dep_id = pair.resolve_target(target).unwrap_or(target);
            deps.add(dep_id, version.as_ref().ok().and_then(Version::storage));
        }
        let publish_plain = match deps.decide(&resolver, pair) {
            Ok(class) => {
                if let Version::Captured { storage, .. } | Version::Frozen(_, storage) =
                    &mut version
                {
                    *storage = class;
                }
                class == SnapshotStorage::Plain
            }
            Err(e) => {
                out.failed.push(PinFailure {
                    claim: None,
                    reasons: vec![e.to_string()],
                });
                report.pairs.push(out);
                continue;
            }
        };
        let captured = match &version {
            Version::Captured { snapshot, .. } => Some(*snapshot),
            Version::Frozen(snapshot, _) => Some(snapshot.root.digest),
            Version::Stored(..) => None,
        };
        let keep = |v: Version| -> std::result::Result<Version, ResolveError> {
            if opts.dry_run {
                return Ok(v);
            }
            resolver
                .keep(&v)
                .map_err(|e| ResolveError::Unreadable(e.to_string()))
        };
        let version_of = |r: &Reference| -> std::result::Result<Version, ResolveError> {
            if pair.resolve_target(&r.target) == Some(pair.id.as_str()) && !r.is_fixed() {
                return Ok(version.clone());
            }
            references
                .get(&(r.target.as_str(), r.version()))
                .cloned()
                .ok_or_else(|| ResolveError::UnknownEvidence(r.target.clone()))?
                .and_then(keep)
        };
        let source = PinSource {
            at: now,
            by: by.as_deref(),
            run: None,
        };
        let mut pins = BTreeMap::new();
        for entry in entries {
            let key = entry.key();
            match build(
                &resolver,
                pair,
                entry,
                &version,
                body.as_deref(),
                &version_of,
                &source,
            ) {
                Ok(record) => {
                    out.pinned.push(PinnedClaim {
                        claim: key.clone(),
                        subject: record.content.snapshot.to_string(),
                        fragment: record.content.fragment.to_string(),
                        evidence: record
                            .evidence
                            .iter()
                            .map(|e| PinnedVersion {
                                key: e.key.clone(),
                                snapshot: e.snapshot.to_string(),
                                fragment: e.fragment.map(|f| f.to_string()),
                            })
                            .collect(),
                        selected: record.selected.clone(),
                    });
                    pins.insert(key, record);
                }
                Err(reasons) => out.failed.push(PinFailure {
                    claim: Some(key),
                    reasons,
                }),
            }
        }
        report.pairs.push(out);
        planned.push(Planned {
            pair,
            text,
            captured,
            referenced_editables,
            subject: version,
            publish_plain,
            pins,
        });
    }
    if opts.dry_run || report.has_failures() {
        return Ok(report);
    }
    commit(work, layout, &resolver, &planned, now)?;
    report.recorded = true;
    Ok(report)
}

/// The subject version entries are pinned against: the captured file of an editable subject,
/// the adopted version of a produced one, which must be what the working file holds.
fn subject_for_pin(
    resolver: &Resolver<'_>,
    pair: &Pair,
    read_text: bool,
    require_text: bool,
) -> std::result::Result<(Version, Option<String>), String> {
    if pair
        
        .state
        .as_ref()
        .is_some_and(|state| state.pins_locked)
    {
        return Err(
            "the existing shared pins are encrypted; open them before pinning again".into(),
        );
    }
    if pair.file.origin() == KnowledgeOrigin::Generated {
        let adopted = pair
            
            .state
            .as_ref()
            .and_then(|s| s.content.as_ref())
            .map(|c| c.snapshot)
            .ok_or_else(|| format!("`{}` has not been produced yet", pair.id))?;
        match disk_snapshot(&pair.subject_path) {
            None => {
                return Err(format!(
                    "the working file {} is missing; `evidence update {}` restores the adopted version",
                    pair.subject_rel, pair.id
                ));
            }
            Some(s) if s != adopted => {
                return Err(format!(
                    "the working file {} differs from the adopted version {}; it is not a \
                     command result and cannot be pinned (restore it with `evidence update {}`)",
                    pair.subject_rel,
                    adopted.short(),
                    pair.id
                ));
            }
            Some(_) => {}
        }
    }
    let version = match pair.file.origin() {
        KnowledgeOrigin::Generated => resolver.current(pair),
        KnowledgeOrigin::Written => capture(
            &pair.subject_path,
            &pair.subject_rel,
            SnapshotStorage::Encrypted,
        ),
    }
    .map_err(|e| e.to_string())?;
    let text = if read_text {
        match resolver.text(&version, None) {
            Ok(t) => Some(t),
            Err(e) if require_text => return Err(e.to_string()),
            Err(_) => None,
        }
    } else {
        None
    };
    Ok((version, text))
}

/// Records the planned pins of every pair together, refusing on any conflict.
fn commit(
    work: &mut crate::history::Worktree,
    layout: &Layout,
    resolver: &Resolver<'_>,
    planned: &[Planned<'_>],
    now: Timestamp,
) -> Result<()> {
    let mut tx = layout.journal().begin("pin")?;
    let layout = &layout.staging(&mut tx)?;
    let mut lock = AdoptedSubjects::load(layout)?;
    let mut published = BTreeMap::new();
    for pin in planned.iter().filter(|p| p.publish_plain) {
        if resolver.keep(&pin.subject)?.object() != pin.subject.object() {
            return Err(Error::Conflict(format!(
                "{} changed while pinning",
                pin.pair.subject_rel
            )));
        }
        if let Some(plain) = crate::plain::publish(
            layout,
            resolver.store,
            pin.pair,
            (pin.subject.object(), pin.subject.storage()),
        )? {
            published.insert(&pin.pair.id, plain);
            lock.staged_public
                .insert(pin.pair.id.clone(), pin.subject.snapshot());
        }
    }
    let mut transitions = Vec::new();
    for p in planned {
        let current = p.pair.definition_text()?;
        let subject_moved = p
            .captured
            .is_some_and(|c| disk_snapshot(&p.pair.subject_path) != Some(c));
        if current != p.text
            || subject_moved
            || resolver
                .ws
                .definition_revisions(p.pair)
                .any(|(path, hash)| std::fs::read(path).map_or(true, |b| ObjectId::of(&b) != *hash))
        {
            tx.abort();
            return Err(Error::Conflict(format!(
                "{} changed while pinning; nothing was recorded",
                if subject_moved {
                    &p.pair.subject_rel
                } else {
                    &p.pair.evid_rel
                }
            )));
        }
        for (ref_path, ref_rel, expected) in &p.referenced_editables {
            if disk_snapshot(ref_path) != Some(*expected) {
                tx.abort();
                return Err(Error::Conflict(format!(
                    "referenced editable subject {ref_rel} changed while pinning; nothing was recorded"
                )));
            }
        }
        if !p.publish_plain && resolver.keep(&p.subject)?.object() != p.subject.object() {
            tx.abort();
            return Err(Error::Conflict(format!(
                "{} changed while pinning; nothing was recorded",
                p.pair.subject_rel
            )));
        }
        let version = Some((p.subject.object(), p.subject.storage()));
        let previous = lock.shared(&p.pair.id);
        let plain = published.get(&p.pair.id).copied();
        let mut state = lock
            .state(layout, &p.pair.id)
            .and_then(crate::protection::writable)
            .map_err(|e| Error::Invalid(format!("{}: {e}", p.pair.evid_rel)))?;
        state.definition_source.clone_from(&p.pair.derivation);
        for (key, record) in &p.pins {
            state.pins.insert(key.clone(), record.clone());
        }
        if p.captured.is_some() {
            state.shared_baseline = None;
        }
        let content = if let Some(snapshot) = plain {
            Some(crate::adoption::SharedContent::Public {
                snapshot,
                run: None,
            })
        } else if let Some(located) = previous
            .as_ref()
            .and_then(crate::adoption::SharedContent::located)
            .cloned()
        {
            Some(crate::adoption::SharedContent::Located(located))
        } else {
            let prev_conf = previous
                .as_ref()
                .and_then(crate::adoption::SharedContent::confidential);
            let prior = p
                .pins
                .is_empty()
                .then_some(prev_conf)
                .flatten()
                .map(|replay| (replay, &state));
            crate::replay::publish(layout, resolver, p.pair, &state, version, prior)?
                .or_else(|| p.pins.is_empty().then_some(prev_conf.cloned()).flatten())
                .map(crate::adoption::SharedContent::Confidential)
        };
        lock.stage_state(
            layout,
            &mut tx,
            &p.pair.id,
            &p.text,
            &state,
            content,
            crate::snapshot::executable(&p.pair.subject_path),
        )?;
        transitions.push(work.stage_subject(
            p.pair,
            &p.text,
            Some(p.subject.snapshot()),
            Some(p.subject.object()),
            lock.entry(&p.pair.id),
            crate::history::RecordKind::Pin,
            now,
            &mut tx,
        )?);
    }
    tx.commit()?;
    for transition in transitions {
        work.accept(transition);
    }
    Ok(())
}

/// Plans pins and calls `between` before attempting to commit them.
#[cfg(test)]
pub(crate) fn plan_then<F: FnOnce()>(layout: &Layout, target: &str, between: F) -> Result<()> {
    let ws = Workspace::load(layout)?;
    let resolver = Resolver::for_inspection(&ws);
    let pair = ws
        .get(target)
        .ok_or_else(|| Error::NotFound(target.into()))?;
    let text = pair.definition_text()?;
    let (version, body) = subject_for_pin(&resolver, pair, true, true).map_err(Error::Invalid)?;
    let captured = match &version {
        Version::Captured { snapshot, .. } => Some(*snapshot),
        Version::Frozen(snapshot, _) => Some(snapshot.root.digest),
        Version::Stored(..) => None,
    };
    let stored = resolver.keep(&version)?;
    let source = PinSource {
        at: Timestamp::now(),
        by: None,
        run: None,
    };
    let version_of = |r: &Reference| {
        resolver.version_of(pair, r).and_then(|v| {
            resolver
                .keep(&v)
                .map_err(|e| ResolveError::Unreadable(e.to_string()))
        })
    };
    let mut pins = BTreeMap::new();
    for entry in pair.file.citations() {
        let record = build(
            &resolver,
            pair,
            entry,
            &stored,
            body.as_deref(),
            &version_of,
            &source,
        )
        .map_err(|e| Error::Invalid(e.join("; ")))?;
        pins.insert(entry.key(), record);
    }
    between();
    commit(
        &mut crate::history::Worktree::open(layout)?,
        layout,
        &resolver,
        &[Planned {
            pair,
            text,
            captured,
            referenced_editables: Vec::new(),
            subject: stored,
            publish_plain: false,
            pins,
        }],
        Timestamp::now(),
    )
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;
    use crate::format::EVID_SCHEMA_URL;

    #[test]
    fn a_definition_changed_after_reading_is_a_conflict() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::open(&Layout::create(dir.path()).unwrap())
            .unwrap()
            .writable()
            .unwrap();
        let root = layout.root().to_path_buf();
        std::fs::write(root.join("req.md"), "# R\n\nR1\n").unwrap();
        std::fs::write(
            root.join("req.md.evid"),
            format!("\"$schema\" = \"{EVID_SCHEMA_URL}\"\nid = \"req\"\n"),
        )
        .unwrap();
        std::fs::write(root.join("d.md"), "# D\n\nD1\n").unwrap();
        let evid = root.join("d.md.evid");
        std::fs::write(
            &evid,
            format!(
                "\"$schema\" = \"{EVID_SCHEMA_URL}\"\nid = \"d\"\n[[evidence]]\nid = \"c\"\nat = \"lines:3\"\nfrom = [\"req\"]\n"
            ),
        )
        .unwrap();
        let before = std::fs::read_to_string(&evid).unwrap();
        let err = plan_then(&layout, "d", || {
            std::fs::write(&evid, before.replace("lines:3", "lines:1")).unwrap();
        })
        .unwrap_err();
        assert!(matches!(err, Error::Conflict(_)), "{err}");
        assert!(!std::fs::read_to_string(&evid).unwrap().contains("[state"));

        // A subject edited after reading is a conflict too.
        std::fs::write(&evid, &before).unwrap();
        let err = plan_then(&layout, "d", || {
            std::fs::write(root.join("d.md"), "# D\n\nD2\n").unwrap();
        })
        .unwrap_err();
        assert!(matches!(err, Error::Conflict(_)), "{err}");
        assert_eq!(std::fs::read_to_string(&evid).unwrap(), before);

        // Without interference, the pin is recorded.
        std::fs::write(root.join("d.md"), "# D\n\nD1\n").unwrap();
        plan_then(&layout, "d", || {}).unwrap();
        let stored = std::fs::read_to_string(&evid).unwrap();
        assert_eq!(stored, before);
        assert!(!layout.meta_dir().join("evidence.lock").exists());
        assert!(!layout.ledger().accepted_heads("main").unwrap().is_empty());
        let state = crate::protection::state_in(&layout, "d").unwrap();
        assert!(state.pins.contains_key("c"));
    }
}
