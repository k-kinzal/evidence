//! JSON Pointer navigation in TOML documents and JSON Lines streams.

use std::ops::Range;

use toml_edit::{Document, Item, Table};

use crate::{SelectError, json};

pub(crate) fn toml(text: &str, pointer: &str) -> Result<(Range<usize>, String), SelectError> {
    let tokens = json::tokens(pointer)?;
    let invalid = |e: &dyn std::fmt::Display| SelectError::InvalidDocument("TOML", e.to_string());
    let missing = || SelectError::PointerNotFound(pointer.to_owned());
    let doc = Document::parse(text.to_owned()).map_err(|e| invalid(&e))?;
    let item = tokens
        .iter()
        .try_fold(doc.as_item(), |item, token| {
            if item.is_array() || item.is_array_of_tables() {
                item.get(json::array_index(token)?)
            } else {
                item.get(token.as_str())
            }
        })
        .ok_or_else(missing)?;
    let bytes = if tokens.is_empty() {
        0..text.len()
    } else {
        item_span(item, text).ok_or_else(|| SelectError::NoSourceRange("TOML", pointer.into()))?
    };
    let root: toml::Value = toml_edit::de::from_document(doc).map_err(|e| invalid(&e))?;
    let value = tokens
        .iter()
        .try_fold(&root, |value, token| match value {
            toml::Value::Array(items) => items.get(json::array_index(token)?),
            toml::Value::Table(map) => map.get(token),
            _ => None,
        })
        .ok_or_else(missing)?;
    Ok((bytes, value.to_string()))
}

fn item_span(item: &Item, text: &str) -> Option<Range<usize>> {
    if let Some(table) = item.as_table() {
        return table_span(table);
    }
    if let Some(array) = item.as_array_of_tables() {
        let mut tables = array.iter();
        let first = table_span(tables.next()?)?;
        let mut next = first.end;
        for table in tables {
            let span = table_span(table)?;
            if !text.get(next..span.start)?.lines().all(|line| {
                let line = line.trim();
                line.is_empty() || line.starts_with('#')
            }) {
                return None;
            }
            next = span.end;
        }
        return Some(first.start..next);
    }
    item.span()
}

fn table_span(table: &Table) -> Option<Range<usize>> {
    let header = table.span()?;
    Some(header.start..block_end(table, header.end)?)
}

// A table's native span only covers its header. Dotted assignments can introduce
// nested keys within this block, whereas nested headers belong to other blocks.
fn block_end(table: &Table, start: usize) -> Option<usize> {
    table.iter().try_fold(start, |end, (_, child)| match child {
        Item::Value(v) => Some(end.max(v.span()?.end)),
        Item::Table(t) if t.is_dotted() => block_end(t, end),
        _ => None,
    })
}

pub(crate) fn jsonl(text: &str, pointer: &str) -> Result<(Range<usize>, String), SelectError> {
    let tokens = json::tokens(pointer)?;
    let target = tokens.first().and_then(|token| json::array_index(token));
    let sub_pointer = pointer
        .get(1..)
        .and_then(|rest| rest.find('/'))
        .map_or("", |i| &pointer[i + 1..]);
    let mut selected = None;
    let mut values = Vec::new();
    let mut offset = 0;
    let mut record = 0;
    for (line, raw) in text.split_inclusive('\n').enumerate() {
        if !raw.trim().is_empty() {
            let invalid = |e: &dyn std::fmt::Display| {
                SelectError::InvalidDocument("JSON Lines", format!("line {}: {e}", line + 1))
            };
            if tokens.is_empty() {
                json::resolve(raw, "").map_err(|e| invalid(&e))?;
                values
                    .push(serde_json::from_str::<serde_json::Value>(raw).map_err(|e| invalid(&e))?);
            } else if target == Some(record) {
                let bytes = json::resolve(raw, sub_pointer).map_err(|err| match err {
                    SelectError::PointerNotFound(_) => SelectError::PointerNotFound(pointer.into()),
                    err => invalid(&err),
                })?;
                let value: serde_json::Value =
                    serde_json::from_str(&raw[bytes.clone()]).map_err(|e| invalid(&e))?;
                selected = Some((offset + bytes.start..offset + bytes.end, value.to_string()));
            } else {
                json::resolve(raw, "").map_err(|e| invalid(&e))?;
            }
            record += 1;
        }
        offset += raw.len();
    }
    if tokens.is_empty() {
        Ok((0..text.len(), serde_json::Value::Array(values).to_string()))
    } else {
        selected.ok_or_else(|| SelectError::PointerNotFound(pointer.into()))
    }
}
