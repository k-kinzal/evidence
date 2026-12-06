//! Select, extract, and re-anchor ranges of text documents.
//!
//! A [`Selector`] names a part of a document independent of its exact byte offsets:
//!
//! | Selector | Selects |
//! |----------|---------|
//! | `Lines("40-58")` | lines 40 to 58 (1-based, inclusive) |
//! | `Heading("## Impact")` | a Markdown section: the heading line up to the next heading of the same or higher level |
//! | `Json`, `Jsonl`, `Yaml`, `Toml` | a value at an RFC 6901 pointer |
//! | `XPath`, `Css` | an XML node or HTML element |
//! | `Csv`, `Tsv` | a record, consecutive records, or a single field |
//! | `Text` | a uniquely matching excerpt of source text |
//! | `Marker("intro")` | lines between `span:intro` and `/span:intro` markers (any comment syntax) |
//!
//! Resolving a selector against a text yields a [`Span`] (byte range + line range).
//! [`find_unique`] re-anchors previously selected content after a document was edited, and
//! [`Coverage`] computes per-line status from a set of spans.
//!
//! ```
//! use span_select::Selector;
//!
//! let doc = "# Title\n\n## Impact\nhigh\n\n## Next\nlow\n";
//! let sel: Selector = Selector::Heading("## Impact".into());
//! assert_eq!(sel.extract(doc).unwrap(), "## Impact\nhigh\n\n");
//! assert_eq!(sel.resolve(doc).unwrap().lines, 3..=5);
//! ```
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod coverage;
mod delimited;
mod json;
mod lines;
mod markdown;
mod marker;
#[cfg(any(feature = "xml", feature = "html"))]
mod markup;
mod structured;
mod text_fragment;
#[cfg(feature = "yaml")]
mod yaml;

use std::borrow::Cow;
use std::fmt;
use std::ops::{Range, RangeInclusive};
use std::str::FromStr;

pub use coverage::{Coverage, CoverageLine, Segment};
pub use delimited::delimited_records;
pub use lines::LineIndex;
pub use markdown::markdown_outline;

/// Errors returned when a selector cannot be resolved.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum SelectError {
    /// This build omits the parser needed by the selector.
    #[error("selector requires the {0} feature")]
    FeatureDisabled(&'static str),
    /// Line range outside the document.
    #[error("lines {start}-{end} are out of range (document has {len} lines)")]
    LinesOutOfRange {
        /// First requested line.
        start: usize,
        /// Last requested line.
        end: usize,
        /// Number of lines in the document.
        len: usize,
    },
    /// No heading matched.
    #[error(
        "heading `{0}` not found (use the rendered heading text, without inline Markdown markup)"
    )]
    HeadingNotFound(String),
    /// More than one heading matched.
    #[error("heading `{0}` is ambiguous ({1} matches)")]
    HeadingAmbiguous(String, usize),
    /// The document is not valid JSON.
    #[error("invalid JSON at byte {offset}: {message}")]
    InvalidJson {
        /// Byte offset of the error.
        offset: usize,
        /// Description.
        message: &'static str,
    },
    /// The RFC 6901 pointer is syntactically invalid.
    #[error("invalid JSON pointer `{0}`")]
    InvalidPointer(String),
    /// The pointer does not exist in the document.
    #[error("JSON pointer `{0}` not found")]
    PointerNotFound(String),
    /// The input cannot be interpreted in the format required by the selector.
    #[error("invalid {0} document: {1}")]
    InvalidDocument(&'static str, String),
    /// A format-specific selector is malformed or returns the wrong type.
    #[error("invalid {0} selection: {1}")]
    InvalidSelection(&'static str, String),
    /// A selector matched no part.
    #[error("{0} selection `{1}` did not match")]
    NoMatch(&'static str, String),
    /// A selector matched more than one part.
    #[error("{0} selection `{1}` is ambiguous")]
    AmbiguousSelection(&'static str, String),
    /// The selected part does not correspond to one contiguous source range.
    #[error("{0} selection `{1}` has no contiguous source range")]
    NoSourceRange(&'static str, String),
    /// A marker pair is missing or malformed.
    #[error("marker `{0}`: {1}")]
    Marker(String, &'static str),
    /// Content searched by [`find_unique`] does not occur.
    #[error("content not found")]
    ContentNotFound,
    /// Content searched by [`find_unique`] occurs more than once.
    #[error("content is ambiguous ({0} matches)")]
    ContentAmbiguous(usize),
}

/// A 1-based, inclusive line range such as `40-58` or `7`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LineRange {
    /// First line (1-based).
    pub start: usize,
    /// Last line (inclusive).
    pub end: usize,
}

impl LineRange {
    /// Creates a range; returns `None` if `start` is 0 or `end < start`.
    pub fn new(start: usize, end: usize) -> Option<Self> {
        (start >= 1 && end >= start).then_some(Self { start, end })
    }
}

impl fmt::Display for LineRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.start == self.end {
            write!(f, "{}", self.start)
        } else {
            write!(f, "{}-{}", self.start, self.end)
        }
    }
}

/// Error parsing a [`LineRange`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid line range `{0}`: expected `N` or `START-END` with 1 <= START <= END")]
pub struct ParseLineRangeError(String);

impl FromStr for LineRange {
    type Err = ParseLineRangeError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let err = || ParseLineRangeError(s.to_owned());
        let (a, b) = s.split_once('-').unwrap_or((s, s));
        let start = a.trim().parse().map_err(|_| err())?;
        let end = b.trim().parse().map_err(|_| err())?;
        Self::new(start, end).ok_or_else(err)
    }
}

#[cfg(feature = "serde")]
impl serde::Serialize for LineRange {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for LineRange {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        #[serde(untagged)]
        enum Repr {
            Num(usize),
            Text(String),
        }
        match Repr::deserialize(deserializer)? {
            Repr::Num(n) => {
                Self::new(n, n).ok_or_else(|| serde::de::Error::custom("line numbers start at 1"))
            }
            Repr::Text(s) => s.parse().map_err(serde::de::Error::custom),
        }
    }
}

#[cfg(feature = "schemars")]
impl schemars::JsonSchema for LineRange {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "LineRange".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "description": "1-based inclusive line range: `N` or `START-END`.",
            "anyOf": [
                { "type": "string", "pattern": "^\\s*[1-9][0-9]*\\s*(-\\s*[1-9][0-9]*\\s*)?$" },
                { "type": "integer", "minimum": 1 }
            ]
        })
    }
}

/// Error parsing a shorthand [`Selector`] string.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid selector `{0}`: {1}")]
pub struct ParseSelectorError(String, String);

/// Names a part of a document.
///
/// Accepts either shorthand `<kind>:<value>` strings (for example `"lines:40-58"`,
/// `"heading:## Impact"`, `"json:/a/0"`) or single-key object notation
/// (`{ lines = "40-58" }`, `{ json = "/a/0" }`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Selector {
    /// A 1-based inclusive line range.
    Lines(LineRange),
    /// A Markdown section by heading text. Leading `#`s, if given, also constrain the level.
    Heading(String),
    /// An RFC 6901 JSON Pointer.
    Json(String),
    /// An RFC 6901 pointer into JSON Lines, treated as an array of nonblank records.
    Jsonl(String),
    /// An RFC 6901 pointer into a JSON-compatible YAML document.
    Yaml(String),
    /// An RFC 6901 pointer into a TOML document.
    Toml(String),
    /// An `XPath` 1.0 expression selecting one XML node with a source range.
    XPath(String),
    /// A CSS selector matching one source-backed HTML element.
    Css(String),
    /// A CSV fragment: `row=2`, `row=2-4`, or `cell=2,3`.
    Csv(String),
    /// A TSV fragment with the same coordinates as CSV and tab-separated fields.
    Tsv(String),
    /// A percent-encoded text directive matching one excerpt of the source.
    Text(String),
    /// Lines between a `span:NAME` marker line and a `/span:NAME` marker line.
    Marker(String),
}

impl FromStr for Selector {
    type Err = ParseSelectorError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let Some((kind, value)) = s.split_once(':') else {
            return Err(ParseSelectorError(
                s.to_owned(),
                "expected `<kind>:<value>` (for example `lines:1-10`, `heading:## Intro`, `json:/a`)"
                    .into(),
            ));
        };
        match kind {
            "lines" => value
                .parse()
                .map(Self::Lines)
                .map_err(|e| ParseSelectorError(s.to_owned(), e.to_string())),
            "heading" => Ok(Self::Heading(value.to_owned())),
            "json" => Ok(Self::Json(value.to_owned())),
            "jsonl" => Ok(Self::Jsonl(value.to_owned())),
            "yaml" => Ok(Self::Yaml(value.to_owned())),
            "toml" => Ok(Self::Toml(value.to_owned())),
            "xpath" => Ok(Self::XPath(value.to_owned())),
            "css" => Ok(Self::Css(value.to_owned())),
            "csv" => Ok(Self::Csv(value.to_owned())),
            "tsv" => Ok(Self::Tsv(value.to_owned())),
            "text" => Ok(Self::Text(value.to_owned())),
            "marker" => Ok(Self::Marker(value.to_owned())),
            other => Err(ParseSelectorError(
                s.to_owned(),
                format!("unknown selector kind `{other}`"),
            )),
        }
    }
}

impl fmt::Display for Selector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lines(r) => write!(f, "lines:{r}"),
            Self::Heading(h) => write!(f, "heading:{h}"),
            Self::Json(p) => write!(f, "json:{p}"),
            Self::Jsonl(p) => write!(f, "jsonl:{p}"),
            Self::Yaml(p) => write!(f, "yaml:{p}"),
            Self::Toml(p) => write!(f, "toml:{p}"),
            Self::XPath(q) => write!(f, "xpath:{q}"),
            Self::Css(q) => write!(f, "css:{q}"),
            Self::Csv(q) => write!(f, "csv:{q}"),
            Self::Tsv(q) => write!(f, "tsv:{q}"),
            Self::Text(q) => write!(f, "text:{q}"),
            Self::Marker(m) => write!(f, "marker:{m}"),
        }
    }
}

#[cfg(feature = "serde")]
#[derive(serde::Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum SelectorObject {
    /// A 1-based inclusive line range.
    Lines(LineRange),
    /// A Markdown section by heading text. Leading `#`s, if given, also constrain the level.
    Heading(String),
    /// An RFC 6901 JSON Pointer.
    Json(String),
    /// An RFC 6901 pointer into JSON Lines, treated as an array of nonblank records.
    Jsonl(String),
    /// An RFC 6901 pointer into a JSON-compatible YAML document.
    Yaml(String),
    /// An RFC 6901 pointer into a TOML document.
    Toml(String),
    /// An `XPath` 1.0 expression selecting one XML node with a source range.
    #[serde(rename = "xpath")]
    #[cfg_attr(feature = "schemars", schemars(rename = "xpath"))]
    XPath(String),
    /// A CSS selector matching one source-backed HTML element.
    Css(String),
    /// A CSV fragment: `row=2`, `row=2-4`, or `cell=2,3`.
    Csv(String),
    /// A TSV fragment with the same coordinates as CSV and tab-separated fields.
    Tsv(String),
    /// A percent-encoded text directive matching one excerpt of the source.
    Text(String),
    /// Lines between a `span:NAME` marker line and a `/span:NAME` marker line.
    Marker(String),
}

#[cfg(feature = "serde")]
impl From<SelectorObject> for Selector {
    fn from(object: SelectorObject) -> Self {
        match object {
            SelectorObject::Lines(v) => Self::Lines(v),
            SelectorObject::Heading(v) => Self::Heading(v),
            SelectorObject::Json(v) => Self::Json(v),
            SelectorObject::Jsonl(v) => Self::Jsonl(v),
            SelectorObject::Yaml(v) => Self::Yaml(v),
            SelectorObject::Toml(v) => Self::Toml(v),
            SelectorObject::XPath(v) => Self::XPath(v),
            SelectorObject::Css(v) => Self::Css(v),
            SelectorObject::Csv(v) => Self::Csv(v),
            SelectorObject::Tsv(v) => Self::Tsv(v),
            SelectorObject::Text(v) => Self::Text(v),
            SelectorObject::Marker(v) => Self::Marker(v),
        }
    }
}

#[cfg(feature = "serde")]
impl serde::Serialize for Selector {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for Selector {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct SelectorVisitor;

        impl<'de> serde::de::Visitor<'de> for SelectorVisitor {
            type Value = Selector;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a selector string (`<kind>:<value>`) or single-key selector table")
            }

            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
                value.parse().map_err(E::custom)
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                map: A,
            ) -> Result<Self::Value, A::Error> {
                let obj = <SelectorObject as serde::Deserialize>::deserialize(
                    serde::de::value::MapAccessDeserializer::new(map),
                )?;
                Ok(obj.into())
            }
        }

        deserializer.deserialize_any(SelectorVisitor)
    }
}

#[cfg(feature = "schemars")]
impl schemars::JsonSchema for Selector {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Selector".into()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let object = generator.subschema_for::<SelectorObject>();
        schemars::json_schema!({
            "description": "Names a part of a document: shorthand `<kind>:<value>` string or single-key object.",
            "anyOf": [
                {
                    "type": "string",
                    "description": "Shorthand selector (`lines:10-20`, `heading:## Title`, `json:/a/0`, `marker:name`, …).",
                    "pattern": "^(lines:\\s*[1-9][0-9]*\\s*(-\\s*[1-9][0-9]*\\s*)?|(heading|xpath|css|csv|tsv|text|marker):.+|(json|jsonl|yaml|toml):.*)$"
                },
                object
            ]
        })
    }
}

/// A resolved part of a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    /// Byte range in the document.
    pub bytes: Range<usize>,
    /// 1-based inclusive line range. Empty documents yield `1..=1`.
    pub lines: RangeInclusive<usize>,
}

impl Span {
    /// Builds a span from a byte range, computing its lines.
    pub fn from_bytes(text: &str, bytes: Range<usize>) -> Self {
        Self::from_index(&LineIndex::new(text), bytes)
    }

    fn from_index(index: &LineIndex, bytes: Range<usize>) -> Self {
        let first = index.line_of(bytes.start);
        let last_byte = if bytes.end > bytes.start {
            bytes.end - 1
        } else {
            bytes.start
        };
        let last = index.line_of(last_byte).max(first);
        Self {
            bytes,
            lines: first..=last,
        }
    }

    /// The selected text.
    pub fn text<'a>(&self, doc: &'a str) -> &'a str {
        &doc[self.bytes.clone()]
    }
}

/// Parsed heading and line indexes shared by selectors during one inspection.
#[derive(Debug, Default)]
pub struct SelectionCache {
    documents: std::cell::RefCell<std::collections::VecDeque<IndexedText>>,
}

#[derive(Debug)]
struct IndexedText {
    text: Box<str>,
    lines: LineIndex,
    headings: std::cell::OnceCell<Vec<markdown::Heading>>,
}

impl SelectionCache {
    /// Resolve against the exact text, reusing its syntax index across queries.
    pub fn select<'a>(
        &self,
        selector: &Selector,
        text: &'a str,
    ) -> Result<(Span, std::borrow::Cow<'a, str>), SelectError> {
        if !matches!(selector, Selector::Heading(_) | Selector::Lines(_))
            || text.len() > 4 * 1024 * 1024
        {
            return selector.resolve_with_content(text);
        }
        let mut documents = self.documents.borrow_mut();
        let pos = documents.iter().position(|doc| &*doc.text == text);
        let doc = pos
            .and_then(|i| documents.remove(i))
            .unwrap_or_else(|| IndexedText {
                text: text.into(),
                lines: LineIndex::new(text),
                headings: std::cell::OnceCell::default(),
            });
        let span = match selector {
            Selector::Heading(heading) => markdown::resolve_indexed(
                text,
                heading,
                doc.headings.get_or_init(|| markdown::headings(text)),
                &doc.lines,
            ),
            Selector::Lines(range) => lines::resolve_indexed(&doc.lines, *range),
            _ => unreachable!(),
        };
        if documents.len() >= 8 {
            documents.pop_back();
        }
        documents.push_front(doc);
        let span = span?;
        let content = span.text(text).trim_end();
        Ok((span, std::borrow::Cow::Borrowed(content)))
    }
}

impl Selector {
    /// Resolves the selector against `text`.
    pub fn resolve(&self, text: &str) -> Result<Span, SelectError> {
        self.part(text).map(|(span, _)| span)
    }

    /// Resolves the source span and returns the content used to compare selected parts.
    ///
    /// Structured values and tabular fields are compared in a canonical form. XML,
    /// HTML, and text directives compare exact source bytes. Other text selectors
    /// disregard trailing whitespace.
    pub fn resolve_with_content<'a>(
        &self,
        text: &'a str,
    ) -> Result<(Span, Cow<'a, str>), SelectError> {
        let (span, canonical) = self.part(text)?;
        let source = span.text(text);
        let content = match (self, canonical) {
            (_, Some(value)) => Cow::Owned(value),
            (Self::XPath(_) | Self::Css(_) | Self::Text(_), None) => Cow::Borrowed(source),
            (Self::Json(_), None) => serde_json::from_str::<serde_json::Value>(source).map_or_else(
                |_| Cow::Borrowed(source.trim_end()),
                |v| Cow::Owned(v.to_string()),
            ),
            (_, None) => Cow::Borrowed(source.trim_end()),
        };
        Ok((span, content))
    }

    fn part(&self, text: &str) -> Result<(Span, Option<String>), SelectError> {
        let raw = |span| (span, None);
        let bytes = |range| raw(Span::from_bytes(text, range));
        let canonical = |(range, content)| (Span::from_bytes(text, range), Some(content));
        match self {
            Self::Lines(range) => lines::resolve(text, *range).map(raw),
            Self::Heading(heading) => markdown::resolve(text, heading).map(raw),
            Self::Json(pointer) => json::resolve(text, pointer).map(bytes),
            Self::Jsonl(pointer) => structured::jsonl(text, pointer).map(canonical),
            #[cfg(feature = "yaml")]
            Self::Yaml(pointer) => yaml::resolve(text, pointer).map(canonical),
            #[cfg(not(feature = "yaml"))]
            Self::Yaml(_) => Err(SelectError::FeatureDisabled("yaml")),
            Self::Toml(pointer) => structured::toml(text, pointer).map(canonical),
            #[cfg(feature = "xml")]
            Self::XPath(query) => markup::xml(text, query).map(bytes),
            #[cfg(not(feature = "xml"))]
            Self::XPath(_) => Err(SelectError::FeatureDisabled("xml")),
            #[cfg(feature = "html")]
            Self::Css(query) => markup::html(text, query).map(bytes),
            #[cfg(not(feature = "html"))]
            Self::Css(_) => Err(SelectError::FeatureDisabled("html")),
            Self::Csv(query) => delimited::resolve(text, query, b',', "CSV").map(canonical),
            Self::Tsv(query) => delimited::resolve(text, query, b'\t', "TSV").map(canonical),
            Self::Text(query) => text_fragment::resolve(text, query).map(bytes),
            Self::Marker(name) => marker::resolve(text, name).map(raw),
        }
    }

    /// Resolves the selector and returns the selected text.
    pub fn extract<'a>(&self, text: &'a str) -> Result<&'a str, SelectError> {
        self.resolve(text).map(|span| span.text(text))
    }
}

/// Finds the single occurrence of `needle` in `text`.
///
/// Used to re-anchor a selection after the document was edited: store the selected content
/// when a claim is made, and later look for it again. Matching is exact first; if that fails,
/// lines are compared with surrounding whitespace trimmed.
pub fn find_unique(text: &str, needle: &str) -> Result<Span, SelectError> {
    if needle.is_empty() {
        return Err(SelectError::ContentNotFound);
    }
    let exact: Vec<usize> = text.match_indices(needle).map(|(i, _)| i).collect();
    match exact.as_slice() {
        [one] => return Ok(Span::from_bytes(text, *one..*one + needle.len())),
        [] => {}
        many => return Err(SelectError::ContentAmbiguous(many.len())),
    }
    // Whitespace-tolerant line matching.
    let wanted: Vec<&str> = needle.lines().map(str::trim).collect();
    let index = LineIndex::new(text);
    let doc: Vec<&str> = text.lines().map(str::trim).collect();
    if wanted.is_empty() || wanted.len() > doc.len() {
        return Err(SelectError::ContentNotFound);
    }
    let starts: Vec<usize> = (0..=doc.len() - wanted.len())
        .filter(|&i| doc[i..i + wanted.len()] == wanted[..])
        .collect();
    match starts.as_slice() {
        [start] => {
            let first = start + 1;
            let last = start + wanted.len();
            let bytes = index.line_range(first).start..index.line_range(last).end;
            Ok(Span {
                bytes,
                lines: first..=last,
            })
        }
        [] => Err(SelectError::ContentNotFound),
        many => Err(SelectError::ContentAmbiguous(many.len())),
    }
}

/// The examples in README.md are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
