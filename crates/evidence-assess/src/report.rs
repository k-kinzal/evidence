//! Coverage of subject ranges and inbound citations computed from the Evidence Graph.
//!
//! *Subject coverage* shows which lines of any pair's current version its evidence entries cover.
//! For a produced subject that is the adopted version, never a modified working file.
//! *Usage coverage* shows how much of a subject is cited by other pairs in the Evidence Graph.

use evidence::format::{ContentMode, ObjectId, RefVersion, Selector};
use evidence::{
    ClaimHealth, ClaimSelection, ClaimStatus, Error, Inspection, Pair, Project, Result,
};
use serde::Serialize;

use crate::coverage_config::{CoverageConfig, load as coverage_config};

/// Resolves evidence citations for `pair`.
pub fn claim_selections(inspect: &Inspection<'_>, pair: &Pair) -> Vec<ClaimSelection> {
    inspect.claims(pair)
}

/// Coverage status of a line, ordered by priority (the greatest wins where ranges overlap).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LineStatus {
    /// Inside no evidence declaration.
    Uncovered,
    /// Inside a matched evidence declaration.
    Matched,
    /// Inside a suspect evidence declaration.
    Suspect,
    /// Inside a stale (or never pinned) evidence declaration.
    Stale,
    /// Inside a broken evidence declaration.
    Broken,
}

impl From<ClaimHealth> for LineStatus {
    fn from(h: ClaimHealth) -> Self {
        match h {
            ClaimHealth::Matched => Self::Matched,
            ClaimHealth::Suspect => Self::Suspect,
            ClaimHealth::Stale => Self::Stale,
            ClaimHealth::Broken => Self::Broken,
        }
    }
}

impl LineStatus {
    /// Lowercase name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Uncovered => "uncovered",
            Self::Matched => "matched",
            Self::Suspect => "suspect",
            Self::Stale => "stale",
            Self::Broken => "broken",
        }
    }
}

/// A run of lines with the same status.
#[derive(Debug, Clone, Serialize)]
pub struct CoverageSegment {
    /// First line (1-based).
    pub start: usize,
    /// Last line (inclusive).
    pub end: usize,
    /// Status.
    pub status: LineStatus,
    /// Evidence entries covering these lines.
    pub claims: Vec<String>,
}

/// Line counts per status (blank lines excluded).
#[derive(Debug, Clone, Default, Serialize)]
pub struct CoverageCounts {
    /// Lines in matched entries.
    pub matched: usize,
    /// Lines in suspect entries.
    pub suspect: usize,
    /// Lines in stale entries.
    pub stale: usize,
    /// Lines in broken entries.
    pub broken: usize,
    /// Uncovered lines.
    pub uncovered: usize,
}

impl CoverageCounts {
    /// Non-blank lines.
    pub fn total(&self) -> usize {
        self.matched + self.suspect + self.stale + self.broken + self.uncovered
    }
}

/// Subject coverage of one pair.
#[derive(Debug, Clone, Serialize)]
pub struct CoverageReport {
    /// Evidence id.
    pub id: String,
    /// Whether the subject is editable or produced.
    pub content: ContentMode,
    /// Subject path relative to the root.
    pub subject: String,
    /// The version the coverage is about.
    pub snapshot: String,
    /// For a produced subject: the working file differs from the adopted version shown here.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub working_differs: bool,
    /// Share of non-blank lines in matched entries (0.0–1.0; 0 without lines).
    pub ratio: f64,
    /// `ratio` without broad entries.
    pub narrow_ratio: f64,
    /// Entries whose range is broad.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub broad: Vec<BroadRange>,
    /// Line counts.
    pub counts: CoverageCounts,
    /// Runs of lines.
    pub segments: Vec<CoverageSegment>,
    /// Evaluated evidence entries.
    pub claims: Vec<ClaimStatus>,
    /// Per-line status, for rendering (index 0 = line 1).
    pub lines: Vec<LineStatus>,
}

/// A claim range or a reference that selects a broad part of a file (`[extensions.assess.coverage]`).
#[derive(Debug, Clone, Serialize)]
pub struct BroadRange {
    /// The entry (`<id>#<claim>`).
    pub claim: String,
    /// The pair whose file the range is in (the entry's own pair for a subject range).
    pub target: String,
    /// Path inside a directory subject.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Lines (1-based, inclusive).
    pub lines: (usize, usize),
    /// Counted non-blank lines selected.
    pub selected: usize,
    /// Counted non-blank lines of the file.
    pub total: usize,
    /// `selected / total`.
    pub share: f64,
}

/// Counted (non-blank) lines of `range`.
fn counted(blank: &[bool], range: &std::ops::RangeInclusive<usize>) -> usize {
    range
        .clone()
        .filter(|l| !blank.get(l - 1).copied().unwrap_or(true))
        .count()
}

#[allow(clippy::cast_precision_loss)]
fn share(n: usize, total: usize) -> f64 {
    if total == 0 {
        0.0
    } else {
        n as f64 / total as f64
    }
}

/// Computes subject coverage of any pair, on its current version.
pub fn coverage(project: &Project, pair: &Pair) -> Result<CoverageReport> {
    let config = coverage_config(project)?;
    coverage_with_config(project, pair, &config)
}

/// Computes subject coverage of `pair` on its current version using an explicit [`CoverageConfig`].
pub fn coverage_with_config(
    project: &Project,
    pair: &Pair,
    config: &CoverageConfig,
) -> Result<CoverageReport> {
    let inspect = project.inspect();
    let version = inspect.subject(&pair.id, RefVersion::Current)?;
    let text = version.text(None).map_err(|error| {
        let message = format!("`{}`: {error}", pair.id);
        if matches!(error, Error::NonTextSubject(_)) || pair.subject_path.is_dir() {
            Error::NonTextSubject(message)
        } else {
            Error::Invalid(message)
        }
    })?;
    let working_differs = pair.file.content_mode() == ContentMode::Produced
        && !version.matches_path(&pair.subject_path);
    let evals = claim_selections(&inspect, pair);

    let mut spans: Vec<(span_select::Span, LineStatus, String)> = Vec::new();
    for eval in &evals {
        if let Some(span) = &eval.span {
            spans.push((
                span.clone(),
                eval.status.health.into(),
                eval.status.id.clone(),
            ));
        }
    }
    let cov = span_select::Coverage::new(&text, spans.iter().map(|(s, st, _)| (s.clone(), *st)));
    let mut lines = Vec::new();
    let mut counts = CoverageCounts::default();
    for line in cov.lines() {
        let status = line.status.unwrap_or(LineStatus::Uncovered);
        lines.push(status);
        if line.blank {
            continue;
        }
        match status {
            LineStatus::Matched => counts.matched += 1,
            LineStatus::Suspect => counts.suspect += 1,
            LineStatus::Stale => counts.stale += 1,
            LineStatus::Broken => counts.broken += 1,
            LineStatus::Uncovered => counts.uncovered += 1,
        }
    }

    let mut segments: Vec<CoverageSegment> = Vec::new();
    for (i, status) in lines.iter().enumerate() {
        let n = i + 1;
        let claims: Vec<String> = spans
            .iter()
            .filter(|(s, _, _)| s.lines.contains(&n))
            .map(|(_, _, id)| id.clone())
            .collect();
        match segments.last_mut() {
            Some(seg) if seg.status == *status && seg.claims == claims => seg.end = n,
            _ => segments.push(CoverageSegment {
                start: n,
                end: n,
                status: *status,
                claims,
            }),
        }
    }

    // Broad ranges, and coverage without them.
    let blank: Vec<bool> = cov.lines().iter().map(|l| l.blank).collect();
    let counted_total = counts.total();
    let mut broad = Vec::new();
    let mut narrow: Vec<(span_select::Span, LineStatus)> = Vec::new();
    for eval in &evals {
        let Some(span) = &eval.span else { continue };
        let selected = counted(&blank, &span.lines);
        if config.is_broad(selected, counted_total) {
            broad.push(BroadRange {
                claim: format!("{}#{}", pair.id, eval.status.id),
                target: pair.id.clone(),
                path: None,
                lines: (*span.lines.start(), *span.lines.end()),
                selected,
                total: counted_total,
                share: share(selected, counted_total),
            });
        } else {
            narrow.push((span.clone(), eval.status.health.into()));
        }
    }
    let ncov = span_select::Coverage::new(&text, narrow);
    let mut n_matched = 0;
    for line in ncov.lines() {
        if !line.blank && line.status == Some(LineStatus::Matched) {
            n_matched += 1;
        }
    }

    let total = counts.total();
    Ok(CoverageReport {
        narrow_ratio: share(n_matched, total),
        broad,
        id: pair.id.clone(),
        content: pair.file.content_mode(),
        subject: pair.subject_rel.clone(),
        snapshot: version.snapshot().to_string(),
        working_differs,
        ratio: share(counts.matched, total),
        counts,
        segments,
        claims: evals.into_iter().map(|e| e.status).collect(),
        lines,
    })
}

// ---- Usage coverage ----

/// How a line of a subject is used as evidence, ordered by priority (the greatest wins where
/// references overlap).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageStatus {
    /// No citation selects it.
    Unused,
    /// Selected by a reference of a matched entry.
    Matched,
    /// Selected by a reference of a suspect entry.
    Suspect,
    /// Selected by a reference of a stale (or never pinned) entry.
    Stale,
    /// Selected by a reference of a broken entry.
    Broken,
}

impl UsageStatus {
    /// Lowercase name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unused => "unused",
            Self::Matched => "matched",
            Self::Suspect => "suspect",
            Self::Stale => "stale",
            Self::Broken => "broken",
        }
    }
}

/// Non-blank line counts of usage coverage.
#[derive(Debug, Clone, Default, Serialize)]
pub struct UsageCounts {
    /// Lines selected by matched entries.
    pub matched: usize,
    /// Lines selected by suspect entries.
    pub suspect: usize,
    /// Lines selected by stale entries.
    pub stale: usize,
    /// Lines selected by broken entries.
    pub broken: usize,
    /// Lines no entry selects.
    pub unused: usize,
}

impl UsageCounts {
    /// Total non-blank lines.
    pub fn total(&self) -> usize {
        self.matched + self.suspect + self.stale + self.broken + self.unused
    }

    fn add(&mut self, other: &Self) {
        self.matched += other.matched;
        self.suspect += other.suspect;
        self.stale += other.stale;
        self.broken += other.broken;
        self.unused += other.unused;
    }

    /// Share of non-blank lines that some entry selects (0 without lines).
    pub fn ratio(&self) -> f64 {
        share(
            self.matched + self.suspect + self.stale + self.broken,
            self.total(),
        )
    }

    /// Share of non-blank lines that a matched entry selects (0 without lines).
    pub fn matched_ratio(&self) -> f64 {
        share(self.matched, self.total())
    }
}

/// A run of lines with the same usage status.
#[derive(Debug, Clone, Serialize)]
pub struct UsageSegment {
    /// First line (1-based).
    pub start: usize,
    /// Last line (inclusive).
    pub end: usize,
    /// Status.
    pub status: UsageStatus,
    /// Entries (`<id>#<claim>`) whose references select these lines.
    pub claims: Vec<String>,
}

/// Usage coverage of one file of a subject.
#[derive(Debug, Clone, Serialize)]
pub struct UsageFile {
    /// Path inside a directory subject (`None` for a file subject).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Share of non-blank lines some entry selects.
    pub ratio: f64,
    /// Share of non-blank lines a matched entry selects.
    pub matched_ratio: f64,
    /// Share of non-blank lines some reference that is not broad selects.
    pub narrow_ratio: f64,
    /// Line counts.
    pub counts: UsageCounts,
    /// Counted lines some reference that is not broad selects.
    pub narrow: usize,
    /// Runs of lines.
    pub segments: Vec<UsageSegment>,
    /// Per-line status (index 0 = line 1).
    #[serde(skip)]
    pub lines: Vec<UsageStatus>,
}

/// A file of the subject that usage coverage cannot count.
#[derive(Debug, Clone, Serialize)]
pub struct SkippedFile {
    /// Path inside a directory subject (`None` for a file subject).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Why (`not text`, …).
    pub reason: String,
    /// Entries (`<id>#<claim>`) that reference it anyway.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub claims: Vec<String>,
}

/// Usage coverage of one pair: how much of its current version citing entries select.
#[derive(Debug, Clone, Serialize)]
pub struct UsageReport {
    /// Evidence id.
    pub id: String,
    /// Subject path relative to the root.
    pub subject: String,
    /// Path inside a directory subject the report is limited to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub within: Option<String>,
    /// The version the coverage is about.
    pub snapshot: String,
    /// Share of non-blank lines some entry selects.
    pub ratio: f64,
    /// Share of non-blank lines a matched entry selects.
    pub matched_ratio: f64,
    /// Share of non-blank lines some reference that is not broad selects.
    pub narrow_ratio: f64,
    /// Line counts over every counted file.
    pub counts: UsageCounts,
    /// References that select a broad part of a file.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub broad: Vec<BroadRange>,
    /// Counted files.
    pub files: Vec<UsageFile>,
    /// Files that cannot be counted (not text).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<SkippedFile>,
    /// Entries whose reference names another revision than the current one (not counted).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub other_revision: Vec<String>,
    /// References that do not resolve in the current version.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unresolved: Vec<String>,
}

/// One reference of a citation entry.
#[derive(Debug, Clone)]
struct Use {
    target: String,
    path: Option<String>,
    selector: Option<Selector>,
    revision: Option<ObjectId>,
    health: ClaimHealth,
    claim: String,
}

/// Every reference of every citation entry of `from` (all pairs when `None`).
fn collect_uses(project: &Project, inspect: &Inspection<'_>, from: Option<&[&Pair]>) -> Vec<Use> {
    let mut out = Vec::new();
    for other in project.pairs() {
        if from.is_some_and(|f| !f.iter().any(|p| p.id == other.id)) {
            continue;
        }
        let evals = claim_selections(inspect, other);
        for (claim, eval) in other.file.citations().into_iter().zip(&evals) {
            let key = claim.key();
            for r in claim.from.refs() {
                let target = other
                    .resolve_target(r.target())
                    .unwrap_or_else(|| r.target())
                    .to_owned();
                out.push(Use {
                    target,
                    path: r.path().map(|p| p.trim_matches('/').to_owned()),
                    selector: r.selector().cloned(),
                    revision: match r.version() {
                        RefVersion::Revision(v) => Some(v),
                        RefVersion::Current => None,
                    },
                    health: eval.status.health,
                    claim: format!("{}#{key}", other.id),
                });
            }
        }
    }
    out
}

/// Whether a reference with `path` selects (part of) `file`.
fn use_path_matches(path: Option<&str>, file: Option<&str>) -> bool {
    match (path.filter(|p| !p.is_empty()), file) {
        (None, _) => true,
        (Some(_), None) => false,
        (Some(p), Some(f)) => f == p || f.starts_with(&format!("{p}/")),
    }
}

/// Computes usage on the current versions, optionally restricted to citing pairs.
pub fn usage(
    project: &Project,
    targets: &[(&Pair, Option<String>)],
    from: Option<&[&Pair]>,
) -> Result<Vec<(String, Result<UsageReport>)>> {
    let inspect = project.inspect();
    let config = coverage_config(project)?;
    let uses = collect_uses(project, &inspect, from);
    Ok(targets
        .iter()
        .map(|(pair, within)| {
            (
                pair.id.clone(),
                usage_of(&inspect, pair, within.as_deref(), &uses, &config),
            )
        })
        .collect())
}

fn usage_of(
    inspect: &Inspection<'_>,
    pair: &Pair,
    within: Option<&str>,
    uses: &[Use],
    config: &CoverageConfig,
) -> Result<UsageReport> {
    let version = inspect.subject(&pair.id, RefVersion::Current)?;
    let current = version.snapshot();
    let within = within
        .map(|w| w.trim_matches('/'))
        .filter(|w| !w.is_empty());
    let mine: Vec<&Use> = uses.iter().filter(|u| u.target == pair.id).collect();
    let mut other_revision: Vec<String> = mine
        .iter()
        .filter(|u| u.revision.is_some_and(|r| r != current))
        .map(|u| u.claim.clone())
        .collect();
    other_revision.dedup();
    let mine: Vec<&Use> = mine
        .into_iter()
        .filter(|u| u.revision.is_none_or(|r| r == current))
        .collect();

    let mut files = Vec::new();
    let mut skipped = Vec::new();
    let mut unresolved = Vec::new();
    let mut counts = UsageCounts::default();
    let mut broad = Vec::new();
    let mut narrow_total = 0;
    for file in version.files()? {
        if let (Some(w), Some(f)) = (within, file.as_deref())
            && f != w
            && !f.starts_with(&format!("{w}/"))
        {
            continue;
        }
        let here: Vec<&&Use> = mine
            .iter()
            .filter(|u| use_path_matches(u.path.as_deref(), file.as_deref()))
            .collect();
        let text = match version.text(file.as_deref()) {
            Ok(t) => t,
            Err(e) => {
                let mut claims: Vec<String> = here.iter().map(|u| u.claim.clone()).collect();
                claims.dedup();
                skipped.push(SkippedFile {
                    path: file.clone(),
                    reason: match e {
                        Error::NonTextSubject(_) => "not text".into(),
                        other => other.to_string(),
                    },
                    claims,
                });
                continue;
            }
        };
        let n = text.lines().count();
        let mut spans: Vec<(span_select::Span, UsageStatus, String)> = Vec::new();
        for u in here {
            let status = match u.health {
                ClaimHealth::Matched => UsageStatus::Matched,
                ClaimHealth::Suspect => UsageStatus::Suspect,
                ClaimHealth::Stale => UsageStatus::Stale,
                ClaimHealth::Broken => UsageStatus::Broken,
            };
            let span = match &u.selector {
                None => span_select::Span {
                    bytes: 0..text.len(),
                    lines: 1..=n.max(1),
                },
                Some(sel) => match sel.resolve(&text) {
                    Ok(s) => s,
                    Err(e) => {
                        let at = file
                            .as_deref()
                            .map_or_else(String::new, |f| format!("{f}: "));
                        unresolved.push(format!("{}: {at}{sel}: {e}", u.claim));
                        continue;
                    }
                },
            };
            spans.push((span, status, u.claim.clone()));
        }
        let cov =
            span_select::Coverage::new(&text, spans.iter().map(|(s, st, _)| (s.clone(), *st)));
        let blank: Vec<bool> = cov.lines().iter().map(|l| l.blank).collect();
        let file_total = blank.iter().filter(|&&b| !b).count();
        let mut narrow_lines = vec![false; blank.len()];
        for (span, _, claim) in &spans {
            let selected = counted(&blank, &span.lines);
            if config.is_broad(selected, file_total) {
                broad.push(BroadRange {
                    claim: claim.clone(),
                    target: pair.id.clone(),
                    path: file.clone(),
                    lines: (*span.lines.start(), *span.lines.end()),
                    selected,
                    total: file_total,
                    share: share(selected, file_total),
                });
            } else {
                for l in span.lines.clone() {
                    if let Some(m) = narrow_lines.get_mut(l - 1) {
                        *m = true;
                    }
                }
            }
        }
        let narrow = (0..blank.len())
            .filter(|&i| !blank[i] && narrow_lines[i])
            .count();
        narrow_total += narrow;
        let mut c = UsageCounts::default();
        let mut lines = Vec::with_capacity(n);
        for line in cov.lines() {
            let status = line.status.unwrap_or(UsageStatus::Unused);
            lines.push(status);
            if line.blank {
                continue;
            }
            match status {
                UsageStatus::Matched => c.matched += 1,
                UsageStatus::Suspect => c.suspect += 1,
                UsageStatus::Stale => c.stale += 1,
                UsageStatus::Broken => c.broken += 1,
                UsageStatus::Unused => c.unused += 1,
            }
        }
        let mut segments: Vec<UsageSegment> = Vec::new();
        for (i, status) in lines.iter().enumerate() {
            let l = i + 1;
            let mut claims: Vec<String> = spans
                .iter()
                .filter(|(s, _, _)| s.lines.contains(&l))
                .map(|(_, _, c)| c.clone())
                .collect();
            claims.dedup();
            match segments.last_mut() {
                Some(seg) if seg.status == *status && seg.claims == claims => seg.end = l,
                _ => segments.push(UsageSegment {
                    start: l,
                    end: l,
                    status: *status,
                    claims,
                }),
            }
        }
        counts.add(&c);
        files.push(UsageFile {
            path: file,
            ratio: c.ratio(),
            matched_ratio: c.matched_ratio(),
            narrow_ratio: share(narrow, c.total()),
            counts: c,
            narrow,
            segments,
            lines,
        });
    }
    unresolved.sort();
    unresolved.dedup();
    Ok(UsageReport {
        id: pair.id.clone(),
        subject: pair.subject_rel.clone(),
        within: within.map(str::to_owned),
        snapshot: current.to_string(),
        ratio: counts.ratio(),
        matched_ratio: counts.matched_ratio(),
        narrow_ratio: share(narrow_total, counts.total()),
        counts,
        broad,
        files,
        skipped,
        other_revision,
        unresolved,
    })
}
