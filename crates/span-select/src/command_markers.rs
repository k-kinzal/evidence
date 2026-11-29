//! Named byte ranges returned by a command and stored with an exact copy of the source.

use crate::{SelectError, Span};
use std::collections::BTreeMap;
use std::ops::Range;

const INDEX_PREFIX: &str = "# evidence-command-markers-v1 ";

/// Appends a validated marker index to `source`. The command output is a JSON array of
/// `[name, start, end]` entries with zero-based, half-open UTF-8 byte offsets. Sorting the
/// index by name makes the annotated document independent of the command's output order.
pub fn with_command_markers(source: &str, output: &str) -> Result<String, SelectError> {
    let markers = parse(source, output)?;
    let entries: Vec<_> = markers
        .into_iter()
        .map(|(name, range)| (name, range.start, range.end))
        .collect();
    let index =
        serde_json::to_string(&entries).map_err(|e| SelectError::CommandMarkers(e.to_string()))?;
    Ok(format!("{source}\n{INDEX_PREFIX}{index}\n"))
}

pub(crate) fn resolve(text: &str, name: &str) -> Result<Span, SelectError> {
    let (source, index) = text
        .strip_suffix('\n')
        .and_then(|text| text.rsplit_once('\n'))
        .and_then(|(source, line)| Some((source, line.strip_prefix(INDEX_PREFIX)?)))
        .ok_or_else(|| SelectError::CommandMarkers("marker index is missing".into()))?;
    let range = parse(source, index)?
        .remove(name)
        .ok_or_else(|| SelectError::Marker(name.to_owned(), "command marker not found"))?;
    Ok(Span::from_bytes(source, range))
}

fn parse(source: &str, output: &str) -> Result<BTreeMap<String, Range<usize>>, SelectError> {
    let entries: Vec<(String, usize, usize)> = serde_json::from_str(output)
        .map_err(|e| SelectError::CommandMarkers(format!("invalid marker index: {e}")))?;
    let mut markers = BTreeMap::new();
    for (name, start, end) in entries {
        if name.trim().is_empty() || name.chars().any(char::is_control) {
            return Err(SelectError::CommandMarkers("invalid marker name".into()));
        }
        if start >= end || source.get(start..end).is_none() {
            return Err(SelectError::CommandMarkers(format!(
                "marker `{name}` has an invalid UTF-8 byte range {start}..{end}"
            )));
        }
        match markers.entry(name) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(start..end);
            }
            std::collections::btree_map::Entry::Occupied(entry) => {
                return Err(SelectError::CommandMarkers(format!(
                    "duplicate marker `{}`",
                    entry.key()
                )));
            }
        }
    }
    Ok(markers)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::Selector;

    #[test]
    fn marker_ranges_use_source_coordinates_and_preserve_exact_bytes() {
        let source = "前\r\nabcβ";
        let output = r#"[["尾",8,10],["body",5,10],["all",0,10]]"#;
        let doc = with_command_markers(source, output).unwrap();
        assert_eq!(
            doc,
            with_command_markers(source, r#"[["all",0,10], ["body",5,10], ["尾",8,10]]"#).unwrap()
        );
        let span = Selector::CommandMarker("body".into())
            .resolve(&doc)
            .unwrap();
        assert_eq!(span.bytes, 5..10);
        assert_eq!(span.lines, 2..=2);
        assert_eq!(span.text(&doc), "abcβ");
        assert_eq!(
            Selector::CommandMarker("all".into()).extract(&doc).unwrap(),
            source
        );
        assert!(
            Selector::CommandMarker("missing".into())
                .resolve(&doc)
                .is_err()
        );
        assert!(
            Selector::CommandMarker("all".into())
                .resolve(source)
                .is_err()
        );
    }

    #[test]
    fn invalid_marker_output_is_rejected() {
        for output in [
            "{}",
            r#"[["",0,2]]"#,
            r#"[["x\n",0,2]]"#,
            r#"[["x",0,2],["x",0,2]]"#,
            r#"[["x",2,2]]"#,
            r#"[["x",0,3]]"#,
            r#"[["x",1,2]]"#,
        ] {
            assert!(with_command_markers("β", output).is_err(), "{output}");
        }
        assert!(with_command_markers("", "[]").is_ok());
    }
}
