//! Coverage of subject ranges and inbound citations computed from the Evidence Graph.
//!
//! *Subject coverage* shows which lines of a subject's current version its evidence entries cover.
//! For a produced subject that is the adopted version, never a modified working file.
//! *Usage coverage* shows how much of a subject is cited by other knowledge in the Evidence Graph.

use std::collections::BTreeMap;

use evidence::format::{EvidenceEntry, KnowledgeOrigin, RefVersion, Selector, Span};
use evidence::{
    ClaimState, ClaimStatus, Error, Inspection, Knowledge, Project, Result, UnreliableEntry,
};
use serde::Serialize;

use crate::line_coverage::LineCoverage;
use crate::policy::{self, CoveragePolicy};
use crate::records::{BroadFinding, CoverageAssessment, IS_ZERO, share};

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

impl From<ClaimState> for LineStatus {
    fn from(h: ClaimState) -> Self {
        match h {
            ClaimState::Matched => Self::Matched,
            ClaimState::Suspect => Self::Suspect,
            ClaimState::Stale => Self::Stale,
            ClaimState::Broken => Self::Broken,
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
    /// Non-blank lines in this segment.
    #[serde(skip)]
    pub counted: usize,
    /// Claims covering these lines.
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
    /// Lines still matched after excluding broad claims. These overlap the status counts.
    #[serde(skip)]
    pub narrow_matched: usize,
    /// Lines an entry covers that is marked `unreliable` or rests on one that is. These
    /// overlap the status counts.
    #[serde(skip_serializing_if = "IS_ZERO")]
    pub unreliable: usize,
}

impl CoverageCounts {
    /// Non-blank lines.
    pub fn total(&self) -> usize {
        self.matched + self.suspect + self.stale + self.broken + self.uncovered
    }

    /// Share backed by matched claims.
    pub fn ratio(&self) -> f64 {
        share(self.matched, self.total())
    }

    /// Share backed by matched claims after excluding broad ones.
    pub fn narrow_ratio(&self) -> f64 {
        share(self.narrow_matched, self.total())
    }
}

impl std::ops::AddAssign<&Self> for CoverageCounts {
    fn add_assign(&mut self, other: &Self) {
        self.matched += other.matched;
        self.suspect += other.suspect;
        self.stale += other.stale;
        self.broken += other.broken;
        self.uncovered += other.uncovered;
        self.narrow_matched += other.narrow_matched;
        self.unreliable += other.unreliable;
    }
}

/// Subject coverage of one subject.
#[derive(Debug, Clone, Serialize)]
pub struct CoverageReport {
    /// Evidence id.
    pub id: String,
    /// Whether the subject is editable or produced.
    pub content: KnowledgeOrigin,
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
    /// Entries marked `unreliable`, or resting on one that is.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unreliable: Vec<UnreliableEntry>,
    /// Per-line status, for rendering (index 0 = line 1).
    pub lines: Vec<LineStatus>,
}

/// A claim range or a reference that selects a broad part of a file (`[extensions.assess.coverage]`).
#[derive(Debug, Clone, Serialize)]
pub struct BroadRange {
    /// The entry (`<id>#<claim>`).
    pub claim: String,
    /// The knowledge whose file the range is in (the entry's own for a subject range).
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

/// One reading of the project for measuring claims, inbound usage and their lines.
#[derive(Debug)]
pub struct Coverage<'a> {
    project: &'a Project,
    inspect: Inspection<'a>,
    policy: policy::AssessPolicy,
}

impl<'a> Coverage<'a> {
    /// Load the project's measurement defaults and open one inspection.
    pub fn new(project: &'a Project) -> Result<Self> {
        Ok(Self {
            project,
            inspect: project.inspect(),
            policy: policy::load_assess(project)?,
        })
    }

    /// Project defaults before any per-subject overrides.
    pub fn defaults(&self) -> &CoveragePolicy {
        &self.policy.coverage
    }

    /// Breadth is measured under the policy of the subject being counted.
    pub fn policy(&self, knowledge: &Knowledge) -> Result<CoveragePolicy> {
        Ok(policy::load_for_knowledge(&self.policy, knowledge)?.coverage)
    }

    /// Measure the claims on the current version of one subject.
    pub fn subject(&self, knowledge: &Knowledge) -> Result<CoverageReport> {
        measure_subject(&self.inspect, knowledge, &self.policy(knowledge)?)
    }

    /// Measure incoming citations from all or a chosen subset of the project.
    pub fn usage(
        &self,
        targets: &[(&Knowledge, Option<String>)],
        from: Option<&[&Knowledge]>,
    ) -> Result<Vec<(String, Result<UsageReport>)>> {
        let citations = collect_citations(self.project, &self.inspect, from);
        targets
            .iter()
            .map(|(knowledge, within)| {
                let config = self.policy(knowledge)?;
                let report = usage_of(
                    &self.inspect,
                    knowledge,
                    within.as_deref(),
                    &citations,
                    &config,
                );
                Ok((knowledge.id.clone(), report))
            })
            .collect()
    }

    /// Read the text measured in this inspection. An editable version may never
    /// have been stored. Reject a change if a large input had to be reopened.
    pub fn text(&self, id: &str, snapshot: &str, file: Option<&str>) -> Result<String> {
        let subject = self.inspect.subject(id, RefVersion::Current)?;
        if subject.snapshot().to_string() != snapshot {
            return Err(Error::Conflict(format!(
                "{id} changed while measuring coverage"
            )));
        }
        subject.text(file)
    }
}

/// Computes subject coverage of any knowledge, on its current version.
pub fn coverage(project: &Project, knowledge: &Knowledge) -> Result<CoverageReport> {
    Coverage::new(project)?.subject(knowledge)
}

/// Computes subject coverage using an explicit policy in place of project and subject settings.
pub fn coverage_with_config(
    project: &Project,
    knowledge: &Knowledge,
    config: &CoveragePolicy,
) -> Result<CoverageReport> {
    measure_subject(&project.inspect(), knowledge, config)
}

fn measure_subject(
    inspect: &Inspection<'_>,
    knowledge: &Knowledge,
    config: &CoveragePolicy,
) -> Result<CoverageReport> {
    let version = inspect.subject(&knowledge.id, RefVersion::Current)?;
    let text = version.text(None).map_err(|error| {
        let message = format!("`{}`: {error}", knowledge.id);
        if matches!(error, Error::NonTextSubject(_)) || knowledge.subject_path.is_dir() {
            Error::NonTextSubject(message)
        } else {
            Error::Invalid(message)
        }
    })?;
    let working_differs = knowledge.definition.origin() == KnowledgeOrigin::Generated
        && !version.matches_path(&knowledge.subject_path);
    let claims = inspect.claims(knowledge);
    let mut cov = LineCoverage::from_text(&text);
    let mut broad = Vec::new();
    for claim in &claims {
        if let Some(span) = &claim.span
            && let Some(selected) = cov.cover(span, LineStatus::from(claim.status.state), config)
        {
            broad.push(BroadRange {
                claim: format!("{}#{}", knowledge.id, claim.status.id),
                target: knowledge.id.clone(),
                path: None,
                lines: (*span.lines.start(), *span.lines.end()),
                selected,
                total: cov.total,
                share: share(selected, cov.total),
            });
        }
    }
    let unreliable = inspect.unreliable(knowledge);
    let marked = |key: &str| unreliable.iter().any(|entry| entry.entry == key);
    // What a command yields is the whole subject. Only its lineage can narrow what it inherits.
    let producer = knowledge
        .definition
        .subject_producer()
        .map(|(entry, _, _)| entry.key());
    let generated: Vec<_> = unreliable
        .iter()
        .filter(|entry| Some(&entry.entry) == producer.as_ref())
        .collect();
    let yielded_unreliable = |line: usize| {
        generated.iter().any(|entry| {
            entry.reason.is_some()
                || entry.grounds.iter().any(|ground| {
                    ground.lines.is_empty()
                        || ground
                            .lines
                            .iter()
                            .any(|lines| (lines.start..=lines.end).contains(&line))
                })
        })
    };
    let mut counts = CoverageCounts::default();
    let mut lines = Vec::with_capacity(cov.lines().len());
    let mut segments: Vec<CoverageSegment> = Vec::new();
    for line in cov.lines() {
        let status = line.status.unwrap_or(LineStatus::Uncovered);
        lines.push(status);
        if !line.blank {
            counts.narrow_matched += usize::from(line.narrow == Some(LineStatus::Matched));
            match status {
                LineStatus::Matched => counts.matched += 1,
                LineStatus::Suspect => counts.suspect += 1,
                LineStatus::Stale => counts.stale += 1,
                LineStatus::Broken => counts.broken += 1,
                LineStatus::Uncovered => counts.uncovered += 1,
            }
        }
        let n = line.number;
        let covering: Vec<_> = claims
            .iter()
            .filter(|claim| claim.span.as_ref().is_some_and(|s| s.lines.contains(&n)))
            .map(|claim| claim.status.id.clone())
            .collect();
        let counted = usize::from(!line.blank);
        if yielded_unreliable(n) || covering.iter().any(|key| marked(key)) {
            counts.unreliable += counted;
        }
        match segments.last_mut() {
            Some(seg) if seg.status == status && seg.claims == covering => {
                seg.end = n;
                seg.counted += counted;
            }
            _ => segments.push(CoverageSegment {
                start: n,
                end: n,
                status,
                counted,
                claims: covering,
            }),
        }
    }
    Ok(CoverageReport {
        narrow_ratio: counts.narrow_ratio(),
        broad,
        id: knowledge.id.clone(),
        content: knowledge.definition.origin(),
        subject: knowledge.subject_rel.clone(),
        snapshot: version.snapshot().to_string(),
        working_differs,
        ratio: counts.ratio(),
        counts,
        segments,
        claims: claims.into_iter().map(|e| e.status).collect(),
        unreliable,
        lines,
    })
}

/// Verification records the measured claims and their outgoing citations.
/// Inbound usage answers a separate question and does not belong in the report.
pub(crate) fn assessment(
    inspect: &Inspection<'_>,
    knowledge: &Knowledge,
    config: &CoveragePolicy,
) -> Result<Option<CoverageAssessment>> {
    let subject = match measure_subject(inspect, knowledge, config) {
        Ok(report) => report,
        Err(Error::NonTextSubject(_)) => return Ok(None),
        Err(error) => return Err(error),
    };
    let uncovered_lines = subject
        .segments
        .iter()
        .filter(|s| s.status == LineStatus::Uncovered && s.counted > 0)
        .map(|s| format_line_range(s.start, s.end))
        .collect();
    let claims: BTreeMap<_, _> = knowledge
        .definition
        .claims()
        .into_iter()
        .map(|claim| (claim.key(), claim))
        .collect();
    let wide: BTreeMap<_, _> = subject
        .broad
        .iter()
        .map(|b| (b.claim.as_str(), b))
        .collect();
    let mut broad = Vec::new();
    for observed in subject.claims {
        let claim = claims.get(&observed.id).ok_or_else(|| {
            Error::Invalid(format!("missing claim {}#{}", knowledge.id, observed.id))
        })?;
        let key = format!("{}#{}", knowledge.id, observed.id);
        if let Some(range) = wide.get(key.as_str()) {
            broad.push(BroadFinding {
                id: claim.id.clone(),
                at: claim.at.clone(),
                from: None,
                lines: format_line_range(range.lines.0, range.lines.1),
                selected: range.selected,
                total: range.total,
            });
        }
        broad.extend(outgoing_ranges(inspect, claim, &observed, config));
    }
    let counts = subject.counts;
    Ok(Some(CoverageAssessment {
        broad_share: config.effective_broad_share(),
        broad_min_lines: config.effective_broad_min_lines(),
        matched: counts.matched,
        suspect: counts.suspect,
        stale: counts.stale,
        broken: counts.broken,
        uncovered: counts.uncovered,
        narrow_matched: counts.narrow_matched,
        uncovered_lines,
        broad,
    }))
}

fn outgoing_ranges(
    inspect: &Inspection<'_>,
    claim: &EvidenceEntry,
    observed: &ClaimStatus,
    config: &CoveragePolicy,
) -> Vec<BroadFinding> {
    let mut findings = Vec::new();
    for citation in &observed.references {
        let reference = &citation.reference;
        let Ok(version) = inspect.subject(&citation.id, reference.version()) else {
            continue;
        };
        let Ok(files) = version.files() else { continue };
        for file in files {
            if !path_matches(reference.path(), file.as_deref()) {
                continue;
            }
            let Ok(text) = version.text(file.as_deref()) else {
                continue;
            };
            let Ok(span) = citation_span(reference.selector(), &text) else {
                continue;
            };
            let lines = LineCoverage::<LineStatus>::from_text(&text);
            if let Some(selected) = lines.broad(&span, config) {
                let mut fixed = reference.clone();
                if file.is_some() {
                    fixed.path = file;
                }
                fixed.revision = Some(version.snapshot());
                findings.push(BroadFinding {
                    id: claim.id.clone(),
                    at: claim.at.clone(),
                    from: Some(fixed),
                    lines: format_line_range(*span.lines.start(), *span.lines.end()),
                    selected,
                    total: lines.total,
                });
            }
        }
    }
    findings
}

fn format_line_range(start: usize, end: usize) -> String {
    if start == end {
        start.to_string()
    } else {
        format!("{start}-{end}")
    }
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
    /// Lines used by at least one narrow citation, regardless of claim state.
    #[serde(skip)]
    pub narrow: usize,
}

impl std::ops::AddAssign<&Self> for UsageCounts {
    fn add_assign(&mut self, other: &Self) {
        self.matched += other.matched;
        self.suspect += other.suspect;
        self.stale += other.stale;
        self.broken += other.broken;
        self.unused += other.unused;
        self.narrow += other.narrow;
    }
}

impl UsageCounts {
    /// Total non-blank lines.
    pub fn total(&self) -> usize {
        self.matched + self.suspect + self.stale + self.broken + self.unused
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

    /// Share used by at least one narrow citation.
    pub fn narrow_ratio(&self) -> f64 {
        share(self.narrow, self.total())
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

/// Usage coverage of one subject: how much of its current version citing entries select.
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

/// One direct citation, with its resolved target and the state of the citing claim.
#[derive(Debug)]
struct Citation {
    target: String,
    reference: evidence::format::Reference,
    state: ClaimState,
    claim: String,
}

fn collect_citations(
    project: &Project,
    inspect: &Inspection<'_>,
    from: Option<&[&Knowledge]>,
) -> Vec<Citation> {
    let mut out = Vec::new();
    for other in project.knowledge() {
        if from.is_some_and(|f| !f.iter().any(|p| p.id == other.id)) {
            continue;
        }
        for claim in inspect.claims(other) {
            for citation in claim.status.references {
                out.push(Citation {
                    target: citation.id,
                    reference: citation.reference,
                    state: claim.status.state,
                    claim: format!("{}#{}", other.id, claim.status.id),
                });
            }
        }
    }
    out
}

fn path_matches(path: Option<&str>, file: Option<&str>) -> bool {
    match (
        path.map(|p| p.trim_matches('/')).filter(|p| !p.is_empty()),
        file,
    ) {
        (None, _) => true,
        (Some(_), None) => false,
        (Some(p), Some(f)) => f == p || f.starts_with(&format!("{p}/")),
    }
}

fn citation_span(selector: Option<&Selector>, text: &str) -> std::result::Result<Span, String> {
    match selector {
        Some(sel) => sel.resolve(text).map_err(|e| format!("{sel}: {e}")),
        None => Ok(Span {
            bytes: 0..text.len(),
            lines: 1..=text.lines().count().max(1),
        }),
    }
}

/// Computes usage on the current versions, optionally restricted to citing knowledge.
pub fn usage(
    project: &Project,
    targets: &[(&Knowledge, Option<String>)],
    from: Option<&[&Knowledge]>,
) -> Result<Vec<(String, Result<UsageReport>)>> {
    Coverage::new(project)?.usage(targets, from)
}

fn usage_of(
    inspect: &Inspection<'_>,
    knowledge: &Knowledge,
    within: Option<&str>,
    citations: &[Citation],
    config: &CoveragePolicy,
) -> Result<UsageReport> {
    let version = inspect.subject(&knowledge.id, RefVersion::Current)?;
    let current = version.snapshot();
    let within = within
        .map(|w| w.trim_matches('/'))
        .filter(|w| !w.is_empty());
    let mine: Vec<&Citation> = citations
        .iter()
        .filter(|u| u.target == knowledge.id)
        .collect();
    let mut other_revision: Vec<String> = mine
        .iter()
        .filter(|u| u.reference.revision().is_some_and(|r| r != current))
        .map(|u| u.claim.clone())
        .collect();
    other_revision.dedup();
    let mine: Vec<&Citation> = mine
        .into_iter()
        .filter(|u| u.reference.revision().is_none_or(|r| r == current))
        .collect();

    let mut files = Vec::new();
    let mut skipped = Vec::new();
    let mut unresolved = Vec::new();
    let mut counts = UsageCounts::default();
    let mut broad = Vec::new();
    for file in version.files()? {
        if let (Some(w), Some(f)) = (within, file.as_deref())
            && f != w
            && !f.starts_with(&format!("{w}/"))
        {
            continue;
        }
        let here: Vec<&&Citation> = mine
            .iter()
            .filter(|u| path_matches(u.reference.path(), file.as_deref()))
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
        let mut spans: Vec<(Span, UsageStatus, String)> = Vec::new();
        for u in here {
            let status = match u.state {
                ClaimState::Matched => UsageStatus::Matched,
                ClaimState::Suspect => UsageStatus::Suspect,
                ClaimState::Stale => UsageStatus::Stale,
                ClaimState::Broken => UsageStatus::Broken,
            };
            match citation_span(u.reference.selector(), &text) {
                Ok(span) => spans.push((span, status, u.claim.clone())),
                Err(error) => {
                    let at = file
                        .as_deref()
                        .map_or_else(String::new, |f| format!("{f}: "));
                    unresolved.push(format!("{}: {at}{error}", u.claim));
                }
            }
        }
        let mut cov = LineCoverage::from_text(&text);
        for (span, status, claim) in &spans {
            if let Some(selected) = cov.cover(span, *status, config) {
                broad.push(BroadRange {
                    claim: claim.clone(),
                    target: knowledge.id.clone(),
                    path: file.clone(),
                    lines: (*span.lines.start(), *span.lines.end()),
                    selected,
                    total: cov.total,
                    share: share(selected, cov.total),
                });
            }
        }
        let mut c = UsageCounts::default();
        let mut lines = Vec::with_capacity(n);
        for line in cov.lines() {
            let status = line.status.unwrap_or(UsageStatus::Unused);
            lines.push(status);
            if line.blank {
                continue;
            }
            c.narrow += usize::from(line.narrow.is_some());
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
        counts += &c;
        files.push(UsageFile {
            path: file,
            ratio: c.ratio(),
            matched_ratio: c.matched_ratio(),
            narrow_ratio: c.narrow_ratio(),
            narrow: c.narrow,
            counts: c,
            segments,
            lines,
        });
    }
    unresolved.sort();
    unresolved.dedup();
    Ok(UsageReport {
        id: knowledge.id.clone(),
        subject: knowledge.subject_rel.clone(),
        within: within.map(str::to_owned),
        snapshot: current.to_string(),
        ratio: counts.ratio(),
        matched_ratio: counts.matched_ratio(),
        narrow_ratio: counts.narrow_ratio(),
        counts,
        broad,
        files,
        skipped,
        other_revision,
        unresolved,
    })
}
