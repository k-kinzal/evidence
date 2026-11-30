//! Coverage of subject ranges, references, and requirements.
//!
//! *Subject coverage* shows which lines of any pair's current version its claims and primary
//! ranges cover. For a produced subject that is the adopted version, never a modified working
//! file. *Requirement coverage* shows, for the requirements a pair declares, which claims
//! explicitly `satisfies` them.

use evidence::format::{ContentMode, ObjectId, RefVersion, Reference, Selector};
use evidence::{
    ClaimHealth, ClaimSelection, ClaimStatus, Error, Inspection, Pair, Project, Result,
};
use serde::{Deserialize, Serialize};

use crate::coverage_config::{CoverageConfig, load as coverage_config};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Requirement {
    id: String,
    select: Selector,
    note: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scope {
    path: Option<String>,
    select: Option<Selector>,
    #[serde(default)]
    exclude: bool,
    #[serde(rename = "note")]
    _note: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Definition {
    requirements: Vec<Requirement>,
    scope: Vec<Scope>,
}

impl Definition {
    fn read(pair: &Pair) -> Result<Self> {
        let file = &pair.file;
        let value = file.extensions.get("assess").cloned().unwrap_or_else(|| {
            let fields: serde_json::Map<_, _> = ["requirements", "scope"]
                .into_iter()
                .filter_map(|key| Some((key.to_owned(), file.legacy_extension_field(key)?.clone())))
                .collect();
            serde_json::Value::Object(fields)
        });
        let definition: Self = serde_json::from_value(value).map_err(|error| {
            Error::Invalid(format!("{}: assessment metadata: {error}", pair.evid_rel))
        })?;
        let mut seen = std::collections::HashSet::new();
        for requirement in &definition.requirements {
            let mut bytes = requirement.id.bytes();
            let valid_id = bytes
                .next()
                .is_some_and(|byte| byte.is_ascii_alphanumeric())
                && bytes
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'));
            if !valid_id || !seen.insert(&requirement.id) {
                return Err(Error::Invalid(format!(
                    "{}: invalid or duplicate requirement `{}`",
                    pair.evid_rel, requirement.id
                )));
            }
        }
        if definition
            .scope
            .iter()
            .any(|scope| scope.path.as_deref() == Some(""))
        {
            return Err(Error::Invalid(format!(
                "{}: a scope path cannot be empty",
                pair.evid_rel
            )));
        }
        Ok(definition)
    }
}

fn requirement_metadata(reference: &Reference) -> Option<&serde_json::Value> {
    reference
        .extension("assess")
        .and_then(|data| data.get("satisfies"))
        .or_else(|| reference.legacy_extension_field("satisfies"))
}

/// Requirement ID declared by the assessment metadata of this citation.
pub fn cited_requirement(reference: &Reference) -> Option<&str> {
    requirement_metadata(reference).and_then(serde_json::Value::as_str)
}

fn issue(
    inspect: &Inspection<'_>,
    project: &Project,
    reference: &Reference,
) -> Result<Option<(&'static str, String)>> {
    let Some(value) = requirement_metadata(reference) else {
        return Ok(None);
    };
    let Some(id) = value.as_str().filter(|id| !id.is_empty()) else {
        return Err(Error::Invalid(format!(
            "`{}`: satisfies must name a requirement ID",
            reference.key()
        )));
    };
    let definition = project
        .pair(reference.id())
        .map(Definition::read)
        .transpose()?;
    let Some(requirement) = definition
        .as_ref()
        .and_then(|d| d.requirements.iter().find(|r| r.id == id))
    else {
        return Ok(Some((
            "unknown-requirement",
            format!("`{}` declares no requirement `{id}`", reference.id()),
        )));
    };
    let matches = inspect
        .subject(reference.id(), reference.version())
        .and_then(|subject| subject.text(reference.path()))
        .is_ok_and(|text| {
            let selector = reference.selector().unwrap_or(&Selector::Whole(true));
            let required = requirement
                .select
                .resolve_with_content(&text)
                .map(|(_, part)| part);
            let actual = selector.resolve_with_content(&text).map(|(_, part)| part);
            matches!((required, actual), (Ok(required), Ok(actual)) if required == actual)
        });
    Ok((!matches).then(|| {
        (
            "satisfies-mismatch",
            format!(
                "`{}` must select exactly requirement `{id}` ({}) of `{}`",
                reference.key(),
                requirement.select,
                reference.id()
            ),
        )
    }))
}

/// Resolves claims and applies the assessment policy for requirement citations.
pub fn claim_selections(
    inspect: &Inspection<'_>,
    project: &Project,
    pair: &Pair,
) -> Result<Vec<ClaimSelection>> {
    let mut selections = inspect.claims(pair);
    for ((claim, _), selection) in pair.file.all_claims().into_iter().zip(&mut selections) {
        for reference in &claim.evidence {
            if let Some((code, message)) = issue(inspect, project, reference)? {
                selection.status.health = ClaimHealth::Broken;
                selection.status.reasons.push(evidence::ClaimReason {
                    health: ClaimHealth::Broken,
                    code,
                    message,
                });
            }
        }
    }
    Ok(selections)
}

fn broad_note(claim: &evidence::format::Claim) -> Result<Option<String>> {
    let field = claim
        .extensions
        .get("assess")
        .and_then(|data| data.get("broad"))
        .or_else(|| claim.legacy_extension_field("broad"));
    field
        .map(|value| {
            value
                .as_str()
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
                .ok_or_else(|| {
                    Error::Invalid(format!(
                        "{}: broad requires a non-empty explanation",
                        claim.id
                    ))
                })
        })
        .transpose()
}

/// Coverage status of a line, ordered by priority (the greatest wins where ranges overlap).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LineStatus {
    /// Outside the scope the subject's `[[scope]]` declares (not counted).
    Excluded,
    /// Inside no claim and no primary range.
    Uncovered,
    /// Inside a primary range only.
    Primary,
    /// Inside a matched claim.
    Matched,
    /// Inside a stale (or never pinned) claim.
    Stale,
    /// Inside a broken claim.
    Broken,
}

impl From<ClaimHealth> for LineStatus {
    fn from(h: ClaimHealth) -> Self {
        match h {
            ClaimHealth::Matched => Self::Matched,
            ClaimHealth::Stale => Self::Stale,
            ClaimHealth::Broken => Self::Broken,
        }
    }
}

impl LineStatus {
    /// Lowercase name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Excluded => "excluded",
            Self::Uncovered => "uncovered",
            Self::Primary => "primary",
            Self::Matched => "matched",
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
    /// Claims covering these lines.
    pub claims: Vec<String>,
}

/// Line counts per status (blank lines excluded).
#[derive(Debug, Clone, Default, Serialize)]
pub struct CoverageCounts {
    /// Lines in matched claims.
    pub matched: usize,
    /// Lines in primary ranges only.
    pub primary: usize,
    /// Lines in stale claims.
    pub stale: usize,
    /// Lines in broken claims.
    pub broken: usize,
    /// Uncovered lines.
    pub uncovered: usize,
    /// Lines outside the declared scope (not part of the total).
    #[serde(skip_serializing_if = "is_zero")]
    pub excluded: usize,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl CoverageCounts {
    /// Non-blank lines.
    pub fn total(&self) -> usize {
        self.matched + self.primary + self.stale + self.broken + self.uncovered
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
    /// Share of non-blank lines that are matched or primary (0.0–1.0; 0 without lines).
    pub ratio: f64,
    /// Share of non-blank lines in matched claims (0 without lines).
    pub evidence_ratio: f64,
    /// `ratio` without broad claims: matched by a claim that is not broad, or primary.
    pub narrow_ratio: f64,
    /// `evidence_ratio` without broad claims.
    pub narrow_evidence_ratio: f64,
    /// Claims whose range is broad.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub broad: Vec<BroadRange>,
    /// Line counts.
    pub counts: CoverageCounts,
    /// Runs of lines.
    pub segments: Vec<CoverageSegment>,
    /// Claims.
    pub claims: Vec<ClaimStatus>,
    /// Primary ranges that do not resolve (they cover nothing).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unresolved_primary: Vec<String>,
    /// Scope entries that do not resolve (they count nothing).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unresolved_scope: Vec<String>,
    /// Per-line status, for rendering (index 0 = line 1).
    pub lines: Vec<LineStatus>,
}

/// A claim range or a reference that selects a broad part of a file (`[coverage]`).
#[derive(Debug, Clone, Serialize)]
pub struct BroadRange {
    /// The claim (`<id>#<claim>`).
    pub claim: String,
    /// The pair whose file the range is in (the claim's own pair for a claim range).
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
    /// The claim's `broad` reason, when the breadth is acknowledged.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub acknowledged: Option<String>,
}

/// Counted (in scope, non-blank) lines of `range`.
fn counted(blank: &[bool], mask: &[bool], range: &std::ops::RangeInclusive<usize>) -> usize {
    range
        .clone()
        .filter(|l| {
            let i = l - 1;
            !blank.get(i).copied().unwrap_or(true) && mask.get(i).copied().unwrap_or(false)
        })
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
    let definition = Definition::read(pair)?;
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
    let evals = claim_selections(&inspect, project, pair)?;

    let mut spans: Vec<(span_select::Span, LineStatus, Option<String>)> = Vec::new();
    for eval in &evals {
        if let Some(span) = &eval.span {
            spans.push((
                span.clone(),
                eval.status.health.into(),
                Some(eval.status.id.clone()),
            ));
        }
    }
    let mut unresolved_primary = Vec::new();
    for p in &pair.file.primary {
        match p.select.resolve(&text) {
            Ok(span) => spans.push((span, LineStatus::Primary, None)),
            Err(e) => unresolved_primary.push(format!("{}: {e}", p.select)),
        }
    }
    let cov = span_select::Coverage::new(&text, spans.iter().map(|(s, st, _)| (s.clone(), *st)));
    let mut unresolved_scope = Vec::new();
    let mask = scope_mask(&definition.scope, None, &text, &mut unresolved_scope);
    let mut lines = Vec::new();
    let mut counts = CoverageCounts::default();
    for (i, line) in cov.lines().iter().enumerate() {
        let status = if mask.get(i).copied().unwrap_or(false) {
            line.status.unwrap_or(LineStatus::Uncovered)
        } else {
            LineStatus::Excluded
        };
        lines.push(status);
        if line.blank {
            continue;
        }
        match status {
            LineStatus::Excluded => counts.excluded += 1,
            LineStatus::Matched => counts.matched += 1,
            LineStatus::Primary => counts.primary += 1,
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
            .filter_map(|(_, _, id)| id.clone())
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

    // Broad claims, and coverage without them.
    let blank: Vec<bool> = cov.lines().iter().map(|l| l.blank).collect();
    let counted_total = counts.total();
    let mut broad = Vec::new();
    let mut narrow: Vec<(span_select::Span, LineStatus)> = Vec::new();
    for eval in &evals {
        let Some(span) = &eval.span else { continue };
        let selected = counted(&blank, &mask, &span.lines);
        let claim = pair
            .file
            .all_claims()
            .into_iter()
            .find(|(c, _)| c.id == eval.status.id);
        if config.is_broad(selected, counted_total) {
            broad.push(BroadRange {
                claim: format!("{}#{}", pair.id, eval.status.id),
                target: pair.id.clone(),
                path: None,
                lines: (*span.lines.start(), *span.lines.end()),
                selected,
                total: counted_total,
                share: share(selected, counted_total),
                acknowledged: claim.map(|(c, _)| broad_note(c)).transpose()?.flatten(),
            });
        } else {
            narrow.push((span.clone(), eval.status.health.into()));
        }
    }
    for p in &pair.file.primary {
        if let Ok(span) = p.select.resolve(&text) {
            narrow.push((span, LineStatus::Primary));
        }
    }
    let ncov = span_select::Coverage::new(&text, narrow);
    let (mut n_backed, mut n_matched) = (0, 0);
    for (i, line) in ncov.lines().iter().enumerate() {
        if line.blank || !mask.get(i).copied().unwrap_or(false) {
            continue;
        }
        match line.status {
            Some(LineStatus::Matched) => {
                n_backed += 1;
                n_matched += 1;
            }
            Some(LineStatus::Primary) => n_backed += 1,
            _ => {}
        }
    }

    let total = counts.total();
    Ok(CoverageReport {
        narrow_ratio: share(n_backed, total),
        narrow_evidence_ratio: share(n_matched, total),
        broad,
        id: pair.id.clone(),
        content: pair.file.content_mode(),
        subject: pair.subject_rel.clone(),
        snapshot: version.snapshot().to_string(),
        working_differs,
        ratio: share(counts.matched + counts.primary, total),
        evidence_ratio: share(counts.matched, total),
        counts,
        segments,
        claims: evals.into_iter().map(|e| e.status).collect(),
        unresolved_primary,
        unresolved_scope,
        lines,
    })
}

/// How a requirement is satisfied, ordered by priority (the greatest wins).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RequirementState {
    /// No claim satisfies it.
    None,
    /// Only claims fixed to another revision satisfy it.
    OtherRevision,
    /// A matched claim satisfies it in the version examined.
    Matched,
    /// A satisfying claim is stale.
    Stale,
    /// A satisfying claim is broken.
    Broken,
}

impl RequirementState {
    /// Name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::OtherRevision => "other-revision",
            Self::Matched => "matched",
            Self::Stale => "stale",
            Self::Broken => "broken",
        }
    }
}

/// A claim that says it satisfies a requirement.
#[derive(Debug, Clone, Serialize)]
pub struct SatisfyingClaim {
    /// Evidence id of the claim's pair.
    pub id: String,
    /// Claim id.
    pub claim: String,
    /// Claim health.
    pub health: ClaimHealth,
    /// The revision the reference names (`None`: current).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    /// The reference resolves to the version examined.
    pub same_version: bool,
}

/// One requirement.
#[derive(Debug, Clone, Serialize)]
pub struct RequirementStatus {
    /// Requirement id.
    pub id: String,
    /// Lines (when the range resolves in the version examined).
    pub lines: Option<(usize, usize)>,
    /// State.
    pub state: RequirementState,
    /// Claims that satisfy it.
    pub claims: Vec<SatisfyingClaim>,
    /// Note.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Requirement coverage of one pair.
#[derive(Debug, Clone, Serialize)]
pub struct RequirementCoverage {
    /// Evidence id.
    pub id: String,
    /// The version examined (the current version unless a revision was asked for).
    pub snapshot: String,
    /// Requirements in declaration order.
    pub requirements: Vec<RequirementStatus>,
    /// Matched requirements / requirements (0 without requirements).
    pub ratio: f64,
}

/// Computes requirement coverage of `pair` in its current version, or in `revision`.
pub fn requirements(
    project: &Project,
    pair: &Pair,
    revision: Option<&str>,
) -> Result<RequirementCoverage> {
    let revision = revision
        .map(|r| {
            r.parse::<ObjectId>()
                .map_err(|e| Error::Invalid(format!("`{r}`: {e}")))
        })
        .transpose()?;
    let inspect = project.inspect();
    let version = inspect.subject(
        &pair.id,
        revision.map_or(RefVersion::Current, RefVersion::Revision),
    )?;
    let examined = version.snapshot();
    let text = version.text(None)?;
    let definition = Definition::read(pair)?;

    // Every claim with a `satisfies` reference to this pair.
    let mut satisfying: Vec<(String, SatisfyingClaim)> = Vec::new();
    for other in project.pairs() {
        let evals = claim_selections(&inspect, project, other)?;
        for (claim, _) in other.file.all_claims() {
            let health = evals
                .iter()
                .find(|e| e.status.id == claim.id)
                .map_or(ClaimHealth::Broken, |e| e.status.health);
            for r in &claim.evidence {
                let (Some(req), true) = (cited_requirement(r), r.id() == pair.id) else {
                    continue;
                };
                let resolved = inspect
                    .subject(r.id(), r.version())
                    .ok()
                    .map(|version| version.snapshot());
                satisfying.push((
                    req.to_owned(),
                    SatisfyingClaim {
                        id: other.id.clone(),
                        claim: claim.id.clone(),
                        health,
                        revision: r.revision().map(|v| v.to_string()),
                        same_version: resolved == Some(examined),
                    },
                ));
            }
        }
    }

    let mut out = Vec::new();
    for req in &definition.requirements {
        let claims: Vec<SatisfyingClaim> = satisfying
            .iter()
            .filter(|(id, _)| *id == req.id)
            .map(|(_, c)| c.clone())
            .collect();
        let state = claims
            .iter()
            .map(|c| match (c.health, c.same_version) {
                (ClaimHealth::Broken, _) => RequirementState::Broken,
                (_, false) => RequirementState::OtherRevision,
                (ClaimHealth::Stale, true) => RequirementState::Stale,
                (ClaimHealth::Matched, true) => RequirementState::Matched,
            })
            .max()
            .unwrap_or(RequirementState::None);
        out.push(RequirementStatus {
            id: req.id.clone(),
            lines: req
                .select
                .resolve(&text)
                .ok()
                .map(|s| (*s.lines.start(), *s.lines.end())),
            state,
            claims,
            note: req.note.clone(),
        });
    }
    let matched = out
        .iter()
        .filter(|r| r.state == RequirementState::Matched)
        .count();
    Ok(RequirementCoverage {
        id: pair.id.clone(),
        snapshot: examined.to_string(),
        ratio: share(matched, out.len()),
        requirements: out,
    })
}

// ---- Scope ----

/// Whether `scope` entry `path` is about `file` (`None`: every file; a directory: every file
/// under it).
fn scope_path_matches(path: Option<&str>, file: Option<&str>) -> bool {
    let Some(path) = path.map(|p| p.trim_matches('/')).filter(|p| !p.is_empty()) else {
        return true;
    };
    let Some(file) = file else {
        return false;
    };
    file == path || file.starts_with(&format!("{path}/"))
}

/// Which lines of `file` (text `text`) the pair's `[[scope]]` counts (index 0 = line 1).
/// Entries that do not resolve are reported in `unresolved` and count nothing.
fn scope_mask(
    scope: &[Scope],
    file: Option<&str>,
    text: &str,
    unresolved: &mut Vec<String>,
) -> Vec<bool> {
    let n = text.lines().count();
    let mut lines_of = |entry: &Scope| -> Option<std::ops::RangeInclusive<usize>> {
        if !scope_path_matches(entry.path.as_deref(), file) {
            return None;
        }
        match &entry.select {
            None => Some(1..=n),
            Some(sel) => match sel.resolve(text) {
                Ok(span) => Some(span.lines),
                Err(e) => {
                    let at = file.map_or_else(String::new, |f| format!("{f}: "));
                    unresolved.push(format!("{at}{sel}: {e}"));
                    None
                }
            },
        }
    };
    let includes: Vec<_> = scope.iter().filter(|s| !s.exclude).collect();
    let mut mask = vec![includes.is_empty(); n];
    for entry in includes {
        if let Some(r) = lines_of(entry) {
            for l in r {
                if let Some(m) = mask.get_mut(l - 1) {
                    *m = true;
                }
            }
        }
    }
    for entry in scope.iter().filter(|s| s.exclude) {
        if let Some(r) = lines_of(entry) {
            for l in r {
                if let Some(m) = mask.get_mut(l - 1) {
                    *m = false;
                }
            }
        }
    }
    mask
}

// ---- Usage coverage ----

/// How a line of a subject is used as evidence, ordered by priority (the greatest wins where
/// references overlap).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageStatus {
    /// Outside the scope the subject's `[[scope]]` declares.
    Excluded,
    /// In scope, but no claim's reference selects it.
    Unused,
    /// Selected by a reference of a matched claim.
    Matched,
    /// Selected by a reference of a stale (or never pinned) claim.
    Stale,
    /// Selected by a reference of a broken claim.
    Broken,
}

impl UsageStatus {
    /// Lowercase name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Excluded => "excluded",
            Self::Unused => "unused",
            Self::Matched => "matched",
            Self::Stale => "stale",
            Self::Broken => "broken",
        }
    }
}

/// Non-blank line counts of usage coverage.
#[derive(Debug, Clone, Default, Serialize)]
pub struct UsageCounts {
    /// Lines selected by matched claims.
    pub matched: usize,
    /// Lines selected by stale claims.
    pub stale: usize,
    /// Lines selected by broken claims.
    pub broken: usize,
    /// In-scope lines no claim selects.
    pub unused: usize,
    /// Lines outside the declared scope.
    pub excluded: usize,
}

impl UsageCounts {
    /// Non-blank lines in scope.
    pub fn in_scope(&self) -> usize {
        self.matched + self.stale + self.broken + self.unused
    }

    fn add(&mut self, other: &Self) {
        self.matched += other.matched;
        self.stale += other.stale;
        self.broken += other.broken;
        self.unused += other.unused;
        self.excluded += other.excluded;
    }

    /// Share of in-scope lines that some claim selects (0 without lines).
    pub fn ratio(&self) -> f64 {
        share(self.matched + self.stale + self.broken, self.in_scope())
    }

    /// Share of in-scope lines that a matched claim selects (0 without lines).
    pub fn matched_ratio(&self) -> f64 {
        share(self.matched, self.in_scope())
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
    /// Claims (`<id>#<claim>`) whose references select these lines.
    pub claims: Vec<String>,
}

/// Usage coverage of one file of a subject.
#[derive(Debug, Clone, Serialize)]
pub struct UsageFile {
    /// Path inside a directory subject (`None` for a file subject).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Share of in-scope non-blank lines some claim selects.
    pub ratio: f64,
    /// Share of in-scope non-blank lines a matched claim selects.
    pub matched_ratio: f64,
    /// Share of in-scope non-blank lines some reference that is not broad selects.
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
    /// Claims (`<id>#<claim>`) that reference it anyway.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub claims: Vec<String>,
}

/// Usage coverage of one pair: how much of its current version the references of claims
/// select.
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
    /// Share of in-scope non-blank lines some claim selects.
    pub ratio: f64,
    /// Share of in-scope non-blank lines a matched claim selects.
    pub matched_ratio: f64,
    /// Share of in-scope non-blank lines some reference that is not broad selects.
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
    /// Claims whose reference names another revision than the current one (not counted).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub other_revision: Vec<String>,
    /// References and scope entries that do not resolve in the current version.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unresolved: Vec<String>,
}

/// One reference of a claim.
#[derive(Debug, Clone)]
struct Use {
    target: String,
    path: Option<String>,
    selector: Option<Selector>,
    revision: Option<ObjectId>,
    health: ClaimHealth,
    claim: String,
    broad: Option<String>,
}

/// Every reference of every claim of `from` (all pairs when `None`).
fn collect_uses(
    project: &Project,
    inspect: &Inspection<'_>,
    from: Option<&[&Pair]>,
) -> Result<Vec<Use>> {
    let mut out = Vec::new();
    for other in project.pairs() {
        if from.is_some_and(|f| !f.iter().any(|p| p.id == other.id)) {
            continue;
        }
        let evals = claim_selections(inspect, project, other)?;
        for ((claim, _), eval) in other.file.all_claims().into_iter().zip(&evals) {
            for r in &claim.evidence {
                out.push(Use {
                    target: r.id().to_owned(),
                    path: r.path().map(|p| p.trim_matches('/').to_owned()),
                    selector: r.selector().cloned(),
                    revision: match r.version() {
                        RefVersion::Revision(v) => Some(v),
                        RefVersion::Current => None,
                    },
                    health: eval.status.health,
                    claim: format!("{}#{}", other.id, claim.id),
                    broad: broad_note(claim)?,
                });
            }
        }
    }
    Ok(out)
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
    let uses = collect_uses(project, &inspect, from)?;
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
    let definition = Definition::read(pair)?;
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
        let mut spans: Vec<(span_select::Span, UsageStatus, String, Option<String>)> = Vec::new();
        for u in here {
            let status = match u.health {
                ClaimHealth::Matched => UsageStatus::Matched,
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
            spans.push((span, status, u.claim.clone(), u.broad.clone()));
        }
        let mask = scope_mask(&definition.scope, file.as_deref(), &text, &mut unresolved);
        let cov =
            span_select::Coverage::new(&text, spans.iter().map(|(s, st, _, _)| (s.clone(), *st)));
        let blank: Vec<bool> = cov.lines().iter().map(|l| l.blank).collect();
        let file_total = (0..blank.len()).filter(|&i| !blank[i] && mask[i]).count();
        let mut narrow_lines = vec![false; blank.len()];
        for (span, _, claim, ack) in &spans {
            let selected = counted(&blank, &mask, &span.lines);
            if config.is_broad(selected, file_total) {
                broad.push(BroadRange {
                    claim: claim.clone(),
                    target: pair.id.clone(),
                    path: file.clone(),
                    lines: (*span.lines.start(), *span.lines.end()),
                    selected,
                    total: file_total,
                    share: share(selected, file_total),
                    acknowledged: ack.clone(),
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
            .filter(|&i| !blank[i] && mask[i] && narrow_lines[i])
            .count();
        narrow_total += narrow;
        let mut c = UsageCounts::default();
        let mut lines = Vec::with_capacity(n);
        for (i, line) in cov.lines().iter().enumerate() {
            let status = if mask.get(i).copied().unwrap_or(false) {
                line.status.unwrap_or(UsageStatus::Unused)
            } else {
                UsageStatus::Excluded
            };
            lines.push(status);
            if line.blank {
                continue;
            }
            match status {
                UsageStatus::Matched => c.matched += 1,
                UsageStatus::Stale => c.stale += 1,
                UsageStatus::Broken => c.broken += 1,
                UsageStatus::Unused => c.unused += 1,
                UsageStatus::Excluded => c.excluded += 1,
            }
        }
        let mut segments: Vec<UsageSegment> = Vec::new();
        for (i, status) in lines.iter().enumerate() {
            let l = i + 1;
            let mut claims: Vec<String> = spans
                .iter()
                .filter(|(s, _, _, _)| s.lines.contains(&l))
                .map(|(_, _, c, _)| c.clone())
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
            narrow_ratio: share(narrow, c.in_scope()),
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
        narrow_ratio: share(narrow_total, counts.in_scope()),
        counts,
        broad,
        files,
        skipped,
        other_revision,
        unresolved,
    })
}
