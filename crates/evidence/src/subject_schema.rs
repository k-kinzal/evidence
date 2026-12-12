//! Compiles subject schemas and checks subjects during inspection and adoption.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex};

use evidence_ledger::objects::ObjectId;
use serde_json::{Value, json};
use url::Url;

use crate::format::{Diagnostic, Format, SubjectSchema};
use crate::workspace::Knowledge;

const MAX_VIOLATIONS: usize = 20;

pub(crate) struct SchemaProblem {
    pub(crate) code: &'static str,
    pub(crate) message: String,
    pub(crate) pointer: &'static str,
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

/// Resolves local files referenced via `$ref` and records their byte digests.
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

pub(crate) struct Prepared {
    format: Format,
    validator: jsonschema::Validator,
    /// Canonical signature of the schema and any referenced local files.
    pub(crate) signature: Value,
}

pub(crate) fn prepare(
    knowledge: &Knowledge,
    project_root: &Path,
) -> Result<Option<Prepared>, SchemaProblem> {
    knowledge
        .definition
        .schema
        .as_ref()
        .map(|spec| Prepared::new(knowledge, project_root, spec))
        .transpose()
}

pub(crate) fn command_signature(knowledge: &Knowledge, project_root: &Path) -> Value {
    match prepare(knowledge, project_root) {
        Ok(schema) => schema.map_or(Value::Null, |schema| schema.signature),
        Err(_) => json!({"invalid": knowledge.definition.schema}),
    }
}

impl Prepared {
    fn new(
        knowledge: &Knowledge,
        project_root: &Path,
        spec: &SubjectSchema,
    ) -> Result<Self, SchemaProblem> {
        let format = knowledge.format();
        let pointer = "/schema";
        let (schema, path, content) = match spec {
            SubjectSchema::File(name) => {
                let path = if name.starts_with("./") || name.starts_with("../") {
                    knowledge.evid_dir().join(name)
                } else {
                    let from_evid = knowledge.evid_dir().join(name);
                    if from_evid.exists() {
                        from_evid
                    } else {
                        project_root.join(name)
                    }
                };
                let bytes = std::fs::read(&path).map_err(|error| SchemaProblem {
                    code: "schema-file",
                    message: format!("cannot load schema {name}: {error}"),
                    pointer,
                })?;
                let schema = serde_json::from_slice(&bytes).map_err(|error| {
                    SchemaProblem::definition(
                        pointer,
                        format!("cannot parse schema {name}: {error}"),
                    )
                })?;
                let path = std::fs::canonicalize(&path).unwrap_or(path);
                (schema, path, Some(ObjectId::of(&bytes).to_hex()))
            }
            SubjectSchema::Inline(object) => (json!(object), knowledge.evid_path.clone(), None),
            SubjectSchema::Boolean(value) => (json!(value), knowledge.evid_path.clone(), None),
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
                SchemaProblem::definition(pointer, format!("invalid JSON Schema: {error}"))
            })?;
        let referenced = resources
            .lock()
            .map_or_else(|_| BTreeMap::new(), |map| map.clone());
        let signature = json!({
            "format": format,
            "content": content,
            "inline": if content.is_none() { Some(&schema) } else { None },
            "referenced": referenced,
        });
        Ok(Self {
            format,
            validator,
            signature,
        })
    }

    /// Validates a file at `path` against this schema.
    pub(crate) fn check_path(&self, path: &Path) -> Vec<String> {
        let text = match read(path) {
            Ok(text) => text,
            Err(error) => return vec![error],
        };
        self.check_text(&text)
    }

    /// Validates `text` against this schema.
    pub(crate) fn check_text(&self, text: &str) -> Vec<String> {
        let instances = match load(text, self.format) {
            Ok(instances) => instances,
            Err(error) => return vec![error],
        };
        let mut violations = Vec::new();
        for (prefix, value) in instances {
            for error in self.validator.iter_errors(&value) {
                let path = error.instance_path().to_string();
                let at = if path.is_empty() {
                    String::new()
                } else {
                    format!("{path}: ")
                };
                violations.push(format!("{prefix}{at}{error}"));
                if violations.len() >= MAX_VIOLATIONS {
                    return violations;
                }
            }
        }
        violations
    }
}

/// Checks the declared subject schema of a piece of knowledge against its working subject file.
pub(crate) fn check_knowledge(knowledge: &Knowledge, project_root: &Path) -> Vec<Diagnostic> {
    match prepare(knowledge, project_root) {
        Err(problem) => vec![
            Diagnostic::error(problem.code, problem.message)
                .in_file(&knowledge.evid_rel)
                .at_pointer(problem.pointer),
        ],
        Ok(Some(schema)) if knowledge.subject_path.exists() => schema
            .check_path(&knowledge.subject_path)
            .into_iter()
            .map(|problem| {
                Diagnostic::error("subject-schema", problem).in_file(&knowledge.subject_rel)
            })
            .collect(),
        Ok(_) => Vec::new(),
    }
}

/// Checks parse well-formedness for generated JSON, JSON Lines, and TOML outputs.
pub(crate) fn well_formed(path: &Path, format: Format) -> Result<(), String> {
    if matches!(format, Format::Json | Format::Jsonl | Format::Toml) {
        load(&read(path)?, format)?;
    }
    Ok(())
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))
}

fn load(text: &str, format: Format) -> Result<Vec<(String, Value)>, String> {
    let parse_json = |text: &str| -> Result<Value, String> {
        span_select::Selector::Json(String::new())
            .resolve(text)
            .map_err(|e| format!("invalid JSON: {e}"))?;
        serde_json::from_str(text).map_err(|error| format!("invalid JSON: {error}"))
    };
    let value = match format {
        Format::Json => parse_json(text)?,
        Format::Jsonl => {
            return text
                .lines()
                .enumerate()
                .filter(|(_, line)| !line.trim().is_empty())
                .map(|(index, line)| {
                    let number = index + 1;
                    parse_json(line)
                        .map(|value| (format!("line {number}: "), value))
                        .map_err(|error| format!("line {number}: invalid JSON: {error}"))
                })
                .collect();
        }
        Format::Toml => toml::from_str(text).map_err(|error| format!("invalid TOML: {error}"))?,
        Format::Yaml => {
            let (_, json) = span_select::Selector::Yaml(String::new())
                .resolve_with_content(text)
                .map_err(|error| error.to_string())?;
            serde_json::from_str(&json).map_err(|error| format!("invalid YAML value: {error}"))?
        }
        Format::Csv => table(text, b',')?,
        Format::Tsv => table(text, b'\t')?,
        Format::Markdown => json!(span_select::markdown_outline(text)),
        other => {
            return Err(format!(
                "a JSON Schema needs a json, jsonl, toml, yaml, csv, tsv, or markdown subject (this one is {other:?}); set `format`"
            ));
        }
    };
    Ok(vec![(String::new(), value)])
}

fn table(text: &str, delimiter: u8) -> Result<Value, String> {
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
            let obj = columns
                .iter()
                .zip(fields)
                .map(|(name, field)| (name.clone(), Value::String(field)))
                .collect();
            Ok(Value::Object(obj))
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(Value::Object(serde_json::Map::from_iter([
        ("columns".into(), json!(columns)),
        ("rows".into(), Value::Array(rows)),
    ])))
}
