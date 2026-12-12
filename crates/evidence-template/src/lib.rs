//! Portable evaluation of evidence templates.
//!
//! A template is an ordinary definition whose strings may contain `${/pointer}`
//! placeholders. Evaluation reads keyed items from one immutable input and substitutes each
//! item's fields into a copy of the definition. Substituted values are text; a caller that
//! knows where the definition expects a boolean or a number can give a string that is
//! exactly one placeholder the field's own value instead ([`whole_placeholder`]). It has no
//! workspace or Ledger access, so anyone holding the same input and template obtains the
//! same definitions.

use serde_json::Value;

const OPEN: &str = "${/";

/// Whether `text` contains an item placeholder.
pub fn has_placeholder(text: &str) -> bool {
    text.contains(OPEN)
}

/// Checks an RFC 6901 JSON Pointer. The empty pointer selects the whole document.
///
/// # Errors
/// Returns a message when the pointer is not empty and does not start with `/`, or when it
/// contains an invalid `~` escape.
pub fn check_pointer(pointer: &str) -> Result<(), String> {
    if !pointer.is_empty() && !pointer.starts_with('/')
        || pointer
            .split('~')
            .skip(1)
            .any(|s| !s.starts_with(['0', '1']))
    {
        return Err(format!("invalid JSON Pointer `{pointer}`"));
    }
    Ok(())
}

/// The keyed items of an array: each item's key is the string or integer at `key`.
/// Integer keys become decimal strings. Uniqueness is left to the caller.
///
/// # Errors
/// Returns a message when `source` is not an array or an item has no usable key.
pub fn items(source: &Value, key: &str) -> Result<Vec<(String, Value)>, String> {
    let items = source.as_array().ok_or("expected a JSON array of items")?;
    items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let found = item.pointer(key).and_then(|value| match value {
                Value::String(s) => Some(s.clone()),
                Value::Number(n) if n.is_i64() || n.is_u64() => Some(n.to_string()),
                _ => None,
            });
            found
                .map(|found| (found, item.clone()))
                .ok_or_else(|| format!("item {i}: expected a string or integer key at `{key}`"))
        })
        .collect()
}

/// Substitutes `${/pointer}` in every string inside `value` with the string, number, or
/// boolean that `pointer` selects in `item`, as text.
///
/// When `literal_braces` is set, braces in substituted text are doubled so that a later
/// expansion of `{placeholder}` syntax keeps the item's data literal.
///
/// # Errors
/// Returns a message for an unterminated placeholder, a missing field, or a field that is
/// not a scalar.
pub fn render(value: &mut Value, item: &Value, literal_braces: bool) -> Result<(), String> {
    match value {
        Value::String(string) => *string = render_str(string, item, literal_braces)?,
        Value::Array(values) => {
            for value in values {
                render(value, item, literal_braces)?;
            }
        }
        Value::Object(fields) => {
            for value in fields.values_mut() {
                render(value, item, literal_braces)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// Replaces every `${/pointer}` inside `value` with `replacement`, to check the shape of a
/// template independently of any item.
pub fn erase(value: &mut Value, replacement: &str) {
    match value {
        Value::String(string) => {
            let mut rest = string.as_str();
            let mut erased = String::new();
            while let Some((prefix, tail)) = rest.split_once(OPEN) {
                let Some((_, next)) = tail.split_once('}') else {
                    break;
                };
                erased.push_str(prefix);
                erased.push_str(replacement);
                rest = next;
            }
            erased.push_str(rest);
            *string = erased;
        }
        Value::Array(values) => values.iter_mut().for_each(|v| erase(v, replacement)),
        Value::Object(fields) => fields.values_mut().for_each(|v| erase(v, replacement)),
        _ => {}
    }
}

/// JSON Pointers, within `value`, of every string that contains a placeholder.
pub fn placeholder_paths(value: &Value) -> Vec<String> {
    fn walk(value: &Value, path: &mut String, out: &mut Vec<String>) {
        let at = path.len();
        match value {
            Value::String(text) if has_placeholder(text) => out.push(path.clone()),
            Value::Array(values) => {
                for (i, value) in values.iter().enumerate() {
                    path.push('/');
                    path.push_str(&i.to_string());
                    walk(value, path, out);
                    path.truncate(at);
                }
            }
            Value::Object(fields) => {
                for (name, value) in fields {
                    path.push('/');
                    path.push_str(&name.replace('~', "~0").replace('/', "~1"));
                    walk(value, path, out);
                    path.truncate(at);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(value, &mut String::new(), &mut out);
    out
}

/// The item pointer of a string that is exactly one placeholder, such as `${/count}`.
pub fn whole_placeholder(text: &str) -> Option<&str> {
    let pointer = text.strip_prefix("${")?.strip_suffix('}')?;
    (pointer.starts_with('/') && !pointer.contains('}')).then_some(pointer)
}

fn scalar<'a>(item: &'a Value, pointer: &str) -> Result<&'a Value, String> {
    let field = item
        .pointer(pointer)
        .ok_or_else(|| format!("missing item field `{pointer}`"))?;
    match field {
        Value::String(_) | Value::Bool(_) | Value::Number(_) => Ok(field),
        _ => Err(format!("expected a scalar at `{pointer}`")),
    }
}

fn literal(text: &str, literal_braces: bool) -> String {
    if literal_braces {
        text.replace('{', "{{").replace('}', "}}")
    } else {
        text.to_owned()
    }
}

fn render_str(text: &str, item: &Value, literal_braces: bool) -> Result<String, String> {
    let mut rest = text;
    let mut rendered = String::new();
    while let Some((prefix, tail)) = rest.split_once(OPEN) {
        let (pointer, next) = tail
            .split_once('}')
            .ok_or("unterminated item placeholder")?;
        let pointer = format!("/{pointer}");
        let field = match scalar(item, &pointer)? {
            Value::String(s) => s.clone(),
            field => field.to_string(),
        };
        rendered.push_str(prefix);
        rendered.push_str(&literal(&field, literal_braces));
        rest = next;
    }
    rendered.push_str(rest);
    Ok(rendered)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use serde_json::json;

    #[test]
    fn items_are_keyed_by_string_or_integer() {
        let source = json!([{"id": 42}, {"id": "b"}]);
        let keys: Vec<_> = items(&source, "/id")
            .unwrap()
            .into_iter()
            .map(|(key, _)| key)
            .collect();
        assert_eq!(keys, ["42", "b"]);
        assert!(items(&json!([{"id": 1.5}]), "/id").is_err());
        assert!(items(&json!({"id": 1}), "/id").is_err());
    }

    #[test]
    fn rendering_substitutes_scalars_and_can_keep_braces_literal() {
        let item = json!({"url": "a{output}", "n": 3, "nested": {"x": true}});
        let mut value = json!({"run": ["git", "${/url}", "${/n}-${/nested/x}"]});
        render(&mut value, &item, true).unwrap();
        assert_eq!(value, json!({"run": ["git", "a{{output}}", "3-true"]}));
        assert!(render(&mut json!("${/missing}"), &item, false).is_err());
        assert!(render(&mut json!("${/nested}"), &item, false).is_err());
        assert!(render(&mut json!("${/url"), &item, false).is_err());
    }

    #[test]
    fn whole_placeholders_are_recognized() {
        assert_eq!(whole_placeholder("${/a/b}"), Some("/a/b"));
        assert_eq!(whole_placeholder("${/a}${/b}"), None);
        assert_eq!(whole_placeholder("x-${/a}"), None);
        assert_eq!(whole_placeholder("${a}"), None);
    }

    #[test]
    fn placeholder_paths_are_json_pointers() {
        let value = json!({"a/b": ["x", "${/k}"], "c": {"d": "y-${/k}"}, "e": "z"});
        assert_eq!(placeholder_paths(&value), ["/a~1b/1", "/c/d"]);
    }

    #[test]
    fn pointers_are_checked() {
        assert!(check_pointer("").is_ok());
        assert!(check_pointer("/a~1b").is_ok());
        assert!(check_pointer("a").is_err());
        assert!(check_pointer("/a~2").is_err());
    }
}
