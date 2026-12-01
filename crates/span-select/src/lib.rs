//! Select, extract, and re-anchor ranges of text documents.
//!
//! A [`Selector`] names a part of a document independent of its exact byte offsets:
//!
//! | Selector | Selects |
//! |----------|---------|
//! | `Lines("40-58")` | lines 40 to 58 (1-based, inclusive) |
//! | `Heading("## Impact")` | a Markdown section: the heading line up to the next heading of the same or higher level |
//! | `JsonPointer`, `JsonlPointer`, `YamlPointer`, `TomlPointer` | a value at an RFC 6901 pointer |
//! | `XPath`, `Css` | an XML node or HTML element |
//! | `Csv`, `Tsv` | a record, consecutive records, or a single field |
//! | `TextFragment` | a uniquely matching excerpt of source text |
//! | `Marker("intro")` | lines between `span:intro` and `/span:intro` markers (any comment syntax) |
//! | `CommandMarker("Parser::parse")` | the byte range recorded for a command-produced marker |
//! | `Whole` | the whole document |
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

mod command_markers;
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

pub use command_markers::with_command_markers;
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
    /// A command marker index is missing or malformed.
    #[error("command markers: {0}")]
    CommandMarkers(String),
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

/// Names a part of a document.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(rename_all = "snake_case", deny_unknown_fields)
)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub enum Selector {
    /// The whole document.
    Whole(#[cfg_attr(feature = "schemars", schemars(with = "WholeFlag"))] bool),
    /// A 1-based inclusive line range.
    Lines(LineRange),
    /// A Markdown section by heading text. Leading `#`s, if given, also constrain the level.
    Heading(String),
    /// An RFC 6901 JSON Pointer.
    JsonPointer(String),
    /// An RFC 6901 pointer into JSON Lines, treated as an array of nonblank records.
    JsonlPointer(String),
    /// An RFC 6901 pointer into a JSON-compatible YAML document.
    YamlPointer(String),
    /// An RFC 6901 pointer into a TOML document.
    TomlPointer(String),
    /// An `XPath` 1.0 expression selecting one XML node with a source range.
    #[cfg_attr(feature = "serde", serde(rename = "xpath"))]
    #[cfg_attr(feature = "schemars", schemars(rename = "xpath"))]
    XPath(String),
    /// A CSS selector matching one source-backed HTML element.
    Css(String),
    /// A CSV fragment: `row=2`, `row=2-4`, or `cell=2,3`.
    Csv(String),
    /// A TSV fragment with the same coordinates as CSV and tab-separated fields.
    Tsv(String),
    /// A percent-encoded text directive matching one excerpt of the source.
    TextFragment(String),
    /// Lines between a `span:NAME` marker line and a `/span:NAME` marker line.
    Marker(String),
    /// A named byte range in a document produced with command markers.
    CommandMarker(String),
}

#[cfg(feature = "schemars")]
#[derive(schemars::JsonSchema)]
#[schemars(description = "Must be `true`.")]
#[allow(dead_code)]
struct WholeFlag(#[schemars(extend("const" = true))] bool);

impl fmt::Display for Selector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Whole(_) => f.write_str("whole"),
            Self::Lines(r) => write!(f, "lines={r}"),
            Self::Heading(h) => write!(f, "heading={h}"),
            Self::JsonPointer(p) => write!(f, "json_pointer={p}"),
            Self::JsonlPointer(p) => write!(f, "jsonl_pointer={p}"),
            Self::YamlPointer(p) => write!(f, "yaml_pointer={p}"),
            Self::TomlPointer(p) => write!(f, "toml_pointer={p}"),
            Self::XPath(q) => write!(f, "xpath={q}"),
            Self::Css(q) => write!(f, "css={q}"),
            Self::Csv(q) => write!(f, "csv={q}"),
            Self::Tsv(q) => write!(f, "tsv={q}"),
            Self::TextFragment(q) => write!(f, "text_fragment={q}"),
            Self::Marker(m) => write!(f, "marker={m}"),
            Self::CommandMarker(m) => write!(f, "command_marker={m}"),
        }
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
            (Self::XPath(_) | Self::Css(_) | Self::TextFragment(_), None) => Cow::Borrowed(source),
            (Self::JsonPointer(_), None) => serde_json::from_str::<serde_json::Value>(source)
                .map_or_else(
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
            Self::Whole(_) => Ok(bytes(0..text.len())),
            Self::Lines(range) => lines::resolve(text, *range).map(raw),
            Self::Heading(heading) => markdown::resolve(text, heading).map(raw),
            Self::JsonPointer(pointer) => json::resolve(text, pointer).map(bytes),
            Self::JsonlPointer(pointer) => structured::jsonl(text, pointer).map(canonical),
            #[cfg(feature = "yaml")]
            Self::YamlPointer(pointer) => yaml::resolve(text, pointer).map(canonical),
            #[cfg(not(feature = "yaml"))]
            Self::YamlPointer(_) => Err(SelectError::FeatureDisabled("yaml")),
            Self::TomlPointer(pointer) => structured::toml(text, pointer).map(canonical),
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
            Self::TextFragment(query) => text_fragment::resolve(text, query).map(bytes),
            Self::Marker(name) => marker::resolve(text, name).map(raw),
            Self::CommandMarker(name) => command_markers::resolve(text, name).map(raw),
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
