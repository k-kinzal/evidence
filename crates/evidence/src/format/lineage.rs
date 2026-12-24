//! What a command writes to `{lineage}`: which parts of its output rest on which parts of its
//! inputs. The format is fixed by Evidence and published as `schemas/lineage.schema.json`.

use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};
use span_select::Selector;

/// The version of the format this build reads.
const VERSION: u32 = 1;

/// The first line of a lineage.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct LineageHeader {
    /// Version of the format.
    #[schemars(extend("const" = VERSION))]
    pub(crate) version: u32,
    /// Names of the inputs whose every influence on the output is listed below. A part of such
    /// an input that no line names had no influence.
    #[serde(default)]
    pub(crate) complete: Vec<String>,
}

/// Every further line: a part of the output and the parts of the inputs it rests on.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct LineageEntry {
    /// The part of the output. Omitted: the whole output, for example when the value decided
    /// which records were selected.
    #[serde(default, deserialize_with = "present")]
    pub(crate) at: Option<Selector>,
    /// The parts of the inputs. Empty: the part rests on no input, such as a fixed header.
    pub(crate) from: Vec<LineageGround>,
}

/// A part of an input: `<input>` or `<input>#<selector>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LineageGround {
    /// The name of the input, as in `{input.NAME}`.
    pub(crate) input: String,
    pub(crate) at: Option<Selector>,
}

impl<'de> Deserialize<'de> for LineageGround {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        let (input, at) = match text.split_once('#') {
            Some((input, at)) => {
                let at = at.parse().map_err(serde::de::Error::custom)?;
                (input, Some(at))
            }
            None => (text.as_str(), None),
        };
        if input.is_empty() {
            return Err(serde::de::Error::custom(format!("`{text}` names no input")));
        }
        Ok(Self {
            input: input.to_owned(),
            at,
        })
    }
}

impl JsonSchema for LineageGround {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "LineageGround".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "description": "The name of an input as in `{input.NAME}`, optionally followed by `#` and a shorthand selector: `orders#csv:row=5`.",
            "type": "string",
            "pattern": "^[^#]+(#(lines:\\s*[1-9][0-9]*\\s*(-\\s*[1-9][0-9]*\\s*)?|(heading|xpath|css|csv|tsv|text|marker):.+|(json|jsonl|yaml|toml):.*))?$"
        })
    }
}

/// `null` does not stand for an omitted key.
fn present<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Selector>, D::Error> {
    Selector::deserialize(deserializer).map(Some)
}

/// Reads a lineage: its header, and each entry with its 1-based line.
pub(crate) fn parse(text: &str) -> Result<(LineageHeader, Vec<(usize, LineageEntry)>), String> {
    let mut lines = text
        .lines()
        .enumerate()
        .map(|(i, line)| (i + 1, line))
        .filter(|(_, line)| !line.trim().is_empty());
    let (number, first) = lines
        .next()
        .ok_or_else(|| format!("it is empty; start with {{\"version\":{VERSION}}}"))?;
    let header: LineageHeader =
        serde_json::from_str(first).map_err(|e| format!("line {number}: {e}"))?;
    if header.version != VERSION {
        return Err(format!(
            "line {number}: unsupported version {} (expected {VERSION})",
            header.version
        ));
    }
    let entries = lines
        .map(|(number, line)| {
            serde_json::from_str(line)
                .map(|entry| (number, entry))
                .map_err(|e| format!("line {number}: {e}"))
        })
        .collect::<Result<_, _>>()?;
    Ok((header, entries))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The published schema and the reader must accept the same lines.
    #[test]
    fn the_schema_and_the_reader_agree_on_every_line() {
        let schema = crate::format::lineage_schema();
        let validator = jsonschema::validator_for(&schema).unwrap();
        for (line, valid) in [
            (r#"{"version":1}"#, true),
            (r#"{"version":1,"complete":["a"]}"#, true),
            (r#"{"version":2}"#, false),
            (r#"{"version":"1"}"#, false),
            (r#"{"complete":["a"]}"#, false),
            (r#"{"version":1,"at":"lines:1"}"#, false),
            (r#"{"at":"csv:row=2","from":["a#csv:row=5","b"]}"#, true),
            (r#"{"at":{"json":"/0"},"from":[]}"#, true),
            (r#"{"from":["a#json:"]}"#, true),
            (r#"{"at":null,"from":["a"]}"#, false),
            (r#"{"at":"row=2","from":["a"]}"#, false),
            (r#"{"at":"csv:row=2"}"#, false),
            (r#"{"from":"a"}"#, false),
            (r##"{"from":["#lines:1"]}"##, false),
            (r#"{"from":["a#lines:0"]}"#, false),
            (r#"{"from":["a#"]}"#, false),
            (r#"{"from":["a"],"note":"x"}"#, false),
            ("[]", false),
        ] {
            let value: serde_json::Value = serde_json::from_str(line).unwrap();
            assert_eq!(validator.is_valid(&value), valid, "schema: {line}");
            let read = parse(line).is_ok() || parse(&format!("{{\"version\":1}}\n{line}")).is_ok();
            assert_eq!(read, valid, "reader: {line}");
        }
    }

    #[test]
    fn a_header_comes_first_and_errors_name_the_line() {
        assert!(parse("\n \n").unwrap_err().contains("empty"));
        assert!(parse("{\"from\":[]}\n").unwrap_err().starts_with("line 1:"));
        let error = parse("{\"version\":1}\n\n{\"from\":[\"a\"]}\n{\"form\":[]}\n").unwrap_err();
        assert!(error.starts_with("line 4:"), "{error}");
        assert!(parse("{\"version\":1}\n{\"version\":1}\n").is_err());
    }
}
