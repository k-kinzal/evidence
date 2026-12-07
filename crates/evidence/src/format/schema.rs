//! JSON Schemas of the evidence file and configuration formats.

use schemars::JsonSchema;

use crate::format::config::Config;
use crate::format::evid::{EVID_SCHEMA_URL, EvidenceFile};

/// JSON Schema for snapshot IDs (`sha256:` followed by 64 lowercase hex characters).
#[derive(Debug, JsonSchema)]
#[schemars(
    description = "Content id: `sha256:` followed by 64 lowercase hex characters.",
    extend("pattern" = "^sha256:[0-9a-f]{64}$")
)]
#[allow(dead_code)]
pub struct SnapshotIdSchema(String);

/// JSON Schema for RFC 3339 timestamps in UTC.
#[derive(Debug, JsonSchema)]
#[schemars(
    description = "RFC 3339 timestamp in UTC.",
    extend("format" = "date-time")
)]
#[allow(dead_code)]
pub struct TimestampSchema(String);

/// `$id` of the evidence file schema.
pub(super) const EVID_SCHEMA_ID: &str = EVID_SCHEMA_URL;
/// `$id` of the configuration schema.
pub(super) const CONFIG_SCHEMA_ID: &str =
    "https://evidence-cli.github.io/schemas/config.schema.json";

/// JSON Schema of evidence files (`*.evid`).
pub fn evid_schema() -> serde_json::Value {
    let mut schema = with_id(
        generator().into_root_schema_for::<EvidenceFile>(),
        EVID_SCHEMA_ID,
    );
    schema["properties"]["$schema"]["const"] = serde_json::json!(EVID_SCHEMA_URL);
    schema
}

/// JSON Schema of configuration files (`config.toml`).
pub fn config_schema() -> serde_json::Value {
    with_id(
        generator().into_root_schema_for::<Config>(),
        CONFIG_SCHEMA_ID,
    )
}

fn generator() -> schemars::SchemaGenerator {
    schemars::generate::SchemaSettings::draft2020_12().into_generator()
}

/// TOML has no `null`: optional fields are simply not required.
fn strip_null(value: &mut serde_json::Value) {
    use serde_json::Value;
    match value {
        Value::Object(map) => {
            if let Some(Value::Array(types)) = map.get_mut("type") {
                types.retain(|t| t != "null");
                if types.len() == 1 {
                    let only = types.remove(0);
                    map.insert("type".into(), only);
                }
            }
            if let Some(Value::Array(alts)) = map.get("anyOf") {
                let non_null: Vec<Value> = alts
                    .iter()
                    .filter(|a| a.get("type").is_none_or(|t| t != "null"))
                    .cloned()
                    .collect();
                if non_null.len() == 1 && alts.len() == 2 {
                    map.remove("anyOf");
                    if let Value::Object(inner) = &non_null[0] {
                        for (k, v) in inner {
                            map.entry(k.clone()).or_insert_with(|| v.clone());
                        }
                    }
                }
            }
            for v in map.values_mut() {
                strip_null(v);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(strip_null),
        _ => {}
    }
}

fn with_id(schema: schemars::Schema, id: &str) -> serde_json::Value {
    let mut value = schema.to_value();
    strip_null(&mut value);
    if let Some(obj) = value.as_object_mut() {
        obj.insert("$id".into(), serde_json::Value::String(id.into()));
    }
    value
}

#[cfg(test)]
mod tests {
    use super::{EVID_SCHEMA_ID, config_schema, evid_schema, strip_null};
    use serde_json::json;

    #[test]
    fn optional_branches_inside_union_schemas_are_normalized() {
        let mut schema = json!({
            "type": "object",
            "properties": {
                "label": { "type": ["string", "null"] },
                "revision": {
                    "description": "A recorded revision",
                    "anyOf": [{ "$ref": "#/$defs/Revision" }, { "type": "null" }]
                },
                "selection": {
                    "anyOf": [{ "type": ["string", "null"] }, { "type": "integer" }]
                }
            },
            "$defs": { "Revision": { "type": "string", "pattern": "^sha256:" } }
        });
        strip_null(&mut schema);
        assert_eq!(schema["properties"]["label"], json!({ "type": "string" }));
        assert_eq!(
            schema["properties"]["revision"],
            json!({ "description": "A recorded revision", "$ref": "#/$defs/Revision" })
        );
        assert_eq!(
            schema["properties"]["selection"],
            json!({ "anyOf": [{ "type": "string" }, { "type": "integer" }] })
        );
        assert_eq!(
            evid_schema()["properties"]["$schema"]["const"],
            json!(EVID_SCHEMA_ID)
        );
        assert!(config_schema()["properties"].is_object());
    }
}
