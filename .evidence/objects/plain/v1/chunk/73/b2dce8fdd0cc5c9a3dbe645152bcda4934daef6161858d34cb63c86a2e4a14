//! Compiles subject schemas and checks the same format projections during inspection and adoption.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex};

use evidence_ledger::objects::ObjectId;
use serde_json::{Value, json};
use url::Url;

use crate::format::{
    ColumnType, ContentMode, Diagnostic, Format, Production, SchemaSource, SchemaSpec,
};
use crate::workspace::Pair;

pub(crate) struct SchemaProblem {
    code: &'static str,
    pub(crate) message: String,
    pointer: &'static str,
}

impl SchemaProblem {
    fn definition(pointer: &'static str, message: impl Into<String>) -> Self {
        Self {
            code: "schema-definition",
            message: message.into(),
            pointer,
        }
    }
}

type Resources = Arc<Mutex<BTreeMap<String, String>>>;

/// Resolves the local files referenced by the schema and records the bytes it actually read.
struct LocalSchemas {
    base: Url,
    resources: Resources,
}

impl jsonschema::Retrieve for LocalSchemas {
    fn retrieve(
        &self,
        uri: &jsonschema::Uri<String>,
    ) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        let url = Url::parse(uri.as_str())?;
        let path = url
            .to_file_path()
            .map_err(|()| format!("schema reference {uri} must resolve to a local file"))?;
        let bytes = std::fs::read(path)?;
        let value = serde_json::from_slice(&bytes)?;
        let location = self
            .base
            .make_relative(&url)
            .unwrap_or_else(|| url.to_string());
        self.resources
            .lock()
            .map_err(|_| "cannot record schema resources")?
            .insert(location, ObjectId::of(&bytes).to_hex());
        Ok(value)
    }
}

pub(crate) struct Prepared<'a> {
    spec: &'a SchemaSpec,
    format: Format,
    validator: jsonschema::Validator,
    /// The schema and projection that were actually checked, including referenced files.
    pub(crate) signature: Value,
}

pub(crate) fn prepare(pair: &Pair) -> Result<Option<Prepared<'_>>, SchemaProblem> {
    pair.file
        .schema
        .as_ref()
        .map(|spec| Prepared::new(pair, spec))
        .transpose()
}

pub(crate) fn checks_subject(pair: &Pair, production: &Production) -> bool {
    production.writes_subject() || pair.file.content_mode() == ContentMode::Editable
}

pub(crate) fn production_signature(pair: &Pair, production: &Production) -> Value {
    if !checks_subject(pair, production) {
        return Value::Null;
    }
    match prepare(pair) {
        Ok(schema) => schema.map_or(Value::Null, |schema| schema.signature),
        Err(_) => json!({"invalid": pair.file.schema}),
    }
}

impl<'a> Prepared<'a> {
    fn new(pair: &Pair, spec: &'a SchemaSpec) -> Result<Self, SchemaProblem> {
        let format = pair.format();
        if !matches!(format, Format::Csv | Format::Tsv) && !spec.column_types.is_empty() {
            return Err(SchemaProblem::definition(
                "/schema/column_types",
                "column_types requires a CSV or TSV subject",
            ));
        }
        let pointer = "/schema/json_schema";
        let (schema, path, content) = match &spec.json_schema {
            SchemaSource::File(name) => {
                let path = pair.evid_dir().join(name);
                let bytes = std::fs::read(&path).map_err(|error| SchemaProblem {
                    code: "schema-file",
                    message: format!("cannot load schema {name}: {error}"),
                    pointer,
                })?;
                let schema = serde_json::from_slice(&bytes).map_err(|error| {
                    SchemaProblem::definition(
                        pointer,
                        format!("cannot load schema {name}: {error}"),
                    )
                })?;
                let path = std::fs::canonicalize(&path).unwrap_or(path);
                (schema, path, Some(ObjectId::of(&bytes).to_hex()))
            }
            SchemaSource::Inline(object) => (json!(object), pair.evid_path.clone(), None),
            SchemaSource::Boolean(value) => (json!(value), pair.evid_path.clone(), None),
        };
        let base = Url::from_file_path(path).map_err(|()| {
            SchemaProblem::definition(pointer, "cannot resolve the schema's base path")
        })?;
        let resources = Resources::default();
        let validator = jsonschema::options()
            .with_base_uri(base.as_str())
            .with_retriever(LocalSchemas {
                base,
                resources: Arc::clone(&resources),
            })
            .build(&schema)
            .map_err(|error| {
                SchemaProblem::definition(
                    pointer,
                    format!("invalid schema {}: {error}", label(spec)),
                )
            })?;
        let resources = resources
            .lock()
            .map_err(|_| SchemaProblem::definition(pointer, "cannot read schema resources"))?;
        let signature = json!({
            "json_schema": spec.json_schema,
            "content": content,
            "resources": *resources,
            "column_types": spec.column_types,
            "format": format,
        });
        Ok(Self {
            spec,
            format,
            validator,
            signature,
        })
    }

    pub(crate) fn check_path(&self, path: &Path) -> Vec<String> {
        match read(path) {
            Ok(text) => self.check_text(&text),
            Err(problem) => vec![problem],
        }
    }

    pub(crate) fn check_text(&self, text: &str) -> Vec<String> {
        let instances = match load(text, self.format, &self.spec.column_types) {
            Ok(instances) => instances,
            Err(problem) => return vec![problem],
        };
        let mut problems = Vec::new();
        for (label, instance) in instances {
            for error in self.validator.iter_errors(&instance) {
                if problems.len() == 20 {
                    problems.push("… (more errors omitted)".into());
                    return problems;
                }
                let pointer = error.instance_path().to_string();
                let at = if pointer.is_empty() { "/" } else { &pointer };
                problems.push(format!("{label}{at}: {error}"));
            }
        }
        problems
    }
}

pub(crate) fn label(spec: &SchemaSpec) -> &str {
    match &spec.json_schema {
        SchemaSource::File(name) => name,
        _ => "[schema.json_schema]",
    }
}

/// Diagnoses the declared schema and, where present, the working subject.
pub(crate) fn check_pair(pair: &Pair) -> Vec<Diagnostic> {
    match prepare(pair) {
        Err(problem) => vec![
            Diagnostic::error(problem.code, problem.message)
                .in_file(&pair.evid_rel)
                .at_pointer(problem.pointer),
        ],
        Ok(Some(schema)) if pair.subject_path.exists() => schema
            .check_path(&pair.subject_path)
            .into_iter()
            .map(|problem| Diagnostic::error("subject-schema", problem).in_file(&pair.subject_rel))
            .collect(),
        Ok(_) => Vec::new(),
    }
}

/// Keeps the existing parse requirement on generated JSON, JSON Lines and TOML.
pub(crate) fn well_formed(path: &Path, format: Format) -> Result<(), String> {
    if !path.is_dir() && matches!(format, Format::Json | Format::Jsonl | Format::Toml) {
        load(&read(path)?, format, &BTreeMap::new())?;
    }
    Ok(())
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))
}

fn load(
    text: &str,
    format: Format,
    column_types: &BTreeMap<String, ColumnType>,
) -> Result<Vec<(String, Value)>, String> {
    let value = match format {
        Format::Json => {
            serde_json::from_str(text).map_err(|error| format!("invalid JSON: {error}"))?
        }
        Format::Jsonl => {
            return text
                .lines()
                .enumerate()
                .filter(|(_, line)| !line.trim().is_empty())
                .map(|(index, line)| {
                    let number = index + 1;
                    serde_json::from_str(line)
                        .map(|value| (format!("line {number}: "), value))
                        .map_err(|error| format!("line {number}: invalid JSON: {error}"))
                })
                .collect();
        }
        Format::Toml => toml::from_str(text).map_err(|error| format!("invalid TOML: {error}"))?,
        Format::Yaml => {
            let (_, json) = span_select::Selector::YamlPointer(String::new())
                .resolve_with_content(text)
                .map_err(|error| error.to_string())?;
            serde_json::from_str(&json).map_err(|error| format!("invalid YAML value: {error}"))?
        }
        Format::Csv => table(text, b',', column_types)?,
        Format::Tsv => table(text, b'\t', column_types)?,
        Format::Markdown => json!(span_select::markdown_outline(text)),
        other => {
            return Err(format!(
                "a JSON Schema needs a json, jsonl, toml, yaml, csv, tsv, or markdown subject (this one is {other:?}); set `format`"
            ));
        }
    };
    Ok(vec![(String::new(), value)])
}

fn table(text: &str, delimiter: u8, types: &BTreeMap<String, ColumnType>) -> Result<Value, String> {
    let mut records = span_select::delimited_records(text, delimiter)
        .map_err(|error| error.to_string())?
        .into_iter();
    let columns = records.next().ok_or("expected a header record")?;
    let mut seen = BTreeSet::new();
    for name in &columns {
        if name.is_empty() || !seen.insert(name) {
            return Err(format!(
                "header names must be nonempty and unique: {name:?}"
            ));
        }
    }
    if let Some(name) = types.keys().find(|name| !seen.contains(name)) {
        return Err(format!("column_types names a missing column {name:?}"));
    }
    let rows = records
        .enumerate()
        .map(|(index, fields)| {
            let row = index + 1;
            if fields.len() != columns.len() {
                return Err(format!(
                    "data row {row}: expected {} fields, got {}",
                    columns.len(),
                    fields.len()
                ));
            }
            columns
                .iter()
                .zip(fields)
                .map(|(name, field)| {
                    let value = match types.get(name) {
                        None => Value::String(field),
                        Some(kind) => decode_cell(&field, *kind).ok_or_else(|| {
                            format!("data row {row}, column {name:?}: expected {kind:?}")
                        })?,
                    };
                    Ok((name.clone(), value))
                })
                .collect::<Result<serde_json::Map<String, Value>, String>>()
                .map(Value::Object)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Value::Object(serde_json::Map::from_iter([
        ("columns".into(), json!(columns)),
        ("rows".into(), Value::Array(rows)),
    ])))
}

fn decode_cell(field: &str, kind: ColumnType) -> Option<Value> {
    let value: Value = serde_json::from_str(field).ok()?;
    let matches = match kind {
        ColumnType::Integer => value.is_i64() || value.is_u64(),
        ColumnType::Number => value.is_number(),
        ColumnType::Boolean => value.is_boolean(),
    };
    matches.then_some(value)
}
