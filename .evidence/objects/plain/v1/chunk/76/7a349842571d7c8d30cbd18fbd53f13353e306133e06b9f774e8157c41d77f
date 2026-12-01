//! Records the versions a claim was confirmed against.
//!
//! [`build`] creates both explicit and automatic pins from versions provided by the
//! caller. A production uses the versions it captured during its run. Explicit pinning
//! updates only the requested pins.

use std::collections::BTreeMap;
use std::path::Path;

use evidence_ledger::objects::ObjectId;
use jiff::Timestamp;
use serde::Serialize;

use crate::adoption::AdoptedSubjects;
use crate::error::{Error, Result};
use crate::fingerprint;
use crate::format::{
    Claim, ContentMode, PinRecord, PinnedContent, PinnedReference, Reference, SnapshotStorage,
};
use crate::history::{self, Event, PinEvent};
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

/// Builds the pin of `claim`: the subject `version` and its `text`, and the version of each
/// reference from `version_of`. Every version must already be in the object store.
pub(crate) fn build(
    resolver: &Resolver<'_>,
    claim: &Claim,
    subject: &Version,
    text: &str,
    version_of: &dyn Fn(&Reference) -> std::result::Result<Version, ResolveError>,
    source: &PinSource<'_>,
) -> std::result::Result<PinRecord, Vec<String>> {
    let mut problems = Vec::new();
    let selection = match resolver.selections.select(&claim.select, text) {
        Ok(s) => Some(s),
        Err(e) => {
            problems.push(format!("range {}: {e}", claim.select));
            None
        }
    };
    let mut evidence = Vec::new();
    for reference in &claim.evidence {
        let resolved = version_of(reference).and_then(|v| {
            let fragment = resolver.fragment(&v, reference.path(), reference.selector())?;
            Ok((v, fragment))
        });
        match resolved {
            Ok((version, fragment)) => evidence.push(PinnedReference {
                directory: Some(
                    version.object().kind == evidence_ledger::objects::ObjectKind::Tree,
                ),
                key: reference.key(),
                snapshot: version.snapshot(),
                storage: version.storage(),
                fragment,
            }),
            Err(e) => problems.push(format!("`{}`: {e}", reference.key())),
        }
    }
    let Some((span, content)) = selection else {
        return Err(problems);
    };
    if !problems.is_empty() {
        return Err(problems);
    }
    let claimed = span.text(text);
    let fragment = ObjectId::of(content.as_bytes());
    Ok(PinRecord {
        recorded_at: source.at,
        recorded_by: source.by.map(str::to_owned),
        run: source.run.map(str::to_owned),
        definition: fingerprint::claim(claim),
        content: PinnedContent {
            directory: Some(subject.object().kind == evidence_ledger::objects::ObjectKind::Tree),
            snapshot: Some(subject.snapshot()),
            storage: subject.storage(),
            fragment,
        },
        anchor: (claimed.len() <= ANCHOR_LIMIT).then(|| claimed.to_owned()),
        evidence,
    })
}

pub(crate) fn recorded_versions(
    pin: &PinRecord,
) -> impl Iterator<Item = (String, Option<crate::format::SnapshotStorage>)> + '_ {
    pin.content
        .snapshot
        .into_iter()
        .map(|id| (id.to_string(), pin.content.storage))
        .chain(
            pin.evidence
                .iter()
                .map(|r| (r.snapshot.to_string(), r.storage)),
        )
}

/// Options for explicit claim pinning.
#[derive(Debug, Clone, Default)]
pub struct PinOptions {
    /// Ids or paths, each optionally followed by `#<claim id>`. Required.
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

/// One pinned claim, as reported.
#[derive(Debug, Clone, Serialize)]
pub struct PinnedClaim {
    /// Claim id.
    pub claim: String,
    /// Subject snapshot pinned.
    pub subject: String,
    /// Hash of the claimed range.
    pub fragment: String,
    /// Reference versions pinned.
    pub evidence: Vec<PinnedVersion>,
}

/// A claim that could not be pinned.
#[derive(Debug, Clone, Serialize)]
pub struct PinFailure {
    /// Claim id (`None`: the whole pair).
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
    /// Claims pinned (or, in a dry run or when anything failed, that would be pinned).
    pub pinned: Vec<PinnedClaim>,
    /// Claims that could not be pinned.
    pub failed: Vec<PinFailure>,
}

/// Result of [`pin`].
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
    /// Whether any claim could not be pinned.
    pub fn has_failures(&self) -> bool {
        self.pairs.iter().any(|p| !p.failed.is_empty())
    }
}

/// A target split into the pair part and an optional claim.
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
        Some((pair, claim)) if !claim.is_empty() => (pair, Some(claim)),
        _ => (target, None),
    }
}

struct Planned<'a> {
    pair: &'a Pair,
    /// The evidence file text the pins are computed from.
    text: String,
    /// The captured subject of an editable pair.
    captured: Option<evidence_ledger::objects::ObjectId>,
    subject: Version,
    schema_signature: Option<serde_json::Value>,
    publish_plain: bool,
    pins: BTreeMap<String, PinRecord>,
}

/// Pins the selected claims against the versions resolved now. All selected claims are
/// recorded together or not at all.
pub(crate) fn pin(
    layout: &Layout,
    cwd: &Path,
    now: Timestamp,
    opts: &PinOptions,
    work: &mut crate::distributed::Worktree,
) -> Result<PinReport> {
    if opts.targets.is_empty() {
        return Err(Error::Usage(
            "`--pin` needs targets: `<path or id>` or `<path or id>#<claim>`".into(),
        ));
    }
    let ws = Workspace::load(layout)?;
    let resolver = Resolver::for_inspection(&ws);
    let by = opts
        .by
        .clone()
        .or_else(|| layout.config().config.user.name.clone());

    // Pair -> selected claims (None: all).
    let mut selection: Vec<(&Pair, Option<Vec<String>>)> = Vec::new();
    for target in &opts.targets {
        let (pair_part, claim) = split_target(&ws, layout, cwd, target);
        let pairs = ws.select(layout, cwd, &[pair_part.to_owned()])?;
        for pair in pairs {
            if let Some(c) = claim
                && pair.file.claim(c).is_none()
            {
                return Err(Error::NotFound(format!("{}#{c}", pair.id)));
            }
            match selection.iter_mut().find(|(p, _)| p.id == pair.id) {
                Some((_, sel)) => match (sel.as_mut(), claim) {
                    (Some(list), Some(c)) => list.push(c.to_owned()),
                    (_, None) => *sel = None,
                    (None, Some(_)) => {}
                },
                None => selection.push((pair, claim.map(|c| vec![c.to_owned()]))),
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
        let text =
            std::fs::read_to_string(&pair.evid_path).map_err(|e| Error::io(&pair.evid_path, e))?;
        let claims: Vec<_> = pair
            .file
            .all_claims()
            .into_iter()
            .map(|(claim, _)| claim)
            .filter(|claim| only.as_ref().is_none_or(|ids| ids.contains(&claim.id)))
            .collect();
        let subject = match subject_for_pin(&resolver, pair, !claims.is_empty()) {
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
        let (mut version, body, schema_signature) = subject;
        let mut references = BTreeMap::new();
        for reference in claims.iter().flat_map(|claim| &claim.evidence) {
            if reference.id() != pair.id || reference.is_fixed() {
                references
                    .entry((reference.id(), reference.version()))
                    .or_insert_with(|| resolver.version_of(reference));
            }
        }
        let mut deps = storage_policy::subject_dependencies(pair, None, &mut |r| match references
            .get(&(r.id(), r.version()))
        {
            Some(version) => version.as_ref().ok().and_then(Version::storage),
            None => storage_policy::reference_storage(&resolver, r),
        });
        for ((id, _), version) in &references {
            deps.add(id, version.as_ref().ok().and_then(Version::storage));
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
            if r.id() == pair.id && !r.is_fixed() {
                return Ok(version.clone());
            }
            references
                .get(&(r.id(), r.version()))
                .cloned()
                .ok_or_else(|| ResolveError::UnknownEvidence(r.id().to_owned()))?
                .and_then(keep)
        };
        let source = PinSource {
            at: now,
            by: by.as_deref(),
            run: None,
        };
        let mut pins = BTreeMap::new();
        for claim in claims {
            match build(&resolver, claim, &version, &body, &version_of, &source) {
                Ok(record) => {
                    out.pinned.push(PinnedClaim {
                        claim: claim.id.clone(),
                        subject: record
                            .content
                            .snapshot
                            .map(|s| s.to_string())
                            .unwrap_or_default(),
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
                    });
                    pins.insert(claim.id.clone(), record);
                }
                Err(reasons) => out.failed.push(PinFailure {
                    claim: Some(claim.id.clone()),
                    reasons,
                }),
            }
        }
        report.pairs.push(out);
        planned.push(Planned {
            pair,
            text,
            captured,
            subject: version,
            schema_signature,
            publish_plain,
            pins,
        });
    }
    if opts.dry_run || report.has_failures() {
        return Ok(report);
    }
    commit(work, layout, &resolver, &planned, by.as_deref(), now)?;
    report.recorded = true;
    Ok(report)
}

/// The subject version claims are pinned against: the captured file of an editable subject,
/// the adopted version of a produced one, which must be what the working file holds.
fn subject_for_pin(
    resolver: &Resolver<'_>,
    pair: &Pair,
    read_text: bool,
) -> std::result::Result<(Version, String, Option<serde_json::Value>), String> {
    if pair
        .file
        .state
        .as_ref()
        .is_some_and(|state| state.pins_locked)
    {
        return Err(
            "the existing shared pins are encrypted; open them before pinning again".into(),
        );
    }
    if pair.file.content_mode() == ContentMode::Produced {
        let adopted = pair
            .file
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
                     production result and cannot be pinned (restore it with `evidence update {}`)",
                    pair.subject_rel,
                    adopted.short(),
                    pair.id
                ));
            }
            Some(_) => {}
        }
    }
    let version = match pair.file.content_mode() {
        ContentMode::Produced => resolver.current(pair),
        ContentMode::Editable => capture(
            &pair.subject_path,
            &pair.subject_rel,
            SnapshotStorage::Encrypted,
        ),
    }
    .map_err(|e| e.to_string())?;
    let schema = crate::subject_schema::prepare(pair).map_err(|problem| problem.message)?;
    let text = if read_text || schema.is_some() {
        resolver.text(&version, None).map_err(|e| e.to_string())?
    } else {
        String::new()
    };
    let signature = if let Some(schema) = schema {
        if ObjectId::of(text.as_bytes()) != version.snapshot() {
            return Err(format!(
                "{} changed while preparing to pin",
                pair.subject_rel
            ));
        }
        let problems = schema.check_text(&text);
        if !problems.is_empty() {
            return Err(format!(
                "subject does not match its schema: {}",
                problems.join("; ")
            ));
        }
        Some(schema.signature)
    } else {
        None
    };
    Ok((version, text, signature))
}

/// Records the planned pins of every pair together, refusing on any conflict.
fn commit(
    work: &mut crate::distributed::Worktree,
    layout: &Layout,
    resolver: &Resolver<'_>,
    planned: &[Planned<'_>],
    by: Option<&str>,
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
    let mut events = Vec::new();
    let mut transitions = Vec::new();
    for p in planned {
        let current = std::fs::read_to_string(&p.pair.evid_path)
            .map_err(|e| Error::io(&p.pair.evid_path, e))?;
        let subject_moved = p
            .captured
            .is_some_and(|c| disk_snapshot(&p.pair.subject_path) != Some(c));
        if current != p.text || subject_moved {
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
        if let Some(signature) = &p.schema_signature
            && !crate::subject_schema::prepare(p.pair)
                .is_ok_and(|schema| schema.is_some_and(|schema| schema.signature == *signature))
        {
            tx.abort();
            return Err(Error::Conflict(format!(
                "{}: subject schema changed while pinning; nothing was recorded",
                p.pair.evid_rel
            )));
        }
        if !p.publish_plain && resolver.keep(&p.subject)?.object() != p.subject.object() {
            tx.abort();
            return Err(Error::Conflict(format!(
                "{} changed while pinning; nothing was recorded",
                p.pair.subject_rel
            )));
        }
        let version = Some((p.subject.object(), p.subject.storage()));
        let previous = lock.shared(&p.text)?;
        let plain = published.get(&p.pair.id).copied();
        let mut state = lock
            .state(layout, &p.text)
            .and_then(crate::protection::writable)
            .map_err(|e| Error::Invalid(format!("{}: {e}", p.pair.evid_rel)))?;
        for (id, record) in &p.pins {
            state.pins.insert(id.clone(), record.clone());
        }
        if p.captured.is_some() {
            state.shared_baseline = None;
        }
        let replay = if plain.is_some() {
            None
        } else {
            let prior = p
                .pins
                .is_empty()
                .then_some(previous.replay.as_ref())
                .flatten()
                .map(|replay| (replay, &state));
            crate::replay::publish(layout, resolver, p.pair, &state, version, prior)?
                .or_else(|| p.pins.is_empty().then_some(previous.replay).flatten())
        };
        let shared = crate::protection::SharedSnapshots {
            replay,
            plain,
            acquisition: previous.acquisition,
        };
        lock.stage_state(layout, &mut tx, &p.text, &state, shared)?;
        transitions.push(work.stage_subject(
            p.pair,
            &p.text,
            Some(p.subject.snapshot()),
            Some(p.subject.object()),
            lock.entry(&crate::adoption::identity(&p.text)?),
            crate::distributed::RecordKind::Pin,
            None,
            now,
            &mut tx,
        )?);
        if p.pins.is_empty() {
            continue;
        }
        let mut event = Event::new(now, "pin", "pinned");
        event.by = by.map(str::to_owned);
        event.claims = p.pins.keys().cloned().collect();
        event.pins = p.pins.iter().map(|(id, r)| PinEvent::of(id, r)).collect();
        event.versions = p.pins.values().flat_map(recorded_versions).collect();
        events.push((p.pair.id.clone(), event));
    }
    for (id, event) in events {
        history::stage(layout, &mut tx, &id, &event)?;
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
    let text =
        std::fs::read_to_string(&pair.evid_path).map_err(|e| Error::io(&pair.evid_path, e))?;
    let (version, body, schema_signature) =
        subject_for_pin(&resolver, pair, true).map_err(Error::Invalid)?;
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
        resolver.version_of(r).and_then(|v| {
            resolver
                .keep(&v)
                .map_err(|e| ResolveError::Unreadable(e.to_string()))
        })
    };
    let mut pins = BTreeMap::new();
    for (claim, _) in pair.file.all_claims() {
        let record = build(&resolver, claim, &stored, &body, &version_of, &source)
            .map_err(|e| Error::Invalid(e.join("; ")))?;
        pins.insert(claim.id.clone(), record);
    }
    between();
    commit(
        &mut crate::distributed::Worktree::open(layout)?,
        layout,
        &resolver,
        &[Planned {
            pair,
            text,
            captured,
            subject: stored,
            schema_signature,
            publish_plain: false,
            pins,
        }],
        None,
        Timestamp::now(),
    )
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;

    #[test]
    fn a_definition_changed_after_reading_is_a_conflict() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::open(&Layout::create(dir.path()).unwrap())
            .unwrap()
            .writable()
            .unwrap();
        let root = layout.root().to_path_buf();
        std::fs::write(root.join("req.md"), "# R\n\nR1\n").unwrap();
        std::fs::write(root.join("req.md.evid"), "version = 2\nid = \"req\"\n").unwrap();
        std::fs::write(root.join("d.md"), "# D\n\nD1\n").unwrap();
        let evid = root.join("d.md.evid");
        std::fs::write(
            &evid,
            "version = 2\nid = \"d\"\n[[claims]]\nid = \"c\"\nselect = { lines = \"3\" }\nevidence = [\"req\"]\n",
        )
        .unwrap();
        let before = std::fs::read_to_string(&evid).unwrap();
        let err = plan_then(&layout, "d", || {
            std::fs::write(&evid, before.replace("lines = \"3\"", "lines = \"1\"")).unwrap();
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
        let state = crate::protection::state_in(&layout, "d", &stored).unwrap();
        assert!(state.pins.contains_key("c"));
    }
}
