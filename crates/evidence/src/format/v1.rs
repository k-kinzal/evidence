//! Opaque fields in existing version 1 documents.
//!
//! Preserve their wire names and placement when rendering old definitions. Decoding the
//! values belongs to the extension that wrote them.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub(super) struct DefinitionFields {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    requirements: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scope: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wiki: Option<Value>,
}

impl DefinitionFields {
    pub(super) fn get(&self, name: &str) -> Option<&Value> {
        match name {
            "requirements" => self.requirements.as_ref(),
            "scope" => self.scope.as_ref(),
            _ => None,
        }
    }
}

/// A member template is a partial definition and can contain unresolved placeholders.
/// Visit only the definition fields that can carry annotations.
pub(super) fn clear_template_annotations(template: &mut Map<String, Value>) {
    for key in ["extensions", "requirements", "scope", "wiki"] {
        template.remove(key);
    }
    for claim in objects(template.get_mut("claims")) {
        claim.remove("extensions");
        claim.remove("broad");
        clear_reference_annotations(claim.get_mut("evidence"));
    }
    for production in objects(template.get_mut("productions")) {
        clear_reference_annotations(production.get_mut("inputs"));
    }
}

fn objects(value: Option<&mut Value>) -> impl Iterator<Item = &mut Map<String, Value>> {
    value
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object_mut)
}

fn clear_reference_annotations(value: Option<&mut Value>) {
    for reference in objects(value) {
        reference.remove("extensions");
        reference.remove("satisfies");
    }
}
