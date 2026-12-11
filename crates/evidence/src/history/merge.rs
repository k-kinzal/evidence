use std::collections::{BTreeMap, BTreeSet};
use std::io::Read as _;
use std::path::Path;

use evidence_ledger::objects::ObjectId;
use evidence_ledger::{History, SharedObjects, Visibility};
use serde_json::json;
use toml::{Table, Value};
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table as EditTable};

use super::record::{Record, RecordKind};
use crate::adoption::{AcceptedSubject, Pins, SharedContent};
use crate::format::{self, document};
use crate::state::PublicSnapshot;
use crate::{Error, Result};

#[cfg(test)]
#[path = "tests/merge.rs"]
mod tests;

pub(super) fn combine(
    records: &History<Record>,
    mut parents: Vec<ObjectId>,
    line: &str,
    branch: &str,
    objects: &SharedObjects,
    preferred: Option<ObjectId>,
) -> Result<Record> {
    parents.sort_unstable();
    parents.dedup();
    let ancestor = records.common_ancestor(&parents);
    let old = ancestor.map(|hash| &records[&hash]);
    let sides: Vec<_> = parents.iter().map(|hash| &records[hash]).collect();
    let first = sides
        .first()
        .ok_or_else(|| Error::Invalid("merge requires versions".into()))?;
    let mut result = (*first).clone();
    result.parents = parents;
    result.clear_derived();
    result.kind = RecordKind::Merge;
    line.clone_into(&mut result.line);
    branch.clone_into(&mut result.branch);
    result.at = None;
    result.author = None;
    result.ancestor = ancestor;
    result.conflicts.clear();
    let c = &mut result.conflicts;
    result.deleted = choose(
        old.map(|r| &r.deleted),
        &sides.iter().map(|r| Some(r.deleted)).collect::<Vec<_>>(),
    )
    .unwrap_or_else(|()| {
        c.push("deleted".into());
        Some(first.deleted)
    })
    .unwrap_or(false);
    if sides.iter().any(|r| r.deleted)
        && sides.iter().any(|r| !r.deleted)
        && old.is_some_and(|old| {
            sides.iter().any(|r| {
                !r.deleted && (r.definition != old.definition || r.adoption != old.adoption)
            })
        })
    {
        c.push("deleted".into());
    }
    result.path = merge_value(
        "path",
        old.map(|r| &r.path),
        &sides.iter().map(|r| &r.path).collect::<Vec<_>>(),
        c,
    );
    result.derivation = merge_value(
        "derivation",
        old.map(|r| &r.derivation),
        &sides.iter().map(|r| &r.derivation).collect::<Vec<_>>(),
        c,
    );
    result.definition = definition(old, &sides, c)?;
    let parsed = format::parse(&result.definition, Path::new(&result.path));
    if parsed.has_errors() {
        c.push("definition".into());
        result.definition.clone_from(&first.definition);
    }
    result.dependencies = sides
        .iter()
        .flat_map(|r| r.dependencies.iter().cloned())
        .collect();
    // A change in the identified command method invalidates prior adopted results.
    let needs_run = parsed
        .file
        .as_ref()
        .and_then(method_digest)
        .is_some_and(|merged| {
            sides.iter().any(|side| {
                format::parse(&side.definition, Path::new(&side.path))
                    .file
                    .as_ref()
                    .and_then(method_digest)
                    != Some(merged)
            })
        });
    result.needs_run = needs_run;
    if needs_run {
        result.adoption = AcceptedSubject::default();
        result.local_only = None;
    } else {
        result.local_only = merge_value(
            "availability",
            old.map(|r| &r.local_only),
            &sides.iter().map(|r| &r.local_only).collect::<Vec<_>>(),
            c,
        );
        let preferred = preferred.and_then(|id| records.get(&id));
        result.adoption = merge_lock(old, &sides, &result.definition, objects, preferred, c)?;
    }
    if result.deleted {
        result.adoption = AcceptedSubject::default();
    }
    c.sort_unstable();
    c.dedup();
    if !c.is_empty() {
        result.kind = RecordKind::Conflict;
        // The candidate versions remain reachable through the parents. A conflict's
        // object references are only those of its accepted ancestor.
        result.adoption = old.map_or_else(AcceptedSubject::default, |r| r.adoption.clone());
        if old.is_some_and(|r| r.definition != result.definition)
            && matches!(result.adoption.content, Some(SharedContent::Located(_)))
        {
            result.adoption.content = None;
        }
        if parsed
            .file
            .as_ref()
            .and_then(format::EvidenceFile::subject_producer)
            .and_then(|(_, _, cmd)| cmd)
            .is_some_and(format::Command::has_reproduce)
        {
            if result.adoption.has_snapshot() {
                result.adoption.content = None;
            }
            if matches!(result.adoption.pins, Some(Pins::Plain { .. })) {
                result.adoption.pins = None;
            }
        }
    }
    if evidence_ledger::encode_record(&result).is_err() {
        result.definition.clone_from(&first.definition);
        result.path.clone_from(&first.path);
        result.adoption = AcceptedSubject::default();
        result.conflicts.push("definition".into());
        result.kind = RecordKind::Conflict;
    }
    Ok(result)
}

/// Pure structural digest of the automated subject-producing command (no disk access).
fn method_digest(file: &format::EvidenceFile) -> Option<ObjectId> {
    let (entry, cmd_name, cmd) = file.subject_producer()?;
    let cmd = cmd?;
    let verify = cmd.verify.as_ref().map(|v| {
        json!({
            "run": v.run,
            "stdin": v.stdin,
            "env": v.env,
            "cwd": v.cwd,
        })
    });
    let reproduce = cmd.reproduce.as_ref().map(|r| {
        json!({
            "locate": r.locate,
            "run": r.run,
            "stdout": r.stdout,
            "stdin": r.stdin,
            "env": r.env,
            "cwd": r.cwd,
        })
    });
    let value = json!({
        "name": cmd_name,
        "from": entry.from,
        "run": cmd.run,
        "stdout": cmd.stdout,
        "stdin": cmd.stdin,
        "env": cmd.env,
        "cwd": cmd.cwd,
        "verify": verify,
        "reproduce": reproduce,
        "schema": file.schema,
        "format": file.format,
        "visibility": file.visibility,
    });
    Some(ObjectId::of(value.to_string().as_bytes()))
}

fn choose<T: Clone + PartialEq>(
    ancestor: Option<&T>,
    sides: &[Option<T>],
) -> std::result::Result<Option<T>, ()> {
    let mut changes = sides.iter().filter(|side| side.as_ref() != ancestor);
    let Some(first) = changes.next() else {
        return Ok(ancestor.cloned());
    };
    changes
        .all(|next| next == first)
        .then(|| first.clone())
        .ok_or(())
}

fn merge_value<T: Clone + PartialEq>(
    path: &str,
    ancestor: Option<&T>,
    sides: &[&T],
    conflicts: &mut Vec<String>,
) -> T {
    let choices: Vec<_> = sides.iter().copied().map(Some).collect();
    if let Ok(Some(value)) = choose(ancestor.as_ref(), &choices) {
        value.clone()
    } else {
        conflicts.push(path.to_owned());
        sides[0].clone()
    }
}

fn definition(
    old: Option<&Record>,
    sides: &[&Record],
    conflicts: &mut Vec<String>,
) -> Result<String> {
    let texts: Vec<_> = sides.iter().map(|r| r.definition.as_str()).collect();
    if let Ok(Some(text)) = choose(
        old.map(|r| r.definition.as_str()).as_ref(),
        &texts.iter().copied().map(Some).collect::<Vec<_>>(),
    ) {
        return Ok(text.to_owned());
    }
    let parse = |text: &str| document::definition_in(text).map(Value::Table);
    let old = old.and_then(|r| parse(&r.definition));
    let sides: Vec<_> = texts.iter().map(|text| parse(text)).collect();
    let Some(Value::Table(table)) = merge_toml("", old.as_ref(), &sides, conflicts) else {
        return Err(Error::Invalid("invalid merged definition".into()));
    };
    let mut output: DocumentMut = texts[0]
        .parse()
        .map_err(|e: toml_edit::TomlError| Error::Invalid(e.to_string()))?;
    let canonical: DocumentMut = toml::to_string(&table)
        .map_err(|e| Error::Invalid(e.to_string()))?
        .parse()
        .map_err(|e: toml_edit::TomlError| Error::Invalid(e.to_string()))?;
    let documents = texts[1..]
        .iter()
        .map(|text| text.parse::<DocumentMut>())
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| Error::Invalid(e.to_string()))?;
    let donors: Vec<_> = documents.iter().map(DocumentMut::as_table).collect();
    overlay(output.as_table_mut(), canonical.as_table(), &donors);
    Ok(output.to_string())
}

fn merge_toml(
    path: &str,
    ancestor: Option<&Value>,
    sides: &[Option<Value>],
    conflicts: &mut Vec<String>,
) -> Option<Value> {
    if let Ok(value) = choose(ancestor, sides) {
        return value;
    }
    if sides.iter().all(|v| matches!(v, Some(Value::Table(_)))) {
        let tables: Vec<_> = sides
            .iter()
            .filter_map(|v| v.as_ref()?.as_table())
            .cloned()
            .collect();
        let table = merge_tables(path, ancestor.and_then(Value::as_table), &tables, conflicts);
        return Some(Value::Table(table));
    }
    if path == "evidence"
        && let Some(tables) = sides
            .iter()
            .map(|v| named(path, v.as_ref()))
            .collect::<Option<Vec<_>>>()
        && let Some(ancestor_table) = named(path, ancestor)
    {
        let merged = merge_tables(path, Some(&ancestor_table), &tables, conflicts);
        let mut order = Vec::new();
        let mut seen = BTreeSet::new();
        for name in std::iter::once(&ancestor_table)
            .chain(&tables)
            .flat_map(|table| table.keys())
        {
            if seen.insert(name) {
                order.push(name);
            }
        }
        let items: Vec<Value> = order
            .into_iter()
            .filter_map(|name| merged.get(name).cloned())
            .collect();
        if items.len() == 1
            && sides.iter().any(|s| matches!(s, Some(Value::Table(_))))
            && !sides.iter().any(|s| matches!(s, Some(Value::Array(_))))
        {
            return items.into_iter().next();
        }
        return Some(Value::Array(items));
    }
    conflicts.push(path.to_owned());
    sides.first().cloned().flatten()
}

fn merge_tables(
    path: &str,
    ancestor: Option<&Table>,
    sides: &[Table],
    conflicts: &mut Vec<String>,
) -> Table {
    let keys: BTreeSet<_> = ancestor
        .into_iter()
        .chain(sides)
        .flat_map(|table| table.keys())
        .collect();
    let mut output = Table::new();
    for key in keys {
        let key_path = if path.is_empty() {
            key.clone()
        } else {
            format!("{path}.{key}")
        };
        let old = ancestor.and_then(|table| table.get(key)).cloned();
        let values: Vec<_> = sides.iter().map(|table| table.get(key).cloned()).collect();
        if let Some(value) = merge_toml(&key_path, old.as_ref(), &values, conflicts) {
            output.insert(key.clone(), value);
        }
    }
    output
}

pub(super) fn name(path: &str, item: &Value) -> Option<String> {
    let get = |key| item.get(key).and_then(Value::as_str).map(str::to_owned);
    match path.rsplit('.').next()? {
        "evidence" => get("id")
            .or_else(|| get("by").map(|cmd| format!("by:{cmd}")))
            .or_else(|| {
                item.get("at").map(|at| match at {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                })
            })
            .or_else(|| Some("whole".into())),
        _ => None,
    }
}

fn named(path: &str, value: Option<&Value>) -> Option<Table> {
    let Some(value) = value else {
        return Some(Table::new());
    };
    let mut table = Table::new();
    match value {
        Value::Array(items) => {
            for item in items {
                if table.insert(name(path, item)?, item.clone()).is_some() {
                    return None;
                }
            }
            Some(table)
        }
        Value::Table(_) if path == "evidence" => {
            table.insert(name(path, value)?, value.clone());
            Some(table)
        }
        _ => None,
    }
}

fn overlay(current: &mut EditTable, canonical: &EditTable, donors: &[&EditTable]) {
    current.retain(|key, _| canonical.contains_key(key));
    for (key, replacement) in canonical {
        let sources: Vec<_> = donors
            .iter()
            .filter_map(|table| table.get_key_value(key))
            .collect();
        let parse = |item: &Item| document::definition_in(&format!("x = {item}"));
        let matching = sources
            .iter()
            .find(|(_, item)| parse(item).is_some() && parse(item) == parse(replacement));
        let Some(previous) = current.get_mut(key) else {
            if let Some((name, value)) = matching {
                current.insert_formatted(name, (*value).clone());
            } else {
                current.insert(key, replacement.clone());
            }
            continue;
        };
        match (previous, replacement) {
            (Item::Table(old), Item::Table(new)) => {
                let tables: Vec<_> = sources
                    .iter()
                    .filter_map(|(_, item)| item.as_table())
                    .collect();
                overlay(old, new, &tables);
            }
            (Item::ArrayOfTables(old), Item::ArrayOfTables(new)) if key == "evidence" => {
                let identity = |table: &EditTable| {
                    table
                        .get("id")
                        .and_then(Item::as_str)
                        .map(str::to_owned)
                        .or_else(|| {
                            table
                                .get("by")
                                .and_then(Item::as_str)
                                .map(|c| format!("by:{c}"))
                        })
                        .or_else(|| table.get("at").map(ToString::to_string))
                };
                let mut items = ArrayOfTables::new();
                for table in new {
                    let mut merged = old
                        .iter()
                        .find(|t| identity(t) == identity(table))
                        .cloned()
                        .unwrap_or_else(|| table.clone());
                    let tables: Vec<_> = sources
                        .iter()
                        .filter_map(|(_, item)| {
                            item.as_array_of_tables()?
                                .iter()
                                .find(|t| identity(t) == identity(table))
                        })
                        .collect();
                    overlay(&mut merged, table, &tables);
                    items.push(merged);
                }
                *old = items;
            }
            (previous, replacement) => {
                if parse(previous) != parse(replacement) || parse(previous).is_none() {
                    let new = matching.map_or(replacement, |(_, item)| *item).clone();
                    *previous = new;
                }
            }
        }
    }
}

fn merge_lock(
    old: Option<&Record>,
    sides: &[&Record],
    definition: &str,
    objects: &SharedObjects,
    preferred: Option<&Record>,
    conflicts: &mut Vec<String>,
) -> Result<AcceptedSubject> {
    let default = AcceptedSubject::default();
    let ancestor = old.map_or(&default, |r| &r.adoption);
    let subject = |lock: &AcceptedSubject| (lock.public_snapshot(), lock.confidential().cloned());
    let before = subject(ancestor);
    let versions: Vec<_> = sides.iter().map(|r| Some(subject(&r.adoption))).collect();
    let shared = if let Ok(Some(shared)) = choose(Some(&before), &versions) {
        shared
    } else if let Some(plain) =
        merge_plain(ancestor.public_snapshot(), sides, definition, objects)?
    {
        (Some(plain), None)
    } else if let Some(record) = preferred {
        subject(&record.adoption)
    } else {
        conflicts.push("subject".into());
        before
    };
    let located_sides: Vec<_> = sides
        .iter()
        .map(|r| r.adoption.located().cloned())
        .collect();
    let located = choose(ancestor.located(), &located_sides).unwrap_or_else(|()| {
        conflicts.push("locator".into());
        ancestor.located().cloned()
    });
    let pins: Vec<_> = sides.iter().map(|r| r.adoption.pins.clone()).collect();
    let pins = choose(ancestor.pins.as_ref(), &pins).unwrap_or_else(|()| {
        if let (Some(Pins::Plain { .. }) | None, true) = (
            ancestor.pins.as_ref(),
            pins.iter()
                .all(|pin| matches!(pin, Some(Pins::Plain { .. }) | None)),
        ) {
            let claims = |pin: &Option<Pins>| match pin {
                Some(Pins::Plain { claims }) => claims.clone(),
                _ => BTreeMap::new(),
            };
            let base = claims(&ancestor.pins);
            let sides: Vec<_> = pins.iter().map(claims).collect();
            let ids: BTreeSet<_> = base
                .keys()
                .chain(sides.iter().flat_map(BTreeMap::keys))
                .collect();
            let mut merged = BTreeMap::new();
            for id in ids {
                let values: Vec<_> = sides.iter().map(|side| side.get(id).cloned()).collect();
                let value = choose(base.get(id), &values).unwrap_or_else(|()| {
                    conflicts.push(format!("pins.{id}"));
                    base.get(id).cloned()
                });
                if let Some(value) = value {
                    merged.insert(id.clone(), value);
                }
            }
            return (!merged.is_empty()).then_some(Pins::Plain { claims: merged });
        }
        if let Some(record) = preferred {
            return record.adoption.pins.clone();
        }
        conflicts.push("pins".into());
        ancestor.pins.clone()
    });
    let runs: Vec<_> = sides
        .iter()
        .filter(|record| record.adoption.public_snapshot() == shared.0)
        .map(|record| record.adoption.public_run().cloned())
        .collect();
    let public_run = choose(
        ancestor
            .public_run()
            .filter(|_| ancestor.public_snapshot() == shared.0),
        &runs,
    )
    .unwrap_or_else(|()| {
        conflicts.push("command inputs".into());
        None
    });
    let content = if let Some(source) = located {
        Some(SharedContent::Located(source))
    } else if let Some(snapshot) = shared.0 {
        Some(SharedContent::Public {
            snapshot,
            run: public_run,
        })
    } else {
        shared.1.map(SharedContent::Confidential)
    };
    let modes: Vec<_> = sides.iter().map(|r| r.adoption.executable).collect();
    let executable = choose(ancestor.executable.as_ref(), &modes).unwrap_or_else(|()| {
        conflicts.push("executable".into());
        ancestor.executable
    });
    Ok(AcceptedSubject {
        content,
        pins,
        executable,
        ..Default::default()
    })
}

fn merge_plain(
    ancestor: Option<PublicSnapshot>,
    sides: &[&Record],
    definition: &str,
    objects: &SharedObjects,
) -> Result<Option<PublicSnapshot>> {
    const LIMIT: u64 = 256 * 1024;
    let read = |plain: PublicSnapshot| -> Option<String> {
        if plain.directory {
            return None;
        }
        let reader = objects.open(Visibility::Public, &plain.object).ok()?;
        if reader.size() > LIMIT {
            return None;
        }
        let mut body = String::new();
        if reader.take(LIMIT + 1).read_to_string(&mut body).is_err() || body.contains('\0') {
            return None;
        }
        Some(body)
    };
    let Some(file) = format::parse(definition, Path::new(&sides[0].path)).file else {
        return Ok(None);
    };
    if file.subject_producer().is_some() {
        return Ok(None);
    }
    let Some(ancestor) = ancestor.and_then(read) else {
        return Ok(None);
    };
    let Some(values) = sides
        .iter()
        .map(|r| read(r.adoption.public_snapshot()?))
        .collect::<Option<Vec<_>>>()
    else {
        return Ok(None);
    };
    let Some(body) = merge_lines(&ancestor, &values) else {
        return Ok(None);
    };
    let value = document::definition_in(definition)
        .ok_or_else(|| Error::Invalid("invalid definition".into()))?;
    let definition =
        ObjectId::of(&serde_json::to_vec(&value).map_err(super::record::invalid_json)?);
    let object = objects.put(Visibility::Public, body.as_bytes())?;
    Ok(Some(PublicSnapshot {
        object,
        definition,
        directory: false,
    }))
}

pub(super) fn merge_lines(ancestor: &str, sides: &[String]) -> Option<String> {
    let original: Vec<_> = ancestor.split_inclusive('\n').collect();
    let mut changes = Vec::new();
    for side in sides {
        let lines: Vec<_> = side.split_inclusive('\n').collect();
        changes.extend(edits(&original, &lines)?);
    }
    changes.sort_unstable();
    changes.dedup();
    let mut output = String::new();
    let mut cursor = 0;
    let mut previous = None;
    for (from, to, text) in changes {
        if from < cursor || previous == Some(from) {
            return None;
        }
        output.extend(original[cursor..from].iter().copied());
        output.push_str(&text);
        cursor = to;
        previous = Some(from);
    }
    output.extend(original[cursor..].iter().copied());
    Some(output)
}

/// Line edits derived from a bounded longest common subsequence matrix.
pub(super) fn edits(old: &[&str], new: &[&str]) -> Option<Vec<(usize, usize, String)>> {
    let width = new.len() + 1;
    let size = (old.len() + 1).checked_mul(width)?;
    if size > 4_000_000 {
        return None;
    }
    let mut matrix = vec![0u32; size];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            matrix[i * width + j] = if old[i] == new[j] {
                matrix[(i + 1) * width + j + 1] + 1
            } else {
                matrix[(i + 1) * width + j].max(matrix[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut result = Vec::new();
    while i < old.len() || j < new.len() {
        if old.get(i).is_some() && old.get(i) == new.get(j) {
            i += 1;
            j += 1;
            continue;
        }
        let (start, inserted) = (i, j);
        while (i < old.len() || j < new.len()) && (old.get(i).is_none() || old.get(i) != new.get(j))
        {
            if j < new.len()
                && (i == old.len() || matrix[i * width + j + 1] >= matrix[(i + 1) * width + j])
            {
                j += 1;
            } else {
                i += 1;
            }
        }
        result.push((start, i, new[inserted..j].concat()));
    }
    Some(result)
}
