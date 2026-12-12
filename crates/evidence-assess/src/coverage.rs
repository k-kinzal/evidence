//! Coverage reports for Evidence subjects and inbound citations.

use std::io::Write as _;

use anyhow::Result;
use clap::Args;
use evidence::format::ObjectId;
use evidence::{ClaimState, Project};
use evidence_assess::report::{LineStatus, UsageStatus};
use serde::Serialize;

use crate::{say, warn_line};

const EXIT_PROBLEMS: i32 = 1;
const JSON_VERSION: u32 = 1;

struct Coverage<'a> {
    project: &'a Project,
    out: Out,
}

#[derive(Debug, Args)]
pub(crate) struct CoverageArgs {
    /// Ids or paths: a subject or evidence file, a directory of them, or a file or directory inside a
    /// directory subject (with --used). None: all knowledge.
    targets: Vec<String>,
    /// Usage coverage: how much of each target citing entries select.
    #[arg(long)]
    used: bool,
    /// With --used: count only the entries of this knowledge (ids or paths).
    #[arg(long, requires = "used", value_name = "TARGET")]
    from: Vec<String>,
    /// With --used: one row per file of a directory subject.
    #[arg(long, requires = "used")]
    files: bool,
    /// List broad ranges of the targets and broad references to them; fail if any exist.
    #[arg(long, conflicts_with_all = ["used", "min"])]
    broad: bool,
    /// Fail if the matched share is below this percentage.
    #[arg(long, value_name = "PERCENT")]
    min: Option<f64>,
    /// Print every line with its status.
    #[arg(long)]
    lines: bool,
}

pub(crate) fn run(project: &Project, args: &CoverageArgs, json: bool) -> Result<i32> {
    let CoverageArgs {
        targets,
        used,
        from,
        files,
        broad,
        min,
        lines,
    } = args;
    if let Some(percent) = min {
        anyhow::ensure!(
            (0.0..=100.0).contains(percent),
            "--min must be between 0 and 100"
        );
    }
    let ctx = &Coverage {
        project,
        out: Out::new(json),
    };
    if *broad {
        run_broad(ctx, targets)
    } else if *used {
        run_usage(ctx, targets, from, *min, *lines, *files)
    } else if let [target] = targets.as_slice()
        && ctx.project.select(std::slice::from_ref(target))?.len() == 1
    {
        run_coverage(ctx, target, *min, *lines)
    } else {
        run_coverages(ctx, targets, *min, *lines)
    }
}

fn run_coverage(ctx: &Coverage<'_>, target: &str, min: Option<f64>, lines: bool) -> Result<i32> {
    let project = ctx.project;
    let knowledge = project.find(target)?;
    let report = evidence_assess::report::coverage(project, knowledge)?;
    let below = below_minimum(report.counts.matched, report.counts.total(), min);
    if ctx.out.json {
        ctx.out.emit("coverage", &report)?;
        return Ok(if below { EXIT_PROBLEMS } else { 0 });
    }
    let o = &ctx.out;
    let c = &report.counts;
    say!(
        "{} {}  {:.1}% backed; without broad claims {:.1}%",
        o.paint(&report.subject, Style::Bold),
        o.paint(short(&report.snapshot), Style::Dim),
        report.ratio * 100.0,
        report.narrow_ratio * 100.0,
    );
    if report.working_differs {
        warn_line!(
            "note: the working file differs from the adopted version; coverage is of the adopted version"
        );
    }
    say!(
        "  matched {}  suspect {}  stale {}  broken {}  uncovered {}  (non-blank lines)",
        c.matched,
        c.suspect,
        c.stale,
        c.broken,
        c.uncovered,
    );
    for b in &report.broad {
        print_broad(*o, b);
    }
    if lines {
        let text = project.snapshot_text(&report.snapshot)?;
        for (i, (line, status)) in text.lines().zip(&report.lines).enumerate() {
            say!("{} {:>5} | {line}", o.line_status(*status), i + 1);
        }
    } else {
        for seg in &report.segments {
            let range = if seg.start == seg.end {
                seg.start.to_string()
            } else {
                format!("{}-{}", seg.start, seg.end)
            };
            say!(
                "  {} lines {:<9} {}",
                o.line_status(seg.status),
                range,
                o.paint(seg.claims.join(", "), Style::Dim)
            );
        }
    }
    for claim in &report.claims {
        let lines = claim
            .lines
            .map_or_else(|| "?".into(), |(a, b)| format!("{a}-{b}"));
        say!(
            "  claim {} {:<24} lines {lines}  {}",
            o.claim(claim.state),
            claim.id,
            o.paint(
                claim
                    .reasons
                    .iter()
                    .map(|r| r.message.as_str())
                    .collect::<Vec<_>>()
                    .join("; "),
                Style::Dim
            )
        );
        if let Some(s) = &claim.suggestion {
            say!("        hint: {s}");
        }
    }
    Ok(if below { EXIT_PROBLEMS } else { 0 })
}

#[allow(clippy::cast_precision_loss)]
fn below_minimum(matched: usize, total: usize, min: Option<f64>) -> bool {
    min.is_some_and(|m| (matched as f64 * 100.0) / (total.max(1) as f64) < m)
}

fn pct(x: f64) -> String {
    format!("{:5.1}%", x * 100.0)
}

fn print_broad(o: Out, b: &evidence_assess::report::BroadRange) {
    let at = b
        .path
        .as_deref()
        .map_or_else(|| b.target.clone(), |p| format!("{}:{p}", b.target));
    say!(
        "  {} {}  {at}#{}-{}  {}/{} lines ({:.0}%)",
        o.paint("broad", Style::Yellow),
        b.claim,
        b.lines.0,
        b.lines.1,
        b.selected,
        b.total,
        b.share * 100.0,
    );
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn slice_empty(slice: &&[serde_json::Value]) -> bool {
    slice.is_empty()
}

/// Subject coverage of several subjects: one row each and the total.
fn run_coverages(
    ctx: &Coverage<'_>,
    targets: &[String],
    min: Option<f64>,
    lines: bool,
) -> Result<i32> {
    let project = ctx.project;
    let mut reports = Vec::new();
    let mut skipped = Vec::new();
    let mut errors = Vec::new();
    for knowledge in project.select(targets)? {
        match evidence_assess::report::coverage(project, knowledge) {
            Ok(report) => reports.push(report),
            Err(e) => {
                let item = serde_json::json!({ "id": knowledge.id, "reason": e.to_string() });
                if matches!(e, evidence::Error::NonTextSubject(_)) {
                    skipped.push(item);
                } else {
                    errors.push(item);
                }
            }
        }
    }
    let mut total = evidence_assess::report::CoverageCounts::default();
    let mut n_matched = 0.0;
    for r in &reports {
        let c = &r.counts;
        total.matched += c.matched;
        total.suspect += c.suspect;
        total.stale += c.stale;
        total.broken += c.broken;
        total.uncovered += c.uncovered;
        #[allow(clippy::cast_precision_loss)]
        let t = c.total() as f64;
        n_matched += r.narrow_ratio * t;
    }
    #[allow(clippy::cast_precision_loss)]
    let all = total.total() as f64;
    let ratio = |n: f64| if all == 0.0 { 0.0 } else { n / all };
    #[allow(clippy::cast_precision_loss)]
    let matched = ratio(total.matched as f64);
    let below = below_minimum(total.matched, total.total(), min) || !errors.is_empty();
    let broad: usize = reports.iter().map(|r| r.broad.len()).sum();
    if ctx.out.json {
        #[derive(serde::Serialize)]
        struct CoverageSummary<'a> {
            reports: &'a [evidence_assess::report::CoverageReport],
            skipped: &'a [serde_json::Value],
            #[serde(skip_serializing_if = "slice_empty")]
            errors: &'a [serde_json::Value],
            counts: &'a evidence_assess::report::CoverageCounts,
            ratio: f64,
            narrow_ratio: f64,
            broad: usize,
        }
        ctx.out.emit(
            "coverage",
            &CoverageSummary {
                reports: &reports,
                skipped: &skipped,
                errors: &errors,
                counts: &total,
                ratio: matched,
                narrow_ratio: ratio(n_matched),
                broad,
            },
        )?;
        return Ok(if below { EXIT_PROBLEMS } else { 0 });
    }
    let o = &ctx.out;
    say!(
        "{}",
        o.paint("backed   narrow   lines  broad  id", Style::Dim)
    );
    for r in &reports {
        say!(
            "{}   {}  {:>6}  {:>5}  {}",
            pct(r.ratio),
            pct(r.narrow_ratio),
            r.counts.total(),
            r.broad.len(),
            r.id
        );
        if lines {
            let text = project.snapshot_text(&r.snapshot)?;
            for (i, (line, status)) in text.lines().zip(&r.lines).enumerate() {
                say!("{} {:>5} | {line}", o.line_status(*status), i + 1);
            }
        }
    }
    say!(
        "{}   {}  {:>6}  {:>5}  {}",
        pct(matched),
        pct(ratio(n_matched)),
        total.total(),
        broad,
        o.paint(format!("total ({} subjects)", reports.len()), Style::Bold)
    );
    if !skipped.is_empty() {
        say!(
            "  skipped {} subject(s) that are not text; see --used",
            skipped.len()
        );
    }
    for item in &errors {
        warn_line!("cannot count {}: {}", item["id"], item["reason"]);
    }
    Ok(if below { EXIT_PROBLEMS } else { 0 })
}

/// Usage coverage of the targets.
fn run_usage(
    ctx: &Coverage<'_>,
    targets: &[String],
    from: &[String],
    min: Option<f64>,
    lines: bool,
    files: bool,
) -> Result<i32> {
    let project = ctx.project;
    let located = project.locate(targets)?;
    let from_knowledge = if from.is_empty() {
        None
    } else {
        Some(project.select(from)?)
    };
    let results = evidence_assess::report::usage(project, &located, from_knowledge.as_deref())?;
    let mut reports = Vec::new();
    let mut skipped = Vec::new();
    for (id, r) in results {
        match r {
            Ok(r) => reports.push(r),
            Err(e) => skipped.push(serde_json::json!({ "id": id, "reason": e.to_string() })),
        }
    }
    let mut total = evidence_assess::report::UsageCounts::default();
    let mut narrow = 0usize;
    for r in &reports {
        let c = &r.counts;
        total.matched += c.matched;
        total.suspect += c.suspect;
        total.stale += c.stale;
        total.broken += c.broken;
        total.unused += c.unused;
        narrow += r.files.iter().map(|f| f.narrow).sum::<usize>();
    }
    #[allow(clippy::cast_precision_loss)]
    let narrow_ratio = if total.total() == 0 {
        0.0
    } else {
        narrow as f64 / total.total() as f64
    };
    let below = (!targets.is_empty() && !skipped.is_empty())
        || below_minimum(total.matched, total.total(), min);
    let broad: usize = reports.iter().map(|r| r.broad.len()).sum();
    if ctx.out.json {
        #[derive(serde::Serialize)]
        struct UsageSummary<'a> {
            reports: &'a [evidence_assess::report::UsageReport],
            skipped: &'a [serde_json::Value],
            counts: &'a evidence_assess::report::UsageCounts,
            ratio: f64,
            matched_ratio: f64,
            narrow_ratio: f64,
            broad: usize,
        }
        ctx.out.emit(
            "usage",
            &UsageSummary {
                reports: &reports,
                skipped: &skipped,
                counts: &total,
                ratio: total.ratio(),
                matched_ratio: total.matched_ratio(),
                narrow_ratio,
                broad,
            },
        )?;
        return Ok(if below { EXIT_PROBLEMS } else { 0 });
    }
    let o = &ctx.out;
    say!(
        "{}",
        o.paint(
            "used     matched  narrow   lines  broad  target",
            Style::Dim
        )
    );
    let row = |c: &evidence_assess::report::UsageCounts, n: f64, b: usize, name: String| {
        say!(
            "{}   {}   {}  {:>6}  {:>5}  {name}",
            pct(c.ratio()),
            pct(c.matched_ratio()),
            pct(n),
            c.total(),
            b
        );
    };
    for r in &reports {
        let name = r
            .within
            .as_deref()
            .map_or_else(|| r.id.clone(), |w| format!("{}:{w}", r.id));
        row(&r.counts, r.narrow_ratio, r.broad.len(), name);
        if files || r.within.is_some() && r.files.len() > 1 {
            for f in &r.files {
                let b = r.broad.iter().filter(|x| x.path == f.path).count();
                row(
                    &f.counts,
                    f.narrow_ratio,
                    b,
                    format!("  {}", f.path.as_deref().unwrap_or("")),
                );
            }
        }
    }
    if reports.len() > 1 {
        row(
            &total,
            narrow_ratio,
            broad,
            o.paint(format!("total ({} subjects)", reports.len()), Style::Bold),
        );
    }
    for r in &reports {
        for b in &r.broad {
            print_broad(*o, b);
        }
        for s in &r.skipped {
            say!(
                "  {} {}:{}  {}{}",
                o.paint("skipped", Style::Dim),
                r.id,
                s.path.as_deref().unwrap_or(""),
                s.reason,
                if s.claims.is_empty() {
                    String::new()
                } else {
                    format!(" (referenced by {})", s.claims.join(", "))
                }
            );
        }
        for u in &r.unresolved {
            say!("  {} {u}", o.paint("unresolved", Style::Yellow));
        }
        if !r.other_revision.is_empty() {
            say!(
                "  {} {} claim(s) reference another revision of {} (not counted)",
                o.paint("note", Style::Dim),
                r.other_revision.len(),
                r.id
            );
        }
    }
    for s in &skipped {
        say!("  {} {}", o.paint("skipped", Style::Dim), s);
    }
    if lines {
        if let ([r], true) = (reports.as_slice(), true)
            && let [f] = r.files.as_slice()
        {
            let text = project
                .inspect()
                .subject(&r.id, evidence::format::RefVersion::Current)?
                .text(f.path.as_deref())?;
            for (i, (line, status)) in text.lines().zip(&f.lines).enumerate() {
                say!("{} {:>5} | {line}", o.usage_status(*status), i + 1);
            }
        } else {
            warn_line!("--lines needs exactly one file");
        }
    }
    Ok(if below { EXIT_PROBLEMS } else { 0 })
}

/// Broad ranges of the targets and broad references to them.
fn run_broad(ctx: &Coverage<'_>, targets: &[String]) -> Result<i32> {
    let project = ctx.project;
    let knowledge = project.select(targets)?;
    let mut found: Vec<evidence_assess::report::BroadRange> = Vec::new();
    let mut errors = Vec::new();
    for knowledge in &knowledge {
        match evidence_assess::report::coverage(project, knowledge) {
            Ok(report) => found.extend(report.broad),
            Err(evidence::Error::NonTextSubject(_)) => {}
            Err(error) => {
                errors.push(serde_json::json!({"id": knowledge.id, "reason": error.to_string()}));
            }
        }
    }
    let located: Vec<_> = knowledge.iter().map(|p| (*p, None)).collect();
    for (id, result) in evidence_assess::report::usage(project, &located, None)? {
        match result {
            Ok(report) => found.extend(report.broad),
            Err(error) => errors.push(serde_json::json!({"id": id, "reason": error.to_string()})),
        }
    }
    let failed = !errors.is_empty();
    let cfg = evidence_assess::policy::load(project)?;
    if ctx.out.json {
        #[derive(serde::Serialize)]
        struct BroadSummary<'a> {
            broad_share: f64,
            broad_min_lines: usize,
            broad: &'a [evidence_assess::report::BroadRange],
            #[serde(skip_serializing_if = "slice_empty")]
            errors: &'a [serde_json::Value],
        }
        ctx.out.emit(
            "broad",
            &BroadSummary {
                broad_share: cfg
                    .broad_share
                    .unwrap_or(evidence_assess::policy::CoveragePolicy::DEFAULT_BROAD_SHARE),
                broad_min_lines: cfg
                    .broad_min_lines
                    .unwrap_or(evidence_assess::policy::CoveragePolicy::DEFAULT_BROAD_MIN_LINES),
                broad: &found,
                errors: &errors,
            },
        )?;
        return Ok(if !found.is_empty() || failed {
            EXIT_PROBLEMS
        } else {
            0
        });
    }
    let o = &ctx.out;
    say!(
        "{}",
        o.paint(
            format!(
                "broad: a range over {:.0}% of the counted lines of a file of at least {} lines",
                cfg.broad_share
                    .unwrap_or(evidence_assess::policy::CoveragePolicy::DEFAULT_BROAD_SHARE)
                    * 100.0,
                cfg.broad_min_lines
                    .unwrap_or(evidence_assess::policy::CoveragePolicy::DEFAULT_BROAD_MIN_LINES)
            ),
            Style::Dim
        )
    );
    for b in &found {
        print_broad(*o, b);
    }
    say!("{} broad range(s)", found.len());
    for item in &errors {
        warn_line!("cannot count {}: {}", item["id"], item["reason"]);
    }
    Ok(if !found.is_empty() || failed {
        EXIT_PROBLEMS
    } else {
        0
    })
}

fn short(id: &str) -> String {
    id.parse::<ObjectId>()
        .map_or_else(|_| id.to_owned(), |o| o.short())
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Style {
    Bold,
    Dim,
    Green,
    Yellow,
    Red,
    Magenta,
}

impl Style {
    fn code(self) -> &'static str {
        match self {
            Self::Bold => "1",
            Self::Dim => "2",
            Self::Green => "32",
            Self::Yellow => "33",
            Self::Red => "31",
            Self::Magenta => "35",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Out {
    json: bool,
    color: bool,
}

impl Out {
    fn new(json: bool) -> Self {
        use std::io::IsTerminal as _;
        let color = std::env::var_os("NO_COLOR").is_none() && std::io::stdout().is_terminal();
        Self { json, color }
    }

    fn paint(self, text: impl AsRef<str>, style: Style) -> String {
        if self.color {
            format!("\x1b[{}m{}\x1b[0m", style.code(), text.as_ref())
        } else {
            text.as_ref().to_owned()
        }
    }

    fn claim(self, health: ClaimState) -> String {
        let style = match health {
            ClaimState::Matched => Style::Green,
            ClaimState::Suspect | ClaimState::Stale => Style::Yellow,
            ClaimState::Broken => Style::Red,
        };
        self.paint(format!("{:<8}", health.as_str()), style)
    }

    fn line_status(self, s: LineStatus) -> String {
        let style = match s {
            LineStatus::Matched => Style::Green,
            LineStatus::Suspect | LineStatus::Stale => Style::Yellow,
            LineStatus::Broken => Style::Red,
            LineStatus::Uncovered => Style::Magenta,
        };
        self.paint(format!("{:<9}", s.as_str()), style)
    }

    fn usage_status(self, s: UsageStatus) -> String {
        let style = match s {
            UsageStatus::Matched => Style::Green,
            UsageStatus::Suspect | UsageStatus::Stale => Style::Yellow,
            UsageStatus::Broken => Style::Red,
            UsageStatus::Unused => Style::Magenta,
        };
        self.paint(format!("{:<9}", s.as_str()), style)
    }

    /// Prints `{"version": 1, "<key>": value}`.
    #[allow(clippy::unused_self)]
    fn emit<T: Serialize>(self, key: &str, value: &T) -> anyhow::Result<()> {
        let mut obj = serde_json::Map::new();
        obj.insert("version".into(), JSON_VERSION.into());
        obj.insert(key.into(), serde_json::to_value(value)?);
        let mut stdout = std::io::stdout().lock();
        serde_json::to_writer_pretty(&mut stdout, &serde_json::Value::Object(obj))?;
        writeln!(stdout)?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/coverage.rs"]
mod tests;
