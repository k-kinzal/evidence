#[cfg(test)]
use std::collections::BTreeMap;
#[cfg(test)]
use std::ops::RangeInclusive;

use evidence::format::Span;

/// One line of a [`LineCoverage`] calculation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CoverageLine<'a, S> {
    /// 1-based line number.
    pub(crate) number: usize,
    /// Line text without the trailing newline.
    pub(crate) text: &'a str,
    /// Status of the line: the highest-ranked status of all spans covering it, or `None`.
    pub(crate) status: Option<S>,
    /// Whether the line is blank (blank lines are excluded from ratios).
    pub(crate) blank: bool,
}

/// A run of consecutive lines with the same status.
#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Segment<S> {
    /// Lines in the segment (1-based, inclusive).
    pub(crate) lines: RangeInclusive<usize>,
    /// Status shared by all lines (`None` = not covered by any span).
    pub(crate) status: Option<S>,
}

/// Per-line coverage of a document by a set of labelled spans.
///
/// `S` is any status type; when spans overlap, the greatest status (by `Ord`) wins.
#[derive(Debug, Clone)]
pub(crate) struct LineCoverage<'a, S> {
    lines: Vec<CoverageLine<'a, S>>,
}

impl<'a, S: Ord + Clone> LineCoverage<'a, S> {
    /// Computes coverage of `text` by `spans`.
    pub(crate) fn new(text: &'a str, spans: impl IntoIterator<Item = (Span, S)>) -> Self {
        let mut lines: Vec<CoverageLine<'a, S>> = text
            .lines()
            .enumerate()
            .map(|(i, t)| CoverageLine {
                number: i + 1,
                text: t,
                status: None,
                blank: t.trim().is_empty(),
            })
            .collect();
        for (span, status) in spans {
            for n in span.lines.clone() {
                if let Some(line) = lines.get_mut(n - 1)
                    && line.status.as_ref().is_none_or(|s| *s < status)
                {
                    line.status = Some(status.clone());
                }
            }
        }
        Self { lines }
    }

    /// All lines.
    pub(crate) fn lines(&self) -> &[CoverageLine<'a, S>] {
        &self.lines
    }

    /// Number of non-blank lines per status.
    #[cfg(test)]
    pub(crate) fn counts(&self) -> BTreeMap<Option<S>, usize> {
        let mut out = BTreeMap::new();
        for line in self.lines.iter().filter(|l| !l.blank) {
            *out.entry(line.status.clone()).or_insert(0) += 1;
        }
        out
    }

    /// Consecutive runs of equal status (blank lines join the surrounding run when possible).
    #[cfg(test)]
    pub(crate) fn segments(&self) -> Vec<Segment<S>> {
        let mut out: Vec<Segment<S>> = Vec::new();
        for line in &self.lines {
            match out.last_mut() {
                Some(seg) if seg.status == line.status || (line.blank && line.status.is_none()) => {
                    seg.lines = *seg.lines.start()..=line.number;
                }
                _ => out.push(Segment {
                    lines: line.number..=line.number,
                    status: line.status.clone(),
                }),
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::collections::BTreeMap;

    use evidence::format::Selector;

    use super::{LineCoverage, Segment};

    #[test]
    fn coverage_resolves_overlap_and_excludes_blank_lines() {
        let text = "first\nsecond\n \nlast\nopen\n";
        let low = Selector::Lines("1-4".parse().unwrap())
            .resolve(text)
            .unwrap();
        let high = Selector::Lines("2-3".parse().unwrap())
            .resolve(text)
            .unwrap();
        for spans in [[(low.clone(), 1), (high.clone(), 2)], [(high, 2), (low, 1)]] {
            let coverage = LineCoverage::new(text, spans);
            assert_eq!(
                coverage
                    .lines()
                    .iter()
                    .map(|l| (l.number, l.text, l.status, l.blank))
                    .collect::<Vec<_>>(),
                [
                    (1, "first", Some(1), false),
                    (2, "second", Some(2), false),
                    (3, " ", Some(2), true),
                    (4, "last", Some(1), false),
                    (5, "open", None, false),
                ],
            );
            assert_eq!(
                coverage.counts(),
                BTreeMap::from([(None, 1), (Some(1), 2), (Some(2), 1)])
            );
            assert_eq!(
                coverage.segments(),
                [
                    Segment {
                        lines: 1..=1,
                        status: Some(1)
                    },
                    Segment {
                        lines: 2..=3,
                        status: Some(2)
                    },
                    Segment {
                        lines: 4..=4,
                        status: Some(1)
                    },
                    Segment {
                        lines: 5..=5,
                        status: None
                    },
                ]
            );
        }
        let text = "a\n\nb\n\nc";
        let a = Selector::Lines("1".parse().unwrap()).resolve(text).unwrap();
        let b = Selector::Lines("3".parse().unwrap()).resolve(text).unwrap();
        let coverage = LineCoverage::new(text, [(a, 2), (b, 2)]);
        assert_eq!(
            coverage.segments(),
            [
                Segment {
                    lines: 1..=4,
                    status: Some(2)
                },
                Segment {
                    lines: 5..=5,
                    status: None
                }
            ]
        );
        for text in ["", "\n \t\n"] {
            let empty = LineCoverage::<u8>::new(text, []);
            assert!(empty.counts().is_empty());
        }
    }
}
