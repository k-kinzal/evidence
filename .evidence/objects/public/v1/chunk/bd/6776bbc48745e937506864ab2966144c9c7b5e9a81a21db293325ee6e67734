//! Coverage reports for Evidence subjects and inbound citations.

use std::collections::BTreeMap;
use std::io::Write as _;

use anyhow::Result;
use clap::Args;
use evidence::format::ObjectId;
use evidence::{ClaimState, Project};
use evidence_assess::policy::below_minimum;
use evidence_assess::report::{Coverage, LineStatus, UsageStatus};
use serde::Serialize;

use crate::{say, warn_line};

const EXIT_PROBLEMS: i32 = 1;
const JSON_VERSION: u32 = 1;

struct Display<'a> {
    project: &'a Project,
    coverage: Coverage<'a>,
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
    let ctx = &Display {
        project,
        coverage: Coverage::new(project)?,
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

fn run_coverage(ctx: &Display<'_>, target: &str, min: Option<f64>, lines: bool) -> Result<i32> {
    let project = ctx.project;
    let knowledge = project.find(target)?;
    let report = ctx.coverage.subject(knowledge)?;
    let below = min.is_some_and(|m| below_minimum(report.ratio, m));
    if ctx.out.json {
        emit_json("coverage", &report)?;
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
    if c.unreliable > 0 {
        say!(
            "  unreliable {}  (of these lines, whatever their status)",
            c.unreliable
        );
    }
    for b in &report.broad {
        print_broad(*o, b);
    }
    if lines {
        let text = ctx.coverage.text(&report.id, &report.snapshot, None)?;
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
    for entry in &report.unreliable {
        if let Some(reason) = &entry.reason {
            say!("  unreliable {}  {reason}", entry.entry);
        }
        for ground in &entry.grounds {
            say!(
                "  unreliable {}  rests on {}#{}: {}{}",
                entry.entry,
                ground.id,
                ground.entry,
                ground.reason,
                ground.extent()
            );
        }
    }
    Ok(if below { EXIT_PROBLEMS } else { 0 })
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

/// Subject coverage of several subjects: one row each and the total.
fn run_coverages(
    ctx: &Display<'_>,
    targets: &[String],
    min: Option<f64>,
    lines: bool,
) -> Result<i32> {
    let project = ctx.project;
    let mut reports = Vec::new();
    let mut skipped = Vec::new();
    let mut errors = Vec::new();
    for knowledge in project.select(targets)? {
        match ctx.coverage.subject(knowledge) {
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
    for r in &reports {
        total += &r.counts;
    }
    let matched = total.ratio();
    let narrow_ratio = total.narrow_ratio();
    let below = min.is_some_and(|m| below_minimum(matched, m)) || !errors.is_empty();
    let broad: usize = reports.iter().map(|r| r.broad.len()).sum();
    if ctx.out.json {
        #[derive(serde::Serialize)]
        struct CoverageSummary<'a> {
            reports: &'a [evidence_assess::report::CoverageReport],
            skipped: &'a [serde_json::Value],
            #[serde(skip_serializing_if = "<[serde_json::Value]>::is_empty")]
            errors: &'a [serde_json::Value],
            counts: &'a evidence_assess::report::CoverageCounts,
            ratio: f64,
            narrow_ratio: f64,
            broad: usize,
        }
        emit_json(
            "coverage",
            &CoverageSummary {
                reports: &reports,
                skipped: &skipped,
                errors: &errors,
                counts: &total,
                ratio: matched,
                narrow_ratio,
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
            let text = ctx.coverage.text(&r.id, &r.snapshot, None)?;
            for (i, (line, status)) in text.lines().zip(&r.lines).enumerate() {
                say!("{} {:>5} | {line}", o.line_status(*status), i + 1);
            }
        }
    }
    say!(
        "{}   {}  {:>6}  {:>5}  {}",
        pct(matched),
        pct(narrow_ratio),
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
    ctx: &Display<'_>,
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
    let results = ctx.coverage.usage(&located, from_knowledge.as_deref())?;
    let mut reports = Vec::new();
    let mut skipped = Vec::new();
    for (id, r) in results {
        match r {
            Ok(r) => reports.push(r),
            Err(e) => skipped.push(serde_json::json!({ "id": id, "reason": e.to_string() })),
        }
    }
    let mut total = evidence_assess::report::UsageCounts::default();
    for r in &reports {
        total += &r.counts;
    }
    let narrow_ratio = total.narrow_ratio();
    let below = (!targets.is_empty() && !skipped.is_empty())
        || min.is_some_and(|m| below_minimum(total.matched_ratio(), m));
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
        emit_json(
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
        if let [r] = reports.as_slice()
            && let [f] = r.files.as_slice()
        {
            let text = ctx.coverage.text(&r.id, &r.snapshot, f.path.as_deref())?;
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
fn run_broad(ctx: &Display<'_>, targets: &[String]) -> Result<i32> {
    #[derive(Serialize, PartialEq)]
    struct Thresholds {
        broad_share: f64,
        broad_min_lines: usize,
    }
    let project = ctx.project;
    let knowledge = project.select(targets)?;
    let mut found: Vec<evidence_assess::report::BroadRange> = Vec::new();
    let mut errors = Vec::new();
    for knowledge in &knowledge {
        match ctx.coverage.subject(knowledge) {
            Ok(report) => found.extend(report.broad),
            Err(evidence::Error::NonTextSubject(_)) => {}
            Err(error) => {
                errors.push(serde_json::json!({"id": knowledge.id, "reason": error.to_string()}));
            }
        }
    }
    let located: Vec<_> = knowledge.iter().map(|p| (*p, None)).collect();
    for (id, result) in ctx.coverage.usage(&located, None)? {
        match result {
            Ok(report) => found.extend(report.broad),
            Err(error) => errors.push(serde_json::json!({"id": id, "reason": error.to_string()})),
        }
    }
    let failed = !errors.is_empty();
    let cfg = ctx.coverage.defaults();
    let thresholds = |policy: &evidence_assess::policy::CoveragePolicy| Thresholds {
        broad_share: policy.effective_broad_share(),
        broad_min_lines: policy.effective_broad_min_lines(),
    };
    let mut overrides = BTreeMap::new();
    for subject in &knowledge {
        let effective = thresholds(&ctx.coverage.policy(subject)?);
        if effective != thresholds(cfg) {
            overrides.insert(subject.id.as_str(), effective);
        }
    }
    if ctx.out.json {
        #[derive(serde::Serialize)]
        struct BroadSummary<'a> {
            broad_share: f64,
            broad_min_lines: usize,
            #[serde(skip_serializing_if = "BTreeMap::is_empty")]
            overrides: &'a BTreeMap<&'a str, Thresholds>,
            broad: &'a [evidence_assess::report::BroadRange],
            #[serde(skip_serializing_if = "<[serde_json::Value]>::is_empty")]
            errors: &'a [serde_json::Value],
        }
        emit_json(
            "broad",
            &BroadSummary {
                broad_share: cfg.effective_broad_share(),
                broad_min_lines: cfg.effective_broad_min_lines(),
                overrides: &overrides,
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
                cfg.effective_broad_share() * 100.0,
                cfg.effective_broad_min_lines()
            ),
            Style::Dim
        )
    );
    for (id, t) in &overrides {
        say!(
            "  {id} uses over {}% of at least {} counted lines",
            t.broad_share * 100.0,
            t.broad_min_lines
        );
    }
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
}

/// Prints `{"version": 1, "<key>": value}`.
fn emit_json<T: Serialize>(key: &str, value: &T) -> anyhow::Result<()> {
    let mut obj = serde_json::Map::new();
    obj.insert("version".into(), JSON_VERSION.into());
    obj.insert(key.into(), serde_json::to_value(value)?);
    let mut stdout = std::io::stdout().lock();
    serde_json::to_writer_pretty(&mut stdout, &serde_json::Value::Object(obj))?;
    writeln!(stdout)?;
    Ok(())
}

#[cfg(test)]
#[path = "tests/coverage.rs"]
mod tests;
