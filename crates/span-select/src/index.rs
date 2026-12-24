//! Locates many selectors in one document without reading it again for each of them.

use std::collections::HashMap;
use std::ops::Range;

use crate::{LineIndex, SelectError, Selector, delimited, json, lines};

/// Byte ranges by canonical RFC 6901 pointer.
type Values = HashMap<String, Range<usize>>;

/// Finds the byte ranges of selectors in one text.
///
/// Line, JSON, JSON Lines, CSV, and TSV selectors share an index built on first use. The others
/// read the text each time. Every range equals the one [`Selector::resolve`] finds.
#[derive(Debug)]
pub struct RangeIndex<'a> {
    text: &'a str,
    lines: Option<LineIndex>,
    json: Option<Result<Values, SelectError>>,
    jsonl: Option<Result<Values, SelectError>>,
    csv: Option<Result<delimited::Table, SelectError>>,
    tsv: Option<Result<delimited::Table, SelectError>>,
}

impl<'a> RangeIndex<'a> {
    /// Starts an index of `text`.
    pub fn new(text: &'a str) -> Self {
        Self {
            text,
            lines: None,
            json: None,
            jsonl: None,
            csv: None,
            tsv: None,
        }
    }

    /// The byte range `selector` names.
    ///
    /// # Errors
    /// Fails when [`Selector::resolve`] does.
    pub fn bytes(&mut self, selector: &Selector) -> Result<Range<usize>, SelectError> {
        let text = self.text;
        match selector {
            Selector::Lines(range) => {
                let index = self.lines.get_or_insert_with(|| LineIndex::new(text));
                lines::resolve_indexed(index, *range).map(|span| span.bytes)
            }
            Selector::Json(pointer) => {
                find(self.json.get_or_insert_with(|| json::index(text)), pointer)
            }
            Selector::Jsonl(pointer) => {
                let index = self.jsonl.get_or_insert_with(|| records(text));
                find(index, pointer)
            }
            Selector::Csv(query) => self
                .csv
                .get_or_insert_with(|| delimited::Table::read(text, b',', "CSV"))
                .as_ref()
                .map_err(Clone::clone)?
                .find(query),
            Selector::Tsv(query) => self
                .tsv
                .get_or_insert_with(|| delimited::Table::read(text, b'\t', "TSV"))
                .as_ref()
                .map_err(Clone::clone)?
                .find(query),
            _ => selector.resolve(text).map(|span| span.bytes),
        }
    }
}

fn find(index: &Result<Values, SelectError>, pointer: &str) -> Result<Range<usize>, SelectError> {
    // An invalid pointer is reported as such rather than as a missing value.
    json::tokens(pointer)?;
    index
        .as_ref()
        .map_err(Clone::clone)?
        .get(pointer)
        .cloned()
        .ok_or_else(|| SelectError::PointerNotFound(pointer.to_owned()))
}

/// The values of a JSON Lines stream, addressed as an array of its nonblank records.
fn records(text: &str) -> Result<Values, SelectError> {
    let mut out = Values::from([(String::new(), 0..text.len())]);
    let (mut offset, mut record) = (0, 0_usize);
    for (line, raw) in text.split_inclusive('\n').enumerate() {
        if !raw.trim().is_empty() {
            let values = json::index(raw).map_err(|e| {
                SelectError::InvalidDocument("JSON Lines", format!("line {}: {e}", line + 1))
            })?;
            out.extend(values.into_iter().map(|(pointer, bytes)| {
                (
                    format!("/{record}{pointer}"),
                    offset + bytes.start..offset + bytes.end,
                )
            }));
            record += 1;
        }
        offset += raw.len();
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_range_equals_the_one_a_single_selector_resolves_to() {
        let json =
            "{\"a\": [ {\"x/y\": 1, \"m~n\": [true, {}]}, \"s\"],\n \"\": null, \"0\": 2 }\n";
        let jsonl = "{\"a\": [1, 2]}\n\n [3] \n\"é\"";
        let csv = "name,note\n\nacme,\"a,\nb\"\nbolt,\n";
        for (text, selectors) in [
            (
                json,
                &[
                    "json:",
                    "json:/a",
                    "json:/a/0",
                    "json:/a/0/x~1y",
                    "json:/a/0/m~0n/1",
                    "json:/a/1",
                    "json:/",
                    "json:/0",
                    "json:/a/2",
                    "json:/a/01",
                    "json:/a/~2",
                    "json:a",
                    "lines:2",
                    "lines:3",
                    "text:#:~:text=null",
                    "csv:row=1",
                ][..],
            ),
            (
                jsonl,
                &[
                    "jsonl:",
                    "jsonl:/0/a/1",
                    "jsonl:/1",
                    "jsonl:/1/0",
                    "jsonl:/2",
                    "jsonl:/3",
                ],
            ),
            (
                csv,
                &[
                    "csv:row=1",
                    "csv:row=2-3",
                    "csv:cell=2,2",
                    "csv:cell=3,2",
                    "csv:cell=3,3",
                    "csv:row=3-4",
                    "csv:row=0",
                    "tsv:row=1",
                    "json:/a",
                ],
            ),
            ("a,b\nc\n", &["csv:row=1"]),
            ("{\"a\":1,\"a\":2}", &["json:/a"]),
            ("[1] 2", &["json:/0", "jsonl:/0"]),
        ] {
            let mut index = RangeIndex::new(text);
            for selector in selectors {
                let parsed: Selector = selector.parse().unwrap();
                assert_eq!(
                    index.bytes(&parsed).ok(),
                    parsed.resolve(text).ok().map(|span| span.bytes),
                    "{selector} in {text:?}"
                );
            }
        }
    }
}
