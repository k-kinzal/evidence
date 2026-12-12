use evidence::format::Span;

use crate::policy::CoveragePolicy;

/// One line of a [`LineCoverage`] calculation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CoverageLine<S> {
    /// 1-based line number.
    pub(crate) number: usize,
    /// Status of the line: the highest-ranked status of all spans covering it, or `None`.
    pub(crate) status: Option<S>,
    /// The highest-ranked status among spans that are narrow.
    pub(crate) narrow: Option<S>,
    /// Whether the line is blank (blank lines are excluded from ratios).
    pub(crate) blank: bool,
}

/// Per-line coverage of a document by a set of labelled spans.
///
/// `S` is any status type; when spans overlap, the greatest status (by `Ord`) wins.
#[derive(Debug, Clone)]
pub(crate) struct LineCoverage<S> {
    lines: Vec<CoverageLine<S>>,
    pub(crate) total: usize,
}

impl<S: Ord + Copy> LineCoverage<S> {
    pub(crate) fn from_text(text: &str) -> Self {
        let lines: Vec<_> = text
            .lines()
            .enumerate()
            .map(|(i, text)| CoverageLine {
                number: i + 1,
                status: None,
                narrow: None,
                blank: text.trim().is_empty(),
            })
            .collect();
        let total = lines.iter().filter(|line| !line.blank).count();
        Self { lines, total }
    }

    /// Count non-blank lines using the same convention for claims and citations.
    pub(crate) fn broad(&self, span: &Span, policy: &CoveragePolicy) -> Option<usize> {
        let count = span
            .lines
            .clone()
            .filter(|&n| self.lines.get(n - 1).is_some_and(|l| !l.blank))
            .count();
        policy.is_broad(count, self.total).then_some(count)
    }

    /// Record both the full and narrow coverage of a span. Overlaps are resolved
    /// separately, so a broad stale claim cannot hide a narrow matched claim.
    pub(crate) fn cover(
        &mut self,
        span: &Span,
        status: S,
        policy: &CoveragePolicy,
    ) -> Option<usize> {
        let broad = self.broad(span, policy);
        for n in span.lines.clone() {
            if let Some(line) = self.lines.get_mut(n - 1) {
                if line.status.as_ref().is_none_or(|s| *s < status) {
                    line.status = Some(status);
                }
                if broad.is_none() && line.narrow.as_ref().is_none_or(|s| *s < status) {
                    line.narrow = Some(status);
                }
            }
        }
        broad
    }

    /// All lines.
    pub(crate) fn lines(&self) -> &[CoverageLine<S>] {
        &self.lines
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use evidence::format::Selector;

    use super::{CoveragePolicy, LineCoverage};
    use crate::report::LineStatus::{Matched, Stale};

    #[test]
    fn coverage_resolves_overlap_and_excludes_blank_lines() {
        let text = "first\nsecond\n \nlast\nopen\n";
        let selection = |lines: &str| {
            Selector::Lines(lines.parse().unwrap())
                .resolve(text)
                .unwrap()
        };
        let broad = selection("1-4");
        let narrow = selection("2-3");
        let policy = CoveragePolicy {
            broad_min_lines: Some(4),
            broad_share: Some(0.5),
            ..CoveragePolicy::default()
        };
        for spans in [
            [(&broad, Stale), (&narrow, Matched)],
            [(&narrow, Matched), (&broad, Stale)],
        ] {
            let mut coverage = LineCoverage::from_text(text);
            for (span, status) in spans {
                coverage.cover(span, status, &policy);
            }
            assert_eq!(coverage.total, 4);
            assert_eq!(coverage.broad(&broad, &policy), Some(3));
            assert_eq!(coverage.broad(&selection("1-3"), &policy), None);
            assert_eq!(
                coverage
                    .lines()
                    .iter()
                    .map(|l| (l.number, l.status, l.narrow, l.blank))
                    .collect::<Vec<_>>(),
                [
                    (1, Some(Stale), None, false),
                    (2, Some(Stale), Some(Matched), false),
                    (3, Some(Stale), Some(Matched), true),
                    (4, Some(Stale), None, false),
                    (5, None, None, false),
                ],
            );
        }
        for text in ["", "\n \t\n"] {
            assert_eq!(LineCoverage::<u8>::from_text(text).total, 0);
        }
    }
}
