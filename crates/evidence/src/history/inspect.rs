use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Read;
use std::path::Path;

use evidence_ledger::objects::ObjectId;
use serde::Serialize;

use super::merge;
use super::record::{self, Record, RecordKind};
use super::worktree::{self, Worktree};
use crate::adoption::{Pins, SharedContent};
use crate::format::{self, document};
use crate::layout::Layout;
use crate::state::PublicSnapshot;
use crate::{Error, Result};
use evidence_ledger::{SharedObjects, Visibility};

/// An entry in a single file's causal history.
#[derive(Debug, Clone, Serialize)]
pub struct LogEntry {
    /// Content address of the record.
    pub version: ObjectId,
    /// The immutable record.
    pub record: Record,
    /// Parts changed since the record's ancestor or first parent.
    pub changes: Vec<String>,
}

/// Changes between two revisions or between a revision and the worktree.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Difference {
    /// Changed parts, with TOML keys and changed pin IDs where available.
    pub changes: Vec<String>,
    /// TOML key changes with before and after values.
    pub definition: Vec<String>,
    /// Subject difference or the reason the subject could not be read.
    pub subject: Option<String>,
    /// Evidence claims whose selected ranges were affected.
    pub claims: Vec<String>,
}

pub(crate) fn log(
    layout: &Layout,
    id: &str,
    branch: Option<&str>,
    all: bool,
) -> Result<Vec<LogEntry>> {
    let work = Worktree::open_history(layout, Some(id))?;
    let history = work.log(id, branch, all)?;
    Ok(history
        .into_iter()
        .map(|version| {
            let record = work.records[&version].clone();
            let old = record
                .ancestor
                .or_else(|| record.parents.first().copied())
                .map(|hash| &work.records[&hash]);
            let changes = if record.kind == RecordKind::Conflict {
                record.conflicts.clone()
            } else {
                parts(old, Some(&record)).changes
            };
            LogEntry {
                version,
                record,
                changes,
            }
        })
        .collect())
}

pub(crate) fn diff(
    layout: &Layout,
    ws: &crate::workspace::Workspace,
    left: &str,
    right: Option<&str>,
) -> Result<Difference> {
    let (target, first, path) = spec(left);
    let id = ws.history_id(target);
    let wt = Worktree::open_history(layout, Some(id))?;
    let ancestor = first.map_or_else(|| wt.default_version(id), |v| wt.version(id, v))?;
    let a = &wt.records[&ancestor];
    if let Some(right) = right {
        let (other, version, other_path) = spec(right);
        if ws.history_id(other) != id || other_path != path {
            return Err(Error::Usage(
                "compare two versions of the same evidence ID and path".into(),
            ));
        }
        let next = version.map_or_else(|| wt.default_version(id), |v| wt.version(id, v))?;
        return compare(&wt, Some(a), &wt.records[&next], path, false);
    }
    if a.kind == RecordKind::Conflict {
        let mut result = Difference::default();
        for parent in &a.parents {
            let side = compare(
                &wt,
                a.ancestor.map(|id| &wt.records[&id]),
                &wt.records[parent],
                path,
                false,
            )?;
            result.changes.extend(side.changes);
            result.definition.push(format!("side {}", parent.short()));
            result.definition.extend(side.definition);
            if let Some(subject) = side.subject {
                let _ = writeln!(
                    result.subject.get_or_insert_with(String::new),
                    "side {}\n{subject}",
                    parent.short()
                );
            }
            result.claims.extend(side.claims);
        }
        return Ok(result);
    }
    if first.is_some() {
        let latest = wt.default_version(id)?;
        return compare(&wt, Some(a), &wt.records[&latest], path, false);
    }
    let mut local = a.clone();
    let def = layout.root().join(&a.path);
    local.definition = if a.derivation.is_some() {
        if let Some(member) = ws.get(id) {
            local.path.clone_from(&member.evid_rel);
            local.derivation = member.derivation().cloned();
            member.definition_text()?
        } else {
            local.deleted = true;
            String::new()
        }
    } else if def.is_file() {
        let text = std::fs::read_to_string(&def).map_err(|error| Error::io(&def, error))?;
        toml::from_str::<toml::Table>(&text)
            .map_err(|error| Error::Invalid(format!("{}: {error}", def.display())))?;
        text
    } else {
        local.deleted = true;
        String::new()
    };
    compare(&wt, Some(a), &local, path, true)
}

fn spec(text: &str) -> (&str, Option<&str>, Option<&str>) {
    let (text, version) = text
        .rsplit_once('@')
        .filter(|(left, version)| {
            !left.contains(':') || {
                let digest = version.strip_prefix("sha256:").unwrap_or(version);
                !digest.is_empty() && digest.bytes().all(|b| b.is_ascii_hexdigit())
            }
        })
        .map_or((text, None), |(id, version)| (id, Some(version)));
    let (id, path) = text
        .split_once(':')
        .map_or((text, None), |(id, path)| (id, Some(path)));
    (id, version, path)
}

fn parts(old: Option<&Record>, new: Option<&Record>) -> Difference {
    let mut result = Difference::default();
    let toml = |entry: Option<&Record>| {
        entry
            .filter(|r| !r.deleted)
            .and_then(|r| document::definition_in(&r.definition))
            .map(toml::Value::Table)
    };
    fields("", toml(old).as_ref(), toml(new).as_ref(), &mut result);
    if old.and_then(|r| r.derivation.as_ref()) != new.and_then(|r| r.derivation.as_ref()) {
        result.changes.push("derivation".into());
    }
    let identity = |s: PublicSnapshot| (s.object, s.directory);
    if old.map(|r| {
        (
            r.adoption.public_snapshot().map(identity),
            r.adoption.confidential(),
        )
    }) != new.map(|r| {
        (
            r.adoption.public_snapshot().map(identity),
            r.adoption.confidential(),
        )
    }) && old
        .into_iter()
        .chain(new)
        .any(|r| r.adoption.has_snapshot())
    {
        result.changes.push("subject".into());
    }
    let pins = |record: Option<&Record>| {
        if let Some(Pins::Plain { claims }) = record.and_then(|r| r.adoption.pins.as_ref()) {
            Some(claims.clone())
        } else {
            None
        }
    };
    let (a, b) = (pins(old).unwrap_or_default(), pins(new).unwrap_or_default());
    for id in a.keys().chain(b.keys()).collect::<BTreeSet<_>>() {
        if a.get(id) != b.get(id) {
            result.changes.push(format!("pin:{id}"));
        }
    }
    if old.and_then(|r| r.adoption.pins.as_ref()) != new.and_then(|r| r.adoption.pins.as_ref())
        && !old
            .into_iter()
            .chain(new)
            .all(|r| !matches!(r.adoption.pins, Some(Pins::Encrypted { .. })))
    {
        result.changes.push("pins (encrypted)".into());
    }
    if old.and_then(|r| r.adoption.located()) != new.and_then(|r| r.adoption.located()) {
        result.changes.push("locator".into());
    }
    result
}

fn fields(
    path: &str,
    old: Option<&toml::Value>,
    new: Option<&toml::Value>,
    result: &mut Difference,
) {
    if old == new {
        return;
    }
    let tables = |value: Option<&toml::Value>| match value {
        Some(toml::Value::Table(table)) => Some(table.clone()),
        None => Some(toml::Table::new()),
        Some(_) => None,
    };
    if let (Some(old), Some(new)) = (tables(old), tables(new))
        && !(old.is_empty() && new.is_empty())
    {
        for key in old.keys().chain(new.keys()).collect::<BTreeSet<_>>() {
            let key_path = if path.is_empty() {
                key.clone()
            } else {
                format!("{path}.{key}")
            };
            fields(&key_path, old.get(key), new.get(key), result);
        }
        return;
    }
    if path == "evidence" {
        let named = |value: Option<&toml::Value>| -> Option<BTreeMap<String, toml::Value>> {
            let mut named = BTreeMap::new();
            match value {
                None => {}
                Some(toml::Value::Array(items)) => {
                    for element in items {
                        let name = merge::name(path, element)?;
                        if named.insert(name, element.clone()).is_some() {
                            return None;
                        }
                    }
                }
                Some(v @ toml::Value::Table(_)) => {
                    let name = merge::name(path, v)?;
                    named.insert(name, v.clone());
                }
                Some(_) => return None,
            }
            Some(named)
        };
        if let (Some(old), Some(new)) = (named(old), named(new)) {
            for key in old.keys().chain(new.keys()).collect::<BTreeSet<_>>() {
                fields(&format!("{path}.{key}"), old.get(key), new.get(key), result);
            }
            return;
        }
    }
    let prefix = match (old, new) {
        (None, _) => '+',
        (_, None) => '-',
        _ => '~',
    };
    let key = format!("{prefix}{path}");
    result.changes.push(key.clone());
    result.definition.push(key);
    for (prefix, value) in [('-', old), ('+', new)] {
        if let Some(value) = value {
            result.definition.push(format!("    {prefix} {value}"));
        }
    }
}

const TEXT_LIMIT: u64 = 512 * 1024;

pub(super) fn plain_text(objects: &SharedObjects, plain: PublicSnapshot) -> Result<Option<String>> {
    if plain.directory {
        return Ok(None);
    }
    let reader = objects.open(Visibility::Public, &plain.object)?;
    let size = reader.size();
    read_text(reader, size)
}

fn read_text(mut reader: impl Read, size: u64) -> Result<Option<String>> {
    if size > TEXT_LIMIT {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .map_err(|e| Error::io("shared subject", e))?;
    Ok(String::from_utf8(bytes).ok().filter(|s| !s.contains('\0')))
}

#[derive(Debug, PartialEq, Eq)]
enum Body {
    Absent,
    Locked,
    Text(String),
    Binary(ObjectId, u64),
    Directory(BTreeMap<String, Option<ObjectId>>),
}

fn plain_body(objects: &SharedObjects, plain: PublicSnapshot, path: Option<&str>) -> Result<Body> {
    if !objects.contains(Visibility::Public, &plain.object) {
        return Ok(Body::Locked);
    }
    let object = match (plain.directory, path) {
        (true, None) => {
            return Ok(Body::Directory(
                objects
                    .entries(plain.object)?
                    .into_iter()
                    .map(|(path, (kind, id))| {
                        if kind == evidence_ledger::objects::EntryKind::Tree {
                            (format!("{path}/"), None)
                        } else {
                            (path, Some(id))
                        }
                    })
                    .collect(),
            ));
        }
        (true, Some(path)) => {
            let Some(object) = objects.resolve_file(plain.object, path)? else {
                return Ok(Body::Absent);
            };
            if !objects.contains(Visibility::Public, &object) {
                return Ok(Body::Locked);
            }
            object
        }
        (false, None) => plain.object,
        (false, Some(_)) => return Ok(Body::Absent),
    };
    let reader = objects.open(Visibility::Public, &object)?;
    let (digest, size) = (reader.digest(), reader.size());
    Ok(read_text(reader, size)?.map_or(Body::Binary(digest, size), Body::Text))
}

fn working_body(path: &Path) -> Result<Body> {
    let metadata = match std::fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Body::Absent),
        Err(e) => return Err(Error::io(path, e)),
    };
    if metadata.is_symlink() {
        return Ok(Body::Locked);
    }
    if metadata.is_file() {
        if metadata.len() <= TEXT_LIMIT
            && let Some(bytes) =
                record::read(path, usize::try_from(TEXT_LIMIT).unwrap_or(usize::MAX))?
            && let Ok(text) = String::from_utf8(bytes)
            && !text.contains('\0')
        {
            return Ok(Body::Text(text));
        }
        return Ok(Body::Binary(
            evidence_ledger::objects::hash_path(path)?,
            metadata.len(),
        ));
    }
    let mut files = BTreeMap::new();
    let mut queue = vec![(path.to_path_buf(), String::new())];
    while let Some((directory, prefix)) = queue.pop() {
        for entry in std::fs::read_dir(&directory).map_err(|error| Error::io(&directory, error))? {
            let entry = entry.map_err(|error| Error::io(&directory, error))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let ty = entry
                .file_type()
                .map_err(|error| Error::io(entry.path(), error))?;
            if ty.is_dir() && crate::snapshot::snapshot_filter(Path::new(&name)) {
                let path = format!("{prefix}{name}/");
                files.insert(path.clone(), None);
                queue.push((entry.path(), path));
            } else if ty.is_file() && crate::snapshot::snapshot_filter(Path::new(&name)) {
                files.insert(
                    format!("{prefix}{name}"),
                    Some(evidence_ledger::objects::hash_path(&entry.path())?),
                );
            }
        }
    }
    Ok(Body::Directory(files))
}

fn compare(
    wt: &Worktree<'_>,
    a: Option<&Record>,
    b: &Record,
    path: Option<&str>,
    working: bool,
) -> Result<Difference> {
    if path.is_some_and(|p| !record::portable_path(p)) {
        return Err(Error::Usage("invalid path inside subject".into()));
    }
    let mut result = parts(a, Some(b));
    if path.is_some() {
        result.changes.retain(|field| field != "subject");
    }
    let objects = wt.store.object_store();
    let read = |record: Option<&Record>| {
        let Some(record) = record.filter(|record| !record.deleted) else {
            return Ok(Body::Absent);
        };
        match &record.adoption.content {
            Some(SharedContent::Public { snapshot, .. }) => plain_body(&objects, *snapshot, path),
            Some(SharedContent::Confidential(replay)) => {
                let ws = crate::workspace::Workspace::load(wt.layout)?;
                // Decode into an isolated system tempdir so diff never writes to `.evidence/`.
                let scratch = tempfile::tempdir().map_err(|e| Error::io("diff scratch", e))?;
                let scratch_store =
                    evidence_ledger::objects::Store::at(scratch.path().join("store"));
                let Some(id) = crate::replay::open_snapshot_readonly(
                    wt.layout,
                    &ws,
                    &scratch_store,
                    scratch.path(),
                    &record.id,
                    replay,
                )?
                else {
                    return Ok(Body::Locked);
                };
                let subject = scratch.path().join("subject");
                scratch_store.materialize(&id, &subject)?;
                working_body(&path.map_or(subject.clone(), |p| subject.join(p)))
            }
            Some(SharedContent::Located(_)) | None if record.local_only.is_some() => {
                Ok(Body::Locked)
            }
            Some(SharedContent::Located(_)) | None => Ok(Body::Absent),
        }
    };
    let from = read(a)?;
    let to = if working {
        let subject = worktree::subject_path(wt.layout.root(), b)?;
        let subject = path.map_or(subject.clone(), |p| subject.join(p));
        if !crate::replay::safe_subject(wt.layout.root(), &subject) {
            return Err(Error::Invalid(format!("unsafe path {}", subject.display())));
        }
        working_body(&subject)?
    } else {
        read(Some(b))?
    };
    if from == Body::Locked || to == Body::Locked {
        result.subject = Some("Subject version is unreadable in this worktree.".into());
    } else if from != to {
        if !result.changes.iter().any(|field| field == "subject") {
            result.changes.push("subject".into());
        }
        let subject = worktree::subject_path(wt.layout.root(), b)?;
        let label = path.map_or(subject.clone(), |p| subject.join(p));
        let label = wt.layout.relative(&label);
        result.subject = Some(match (&from, &to) {
            (Body::Text(old), Body::Text(new)) => {
                result.claims = claim_changes(b, old, new);
                unified(old, new, &label)
            }
            (Body::Directory(a), Body::Directory(b)) => a
                .keys()
                .chain(b.keys())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .filter_map(|key| {
                    let mark = match (a.get(key), b.get(key)) {
                        (Some(a), Some(b)) if a != b => "~",
                        (None, Some(_)) => "+",
                        (Some(_), None) => "-",
                        _ => return None,
                    };
                    Some(format!("{mark} {key}"))
                })
                .collect::<Vec<_>>()
                .join("\n"),
            (Body::Absent, Body::Text(new)) => unified("", new, &label),
            (Body::Text(old), Body::Absent) => unified(old, "", &label),
            (Body::Binary(_, before), Body::Binary(_, after)) => {
                format!("Binary subject changed ({before} to {after} bytes).")
            }
            _ => "Subject changed.".into(),
        });
    }
    Ok(result)
}

fn claim_changes(record: &Record, old: &str, new: &str) -> Vec<String> {
    let parsed = format::parse(&record.definition, Path::new(&record.path));
    parsed
        .file
        .iter()
        .flat_map(format::EvidenceFile::citations)
        .filter_map(|entry| {
            let key = entry.key();
            match &entry.at {
                Some(selector) => {
                    let a = selector
                        .resolve_with_content(old)
                        .ok()
                        .map(|(_, text)| text);
                    let b = selector
                        .resolve_with_content(new)
                        .ok()
                        .map(|(_, text)| text);
                    if a.is_some() && b.is_none() {
                        return Some(format!("{key} selection no longer resolves"));
                    }
                    if a != b {
                        return Some(format!("{key} selection changed"));
                    }
                    None
                }
                None => (old != new).then(|| format!("{key} selection changed")),
            }
        })
        .collect()
}

fn unified(old: &str, new: &str, path: &str) -> String {
    let old_lines: Vec<_> = old.split_inclusive('\n').collect();
    let new_lines: Vec<_> = new.split_inclusive('\n').collect();
    let Some(changes) = merge::edits(&old_lines, &new_lines) else {
        return format!(
            "Text subject changed ({} to {} lines).",
            old_lines.len(),
            new_lines.len()
        );
    };
    let mut output = format!("--- a/{path}\n+++ b/{path}\n");
    let mut added_before = 0;
    let mut removed_before = 0;
    for (start, end, new) in changes {
        let added = new.split_inclusive('\n').count();
        let removed = end - start;
        let old_start = start + usize::from(removed > 0);
        let new_start = start - removed_before + added_before + usize::from(added > 0);
        let _ = writeln!(output, "@@ -{old_start},{removed} +{new_start},{added} @@");
        for (prefix, line) in old_lines[start..end]
            .iter()
            .map(|line| ('-', *line))
            .chain(new.split_inclusive('\n').map(|line| ('+', line)))
        {
            output.push(prefix);
            output.push_str(line);
            if !line.ends_with('\n') {
                output.push_str("\n\\ No newline at end of file\n");
            }
        }
        added_before += added;
        removed_before += removed;
    }
    output
}

/// Result of checking and collecting the local object store.
#[derive(Debug, Clone, Serialize)]
pub struct GcReport {
    /// Number of records and objects verified.
    pub checked: usize,
    /// Corrupt object IDs.
    pub corrupt: Vec<String>,
    /// Number of unreferenced snapshots removed from the local CAS.
    pub removed: usize,
}

pub(crate) fn gc(layout: &Layout) -> Result<GcReport> {
    let _lock = layout.lock()?;
    layout.journal().recover()?;
    let work = Worktree::open_history(layout, None)?;
    check(layout, &work)
}

fn check(layout: &Layout, work: &Worktree<'_>) -> Result<GcReport> {
    let result = verify_with(layout, work)?;
    let removed = if result.corrupt.is_empty() && !worktree::bare(layout.root()) {
        crate::store::prune_locked(layout, false, work.local_snapshots(false)?)?
            .removed
            .len()
    } else {
        0
    };
    let result = GcReport {
        checked: result.checked,
        corrupt: result.corrupt,
        removed,
    };
    let path = layout.gc_report_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| Error::io(parent, error))?;
    }
    document::atomic_write(
        &path,
        &serde_json::to_vec(&result.corrupt).map_err(record::invalid_json)?,
    )?;
    Ok(result)
}

pub(crate) fn verify(layout: &Layout) -> Result<crate::StoreCheck> {
    verify_with(layout, &Worktree::open(layout)?)
}

fn verify_with(layout: &Layout, work: &Worktree<'_>) -> Result<crate::StoreCheck> {
    let mut report = layout.store()?.verify()?;
    let ledger = work.store.verify_records()?;
    let objects = work.store.object_store();
    let shared = objects.verify()?;
    report.checked += shared.checked + ledger.len();
    report.corrupt.extend(shared.corrupt);
    for manifest in ledger.branches().values() {
        for (id, hash) in &manifest.seed {
            if ledger.get(hash).is_none_or(|r| r.id != *id) {
                report.corrupt.push(*hash);
            }
        }
    }
    let plain = crate::plain::verify(
        layout,
        ledger.values().filter_map(|r| r.adoption.public_snapshot()),
    )?;
    report.checked += plain.checked;
    report.corrupt.extend(plain.corrupt);
    for record in ledger.values() {
        for root in evidence_ledger::Record::objects(record) {
            let (domain, id) = root.manifest();
            if !objects.contains(domain, &id) {
                report.corrupt.push(id);
            }
        }
    }
    for line in std::iter::once(super::record::MAIN.to_owned())
        .chain(ledger.branches().keys().map(ToString::to_string))
    {
        for (id, hash) in work.store.accepted_heads(&line)? {
            if ledger.get(&hash).is_none_or(|r| r.id != id) {
                report.corrupt.push(hash);
            }
        }
    }
    report.corrupt.sort();
    report.corrupt.dedup();
    Ok(crate::StoreCheck {
        checked: report.checked,
        corrupt: report.corrupt.iter().map(ToString::to_string).collect(),
    })
}

pub(super) const AUTO_GC_RECORD_THRESHOLD: i64 = 1024;

pub(super) fn auto_gc(layout: &Layout, branch: Option<&str>) -> Result<()> {
    auto_gc_with_threshold(layout, branch, AUTO_GC_RECORD_THRESHOLD)
}

pub(super) fn auto_gc_with_threshold(
    layout: &Layout,
    branch: Option<&str>,
    threshold: i64,
) -> Result<()> {
    let last = layout.gc_report_path();
    if layout.ledger().indexed_count()? >= threshold
        && last
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|time| time.elapsed().ok())
            .is_none_or(|age| age.as_secs() > 86400)
    {
        let work = Worktree::open_history(layout, None)?;
        if branch.is_none_or(|b| b == work.branch()) {
            check(layout, &work)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[cfg(unix)]
    #[test]
    fn working_body_preserves_the_error_when_an_ancestor_is_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("notes.txt");
        std::fs::write(&file, "regular file").unwrap();
        let nested = file.join("child");
        assert!(matches!(
            working_body(&nested),
            Err(Error::Io { path, source })
                if path == nested && source.kind() == std::io::ErrorKind::NotADirectory
        ));
    }

    #[test]
    fn unified_diff_keeps_offsets_across_hunks_and_marks_missing_final_newlines() {
        let old =
            "intro\nfirst observation\ncross-check\nremoved observation\nunchanged footer\nend";
        let new = "intro\nrevised first\nextra line\ncross-check\nunchanged footer\nnew end";
        assert_eq!(
            unified(old, new, "notes.txt"),
            concat!(
                "--- a/notes.txt\n+++ b/notes.txt\n",
                "@@ -2,1 +2,2 @@\n-first observation\n+revised first\n+extra line\n",
                "@@ -4,1 +4,0 @@\n-removed observation\n",
                "@@ -6,1 +6,1 @@\n-end\n\\ No newline at end of file\n",
                "+new end\n\\ No newline at end of file\n",
            )
        );
        assert_eq!(
            unified("unchanged\n", "added\nunchanged\n", "notes.txt"),
            "--- a/notes.txt\n+++ b/notes.txt\n@@ -0,0 +1,1 @@\n+added\n"
        );
    }

    #[test]
    fn stored_subjects_at_the_text_limit_still_have_text_diffs() {
        let dir = tempfile::tempdir().unwrap();
        crate::Project::init(dir.path()).unwrap();
        let layout = Layout::open(dir.path()).unwrap();
        let objects = layout.shared_objects();
        let snapshot = |bytes: &[u8]| PublicSnapshot {
            object: objects.put(Visibility::Public, bytes).unwrap(),
            definition: ObjectId::of(b"version = 1\nid = 'notes'\n"),
            directory: false,
        };
        let mut bytes = vec![b'a'; 512 * 1024];

        let body = plain_body(&objects, snapshot(&bytes), None).unwrap();
        assert!(matches!(body, Body::Text(text) if text.as_bytes() == bytes.as_slice()));

        bytes.push(b'\n');
        assert_eq!(
            plain_body(&objects, snapshot(&bytes), None).unwrap(),
            Body::Binary(ObjectId::of(&bytes), bytes.len() as u64)
        );
    }
}
