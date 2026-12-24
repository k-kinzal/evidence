//! How a run reports which parts of its output rest on which parts of its inputs.
//!
//! A command that names `{lineage}` writes the report, and Core checks that every part it names
//! exists. Whether the output really rests on those parts is the command's statement, like the
//! selection of an input: Core records it and cannot verify it.

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::Path;

use span_select::{LineIndex, LineRange, RangeIndex, Selector};

use crate::format::lineage::parse;
use crate::state::{ByteRange, Lineage, LineageLink};

/// A run record carries its lineage, and a record can hold 4 MiB.
const MAX_BYTES: u64 = 1024 * 1024;

/// A part of one version of a subject.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Area {
    Whole,
    /// Byte ranges in order, none of which overlap.
    Parts(Vec<ByteRange>),
}

impl Area {
    pub(crate) fn part(range: Range<usize>) -> Self {
        Self::Parts(vec![range.into()])
    }

    fn parts(ranges: Vec<ByteRange>) -> Self {
        Self::Parts(merged(ranges))
    }

    /// Whether both areas have something in common.
    pub(crate) fn meets(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Parts(a), Self::Parts(b)) => a.iter().any(|a| b.iter().any(|b| overlap(*a, *b))),
            _ => true,
        }
    }

    /// Adds `other`, and returns whether that made a difference.
    pub(crate) fn extend(&mut self, other: Self) -> bool {
        let next = match (&*self, other) {
            (Self::Whole, _) => return false,
            (Self::Parts(_), Self::Whole) => Self::Whole,
            (Self::Parts(a), Self::Parts(b)) => Self::parts(a.iter().copied().chain(b).collect()),
        };
        let changed = *self != next;
        *self = next;
        changed
    }

    /// What of this area lies within `selected`.
    pub(crate) fn within(&self, selected: &Self) -> Self {
        match (self, selected) {
            (_, Self::Whole) => self.clone(),
            (Self::Whole, _) => selected.clone(),
            (Self::Parts(a), Self::Parts(b)) => Self::parts(
                a.iter()
                    .flat_map(|a| b.iter().map(move |b| (*a, *b)))
                    .filter(|(a, b)| overlap(*a, *b))
                    .map(|(a, b)| ByteRange {
                        start: a.start.max(b.start),
                        end: a.end.min(b.end),
                    })
                    .collect(),
            ),
        }
    }

    /// The lines of `text` this area touches. `None` for the whole subject.
    pub(crate) fn lines(&self, text: &str) -> Option<Vec<LineRange>> {
        let Self::Parts(parts) = self else {
            return None;
        };
        let index = LineIndex::new(text);
        let mut lines: Vec<LineRange> = Vec::new();
        for &ByteRange { start, end } in parts {
            let first = index.line_of(start);
            let last = index.line_of(end.saturating_sub(1).max(start));
            match lines.last_mut() {
                Some(previous) if first <= previous.end + 1 => {
                    previous.end = previous.end.max(last);
                }
                _ => lines.extend(LineRange::new(first, last)),
            }
        }
        Some(lines)
    }
}

/// Compares bytes, since values that share a line are still different values. An empty range,
/// such as an empty field, meets whatever contains it.
fn overlap(a: ByteRange, b: ByteRange) -> bool {
    let within = |x: ByteRange, y: ByteRange| x.start == x.end && contains(y, x);
    a.start < b.end && b.start < a.end || within(a, b) || within(b, a)
}

fn contains(outer: ByteRange, inner: ByteRange) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

fn merged(mut ranges: Vec<ByteRange>) -> Vec<ByteRange> {
    ranges.sort_unstable();
    let mut out: Vec<ByteRange> = Vec::new();
    for range in ranges {
        match out.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => out.push(range),
        }
    }
    out
}

/// Text a lineage selects from, and the part of it the lineage may name.
pub(crate) struct Source {
    /// `None` for a directory or a binary file.
    pub(crate) text: Option<String>,
    /// The selector of the input in `from`.
    pub(crate) selected: Option<Selector>,
}

/// Reads the lineage a command wrote for `output` and locates every part it names.
pub(crate) fn read(
    path: &Path,
    output: Option<&str>,
    inputs: &BTreeMap<String, Source>,
) -> Result<Lineage, String> {
    let meta = std::fs::symlink_metadata(path)
        .map_err(|_| "the command did not write {lineage}".to_owned())?;
    if !meta.is_file() {
        return Err("{lineage} must be a regular file".into());
    }
    if meta.len() > MAX_BYTES {
        return Err(format!(
            "the lineage has {} bytes, more than the {MAX_BYTES} a record can carry; name larger parts",
            meta.len()
        ));
    }
    let text = std::fs::read_to_string(path).map_err(|e| format!("reading {{lineage}}: {e}"))?;
    let invalid = |message: String| format!("invalid lineage: {message}");
    let (header, entries) = parse(&text).map_err(invalid)?;

    let mut sources = BTreeMap::new();
    for (name, source) in inputs {
        let mut index = source.text.as_deref().map(RangeIndex::new);
        let selected = match &source.selected {
            Some(selector) => Some(locate(index.as_mut(), selector).map_err(invalid)?),
            None => None,
        };
        sources.insert(name.as_str(), (index, selected));
    }
    let unknown = |name: &str| format!("`{name}` is not an input of the command");
    if let Some(name) = header
        .complete
        .iter()
        .find(|name| !sources.contains_key(name.as_str()))
    {
        return Err(invalid(unknown(name)));
    }

    let mut output = output.map(RangeIndex::new);
    let mut links = Vec::with_capacity(entries.len());
    for (number, entry) in entries {
        let at_line = |message: String| invalid(format!("line {number}: {message}"));
        let at = match &entry.at {
            Some(selector) => Some(
                locate(output.as_mut(), selector)
                    .map_err(|e| at_line(format!("the output: {e}")))?,
            ),
            None => None,
        };
        let mut from: BTreeMap<String, Option<Vec<ByteRange>>> = BTreeMap::new();
        for ground in entry.from {
            let name = ground.input;
            let (index, selected) = sources
                .get_mut(name.as_str())
                .ok_or_else(|| at_line(unknown(&name)))?;
            let part = match &ground.at {
                Some(selector) => Some(
                    locate(index.as_mut(), selector)
                        .map_err(|e| at_line(format!("input `{name}`: {e}")))?,
                ),
                // Naming the input means what `from` selects of it.
                None => *selected,
            };
            if let (Some(part), Some(selected)) = (part, *selected)
                && !contains(selected, part)
            {
                return Err(at_line(format!(
                    "input `{name}`: the output rests on a part that `from` does not select"
                )));
            }
            let parts = from.entry(name).or_insert_with(|| Some(Vec::new()));
            match (parts.as_mut(), part) {
                (Some(parts), Some(part)) => parts.push(part),
                _ => *parts = None,
            }
        }
        links.push(LineageLink {
            at,
            from: from
                .into_iter()
                .map(|(name, parts)| (name, parts.map(merged)))
                .collect(),
        });
    }
    Ok(Lineage {
        complete: header.complete.into_iter().collect(),
        links,
    })
}

fn locate(index: Option<&mut RangeIndex<'_>>, selector: &Selector) -> Result<ByteRange, String> {
    index
        .ok_or("a directory or binary file has no parts to select")?
        .bytes(selector)
        .map(ByteRange::from)
        .map_err(|e| format!("{selector}: {e}"))
}

impl Lineage {
    /// The part of the output that rests on `area` of the input `name`, if any does.
    ///
    /// Whatever the command left open widens the result: an area it did not name entirely
    /// reaches the whole output unless the input is `complete`, and an area that reaches the
    /// output also reaches the lines the command did not describe.
    pub(crate) fn reached(&self, name: &str, area: &Area, output: Option<&str>) -> Option<Area> {
        let named = |link: &LineageLink| {
            link.from
                .get(name)
                .map(|parts| parts.clone().map_or(Area::Whole, Area::Parts))
        };
        if !self.complete.contains(name) {
            let mut all = Area::Parts(Vec::new());
            for part in self.links.iter().filter_map(named) {
                all.extend(part);
            }
            let covered = match (&all, area) {
                (Area::Whole, _) => true,
                (_, Area::Whole) => false,
                (Area::Parts(all), Area::Parts(area)) => {
                    area.iter().all(|a| all.iter().any(|b| contains(*b, *a)))
                }
            };
            if !covered {
                return Some(Area::Whole);
            }
        }
        let mut parts = Vec::new();
        let mut found = false;
        for link in &self.links {
            if named(link).is_some_and(|part| part.meets(area)) {
                found = true;
                match link.at {
                    Some(at) => parts.push(at),
                    None => return Some(Area::Whole),
                }
            }
        }
        if !found {
            return None;
        }
        let Some(output) = output else {
            return Some(Area::Whole);
        };
        parts.extend(self.undescribed(output));
        Some(Area::parts(parts))
    }

    /// Lines with a letter or digit that no link describes. Brackets and blank lines hold no
    /// value to describe.
    fn undescribed(&self, output: &str) -> Vec<ByteRange> {
        let described = merged(self.links.iter().filter_map(|link| link.at).collect());
        let mut next = 0;
        let mut offset = 0;
        let mut out = Vec::new();
        for line in output.split_inclusive('\n') {
            let range = ByteRange::from(offset..offset + line.len());
            offset = range.end;
            while described
                .get(next)
                .is_some_and(|d| d.end <= range.start && d.start < range.start)
            {
                next += 1;
            }
            if !described.get(next).is_some_and(|d| overlap(*d, range))
                && line.contains(char::is_alphanumeric)
            {
                out.push(range);
            }
        }
        out
    }
}
