//! JSON Schemas of the evidence file and configuration formats.

use std::sync::OnceLock;

use schemars::JsonSchema;
use serde_json::{Value, json};

use crate::format::config::Config;
use crate::format::evid::{EVID_SCHEMA_URL, Each, EvidenceFile};
use crate::format::lineage::{LineageEntry, LineageHeader};

/// JSON Schema for snapshot IDs (`sha256:` followed by 64 lowercase hex characters).
#[derive(Debug, JsonSchema)]
#[schemars(
    with = "String",
    description = "Content id: `sha256:` followed by 64 lowercase hex characters.",
    extend("pattern" = "^sha256:[0-9a-f]{64}$")
)]
pub struct SnapshotIdSchema;

/// JSON Schema for RFC 3339 timestamps in UTC.
#[derive(Debug, JsonSchema)]
#[schemars(
    with = "String",
    description = "RFC 3339 timestamp in UTC.",
    extend("format" = "date-time")
)]
pub struct TimestampSchema;

/// `$id` of the evidence file schema.
pub(super) const EVID_SCHEMA_ID: &str = EVID_SCHEMA_URL;
/// `$id` of the configuration schema.
pub(super) const CONFIG_SCHEMA_ID: &str =
    "https://evidence-cli.github.io/schemas/config.schema.json";

/// JSON Schema of evidence files (`*.evid`): a definition, or a template whose strings may
/// hold `${/pointer}` placeholders wherever the definition has a value.
pub fn evid_schema() -> Value {
    let mut generator = generator();
    let each = generator.subschema_for::<Each>();
    let mut definition = with_id(
        generator.into_root_schema_for::<EvidenceFile>(),
        EVID_SCHEMA_ID,
    );
    definition["properties"]["$schema"]["const"] = json!(EVID_SCHEMA_URL);
    let Some(fields) = definition.as_object_mut() else {
        return definition;
    };
    let draft = fields.remove("$schema");
    fields.remove("$id");
    let mut defs = match fields.remove("$defs") {
        Some(Value::Object(defs)) => defs,
        _ => serde_json::Map::new(),
    };
    let definition = Value::Object(std::mem::take(fields));

    let mut template = definition.clone();
    relax(&mut template);
    template["title"] = json!("Template");
    template["description"] = json!(
        "A template: `[each]` names the items, and every other key is the definition rendered \
         for each item. Strings may contain `${/pointer}` placeholders, replaced by the item's \
         value at that JSON Pointer."
    );
    template["properties"]["$schema"] = definition["properties"]["$schema"].clone();
    template["properties"]["each"] = each.into();
    template["required"] = json!(["$schema", "each", "subject"]);
    let relaxed: Vec<_> = defs
        .iter()
        .filter(|(name, _)| name.as_str() != "Each")
        .map(|(name, schema)| {
            let mut schema = schema.clone();
            relax(&mut schema);
            (format!("Template{name}"), schema)
        })
        .collect();
    defs.extend(relaxed);
    defs.insert("Definition".into(), definition);
    defs.insert("Template".into(), template);
    defs.insert(
        "Placeholder".into(),
        json!({
            "description": "A `${/pointer}` placeholder, replaced by the item's value.",
            "type": "string",
            "pattern": "\\$\\{/[^}]*\\}",
        }),
    );
    json!({
        "$schema": draft,
        "$id": EVID_SCHEMA_ID,
        "title": "Evidence file",
        "description": "An evidence file declares one definition. With `[each]` it is a template \
                        that renders one definition per keyed item of its input.",
        "type": "object",
        "if": { "required": ["each"] },
        "then": { "$ref": "#/$defs/Template" },
        "else": { "$ref": "#/$defs/Definition" },
        "$defs": defs,
    })
}

/// JSON Pointers of the values in `instance` that do not fit the schema of a definition.
pub(crate) fn definition_mismatches(instance: &Value) -> Vec<String> {
    static VALIDATOR: OnceLock<Option<jsonschema::Validator>> = OnceLock::new();
    let validator = VALIDATOR.get_or_init(|| {
        let schema = with_id(
            generator().into_root_schema_for::<EvidenceFile>(),
            EVID_SCHEMA_ID,
        );
        jsonschema::validator_for(&schema).ok()
    });
    validator.as_ref().map_or_else(Vec::new, |validator| {
        validator
            .evaluate(instance)
            .iter_errors()
            .map(|error| error.instance_location.as_str().to_owned())
            .collect()
    })
}

/// Lets a template schema accept a placeholder wherever the definition constrains a value.
/// References point to the relaxed `Template*` copies of the definitions they name.
fn relax(node: &mut Value) {
    let Value::Object(map) = node else { return };
    if let Some(Value::String(reference)) = map.get_mut("$ref")
        && let Some(name) = reference.strip_prefix("#/$defs/")
    {
        *reference = format!("#/$defs/Template{name}");
    }
    // A placeholder may satisfy several alternatives.
    if let Some(alternatives) = map.remove("oneOf") {
        map.insert("anyOf".into(), alternatives);
    }
    for key in ["properties", "patternProperties"] {
        if let Some(Value::Object(children)) = map.get_mut(key) {
            children.values_mut().for_each(relax);
        }
    }
    for key in ["additionalProperties", "items", "contains"] {
        if let Some(child) = map.get_mut(key) {
            relax(child);
        }
    }
    for key in ["anyOf", "allOf", "prefixItems"] {
        if let Some(Value::Array(children)) = map.get_mut(key) {
            children.iter_mut().for_each(relax);
        }
    }
    let scalar = |t: &Value| matches!(t.as_str(), Some("boolean" | "integer" | "number"));
    let constrained = [
        "enum",
        "const",
        "pattern",
        "format",
        "minLength",
        "maxLength",
        "minimum",
        "maximum",
        "exclusiveMinimum",
        "exclusiveMaximum",
        "multipleOf",
    ]
    .iter()
    .any(|k| map.contains_key(*k))
        || map
            .get("type")
            .is_some_and(|t| scalar(t) || t.as_array().is_some_and(|ts| ts.iter().any(scalar)));
    if constrained {
        let description = map.remove("description");
        let inner = Value::Object(std::mem::take(map));
        map.insert(
            "anyOf".into(),
            json!([inner, { "$ref": "#/$defs/Placeholder" }]),
        );
        if let Some(description) = description {
            map.insert("description".into(), description);
        }
    }
}

/// JSON Schema of configuration files (`config.toml`).
pub fn config_schema() -> serde_json::Value {
    with_id(
        generator().into_root_schema_for::<Config>(),
        CONFIG_SCHEMA_ID,
    )
}

/// `$id` of the lineage schema.
const LINEAGE_SCHEMA_ID: &str = "https://evidence-cli.github.io/schemas/v1/lineage.schema.json";

/// JSON Schema of each line a command writes to `{lineage}`.
pub fn lineage_schema() -> Value {
    let mut generator = generator();
    let header = generator.subschema_for::<LineageHeader>();
    let entry = generator.subschema_for::<LineageEntry>();
    let mut defs = Value::Object(generator.take_definitions(true));
    strip_null(&mut defs);
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": LINEAGE_SCHEMA_ID,
        "title": "Evidence lineage",
        "description": "One line of the JSON Lines file a command writes to `{lineage}`. The \
                        first line is the header, and every further line is an entry.",
        "oneOf": [header, entry],
        "$defs": defs,
    })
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
            evid_schema()["$defs"]["Definition"]["properties"]["$schema"]["const"],
            json!(EVID_SCHEMA_ID)
        );
        assert!(config_schema()["properties"].is_object());
    }
}
