//! Contiguous CSV and TSV fragments using one-based logical record and field indices.

use std::ops::Range;

use crate::SelectError;

type Field = (Range<usize>, String);
type Record = (Range<usize>, Vec<Field>);

enum Fragment {
    Rows(usize, usize),
    Cell(usize, usize),
}

fn position(text: &str) -> Option<usize> {
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse::<usize>().ok().filter(|&n| n > 0)
}

fn fragment(text: &str) -> Option<Fragment> {
    let (kind, content) = text.strip_prefix('#').unwrap_or(text).split_once('=')?;
    match kind {
        "row" => {
            let (first, last) = content.split_once('-').unwrap_or((content, content));
            let first = position(first)?;
            let last = position(last)?;
            (first <= last).then_some(Fragment::Rows(first, last))
        }
        "cell" => {
            let (row, column) = content.split_once(',')?;
            Some(Fragment::Cell(position(row)?, position(column)?))
        }
        _ => None,
    }
}

struct Records<'a> {
    text: &'a str,
    delimiter: u8,
    format: &'static str,
    pos: usize,
}

impl<'a> Records<'a> {
    fn new(text: &'a str, delimiter: u8, format: &'static str) -> Self {
        Self {
            text,
            delimiter,
            format,
            pos: if text.starts_with('\u{feff}') { 3 } else { 0 },
        }
    }
}

/// Parses records using the same quoting and record boundaries as the CSV and TSV selectors.
/// Pass `b','` for CSV or `b'\t'` for TSV. Empty lines are skipped.
pub fn delimited_records(text: &str, delimiter: u8) -> Result<Vec<Vec<String>>, SelectError> {
    if !matches!(delimiter, b',' | b'\t') {
        return Err(SelectError::InvalidDocument(
            "delimited",
            "expected a comma or tab delimiter".into(),
        ));
    }
    let mut records = Records::new(text, delimiter, "delimited");
    let mut rows = Vec::new();
    while let Some((_, fields)) = records.record()? {
        rows.push(fields.into_iter().map(|(_, value)| value).collect());
    }
    Ok(rows)
}

impl Records<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.pos).copied()
    }

    fn invalid(&self, message: &str) -> SelectError {
        SelectError::InvalidDocument(self.format, format!("byte {}: {message}", self.pos))
    }

    fn line_end(&mut self) -> Result<(), SelectError> {
        let cr = self.peek() == Some(b'\r');
        self.pos += 1;
        if cr {
            if self.peek() != Some(b'\n') {
                return Err(self.invalid("expected LF after CR"));
            }
            self.pos += 1;
        }
        Ok(())
    }

    fn field(&mut self) -> Result<Field, SelectError> {
        let start = self.pos;
        if self.peek() == Some(b'"') {
            self.pos += 1;
            let mut value = String::new();
            loop {
                let Some(relative) = self.text[self.pos..].find('"') else {
                    return Err(self.invalid("unterminated quoted field"));
                };
                let end = self.pos + relative;
                value.push_str(&self.text[self.pos..end]);
                self.pos = end + 1;
                if self.peek() != Some(b'"') {
                    return Ok((start..self.pos, value));
                }
                value.push('"');
                self.pos += 1;
            }
        }
        while let Some(b) = self.peek() {
            if matches!(b, b'\r' | b'\n') || b == self.delimiter {
                break;
            }
            if b == b'"' {
                return Err(self.invalid("quote in unquoted field"));
            }
            self.pos += 1;
        }
        Ok((start..self.pos, self.text[start..self.pos].into()))
    }

    fn record(&mut self) -> Result<Option<Record>, SelectError> {
        while matches!(self.peek(), Some(b'\r' | b'\n')) {
            self.line_end()?;
        }
        let start = self.pos;
        if start == self.text.len() {
            return Ok(None);
        }
        let mut fields = Vec::new();
        loop {
            fields.push(self.field()?);
            let end = self.pos;
            match self.peek() {
                Some(b) if b == self.delimiter => self.pos += 1,
                Some(b'\r' | b'\n') => {
                    self.line_end()?;
                    return Ok(Some((start..end, fields)));
                }
                None => return Ok(Some((start..end, fields))),
                _ => return Err(self.invalid("expected delimiter or end of record")),
            }
        }
    }
}

pub(crate) fn resolve(
    text: &str,
    query: &str,
    delimiter: u8,
    format: &'static str,
) -> Result<(Range<usize>, String), SelectError> {
    let fragment =
        fragment(query).ok_or_else(|| SelectError::InvalidSelection(format, query.into()))?;
    let mut records = Records::new(text, delimiter, format);
    let mut row = 0;
    let mut width = None;
    let mut rows = Vec::new();
    let mut start = 0;
    let mut selected = None;
    while let Some((bytes, fields)) = records.record()? {
        row += 1;
        if *width.get_or_insert(fields.len()) != fields.len() {
            return Err(records.invalid("records have different numbers of fields"));
        }
        match fragment {
            Fragment::Rows(first, last) if (first..=last).contains(&row) => {
                if row == first {
                    start = bytes.start;
                }
                rows.push(
                    fields
                        .into_iter()
                        .map(|(_, value)| value)
                        .collect::<Vec<_>>(),
                );
                if row == last {
                    let content = serde_json::json!(rows).to_string();
                    selected = Some((start..bytes.end, content));
                }
            }
            Fragment::Cell(target, column) if row == target => {
                selected = fields
                    .into_iter()
                    .nth(column - 1)
                    .map(|(bytes, value)| (bytes, serde_json::Value::String(value).to_string()));
            }
            _ => {}
        }
    }
    selected.ok_or_else(|| SelectError::NoMatch(format, query.into()))
}

/// Source ranges of every record and field.
#[derive(Debug)]
pub(crate) struct Table {
    format: &'static str,
    records: Vec<(Range<usize>, Vec<Range<usize>>)>,
}

impl Table {
    pub(crate) fn read(
        text: &str,
        delimiter: u8,
        format: &'static str,
    ) -> Result<Self, SelectError> {
        let mut source = Records::new(text, delimiter, format);
        let mut records: Vec<(Range<usize>, Vec<Range<usize>>)> = Vec::new();
        while let Some((bytes, fields)) = source.record()? {
            if records
                .first()
                .is_some_and(|(_, f)| f.len() != fields.len())
            {
                return Err(source.invalid("records have different numbers of fields"));
            }
            records.push((bytes, fields.into_iter().map(|(bytes, _)| bytes).collect()));
        }
        Ok(Self { format, records })
    }

    pub(crate) fn find(&self, query: &str) -> Result<Range<usize>, SelectError> {
        let fragment = fragment(query)
            .ok_or_else(|| SelectError::InvalidSelection(self.format, query.into()))?;
        match fragment {
            Fragment::Rows(first, last) => self
                .records
                .get(first - 1)
                .zip(self.records.get(last - 1))
                .map(|((first, _), (last, _))| first.start..last.end),
            Fragment::Cell(row, column) => self
                .records
                .get(row - 1)
                .and_then(|(_, fields)| fields.get(column - 1).cloned()),
        }
        .ok_or_else(|| SelectError::NoMatch(self.format, query.into()))
    }
}
