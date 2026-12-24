//! Command implementations.

use std::path::Path;

use anyhow::{Context, Result};
use evidence_client::{
    ClaimState, Client, Diagnostic, Error, Layer, ObjectId, PinOptions, RecordKind,
    Reproducibility, RunStatus, Severity, StatusReport, SyncIssue, SyncOptions, UpdateOptions,
    UpdateReport,
};

#[derive(Debug, Clone, Copy, Default)]
struct DiffFilter {
    definition: bool,
    subject: bool,
    stat: bool,
}

use crate::cli::{Cli, Command, ConfigCommand};
use crate::output::{Out, Style, emit_json};
use crate::say;

const EXIT_PROBLEMS: i32 = 1;

struct Ctx {
    client: Client,
    out: Out,
}

pub(crate) fn run(cli: Cli) -> Result<i32> {
    let cwd = match &cli.directory {
        Some(d) => std::fs::canonicalize(d)
            .with_context(|| format!("cannot use directory {}", d.display()))?,
        None => std::env::current_dir()?,
    };
    let ctx = Ctx {
        client: Client::new(cwd),
        out: Out::new(cli.json, cli.color),
    };
    match cli.command {
        Command::Init { path, bare } => init(&ctx, path.as_deref(), bare),
        Command::Clone {
            remote,
            destination,
        } => {
            let (root, report) = ctx.client.clone_peer(&remote, destination.as_deref())?;
            if !ctx.out.json {
                say!("Cloned evidence project in {}", root.display());
            }
            show_update(&ctx, &report)
        }
        Command::Push { remote } => {
            let report = ctx.client.push(remote.as_deref())?;
            if ctx.out.json {
                emit_json("push", &report)?;
            } else {
                say!(
                    "Sent {} record(s) and {} object part(s).",
                    report.records,
                    report.objects
                );
                for item in report.unshared {
                    say!("Local or unavailable  {item}");
                }
            }
            Ok(0)
        }
        Command::Branch { name, delete } => {
            if let Some(name) = name {
                ctx.client.change_branch(&name, delete)?;
                if ctx.out.json {
                    emit_json(
                        "branch",
                        &serde_json::json!({ "name": name, "deleted": delete }),
                    )?;
                }
            } else {
                let (current, branches) = ctx.client.branches()?;
                if ctx.out.json {
                    emit_json(
                        "branches",
                        &serde_json::json!({ "current": current, "names": branches }),
                    )?;
                } else {
                    for name in branches {
                        let marker = if name == current { '*' } else { ' ' };
                        say!("{marker} {name}");
                    }
                }
            }
            Ok(0)
        }
        Command::Switch { branch } => {
            ctx.client.switch_branch(&branch)?;
            if ctx.out.json {
                emit_json("switch", &serde_json::json!({ "branch": branch }))?;
            } else {
                say!("Switched to {branch}.");
            }
            Ok(0)
        }
        Command::Merge { branch } => {
            let issues = ctx.client.merge_branch(&branch)?;
            show_issues(&ctx, "merge", &issues)?;
            Ok(i32::from(!issues.is_empty()))
        }
        Command::Resolve { id, take } => {
            let version = ctx.client.resolve_version(&id, take.as_deref())?;
            if ctx.out.json {
                emit_json(
                    "resolve",
                    &serde_json::json!({ "id": id, "version": version }),
                )?;
            } else if let Some(version) = version {
                say!("Resolved {id} at {}.", version.short());
            } else {
                say!("Wrote conflict markers for {id}.");
            }
            Ok(0)
        }
        Command::Revert { target } => {
            let (id, created) = ctx.client.revert_version(&target)?;
            if ctx.out.json {
                emit_json(
                    "revert",
                    &serde_json::json!({ "id": id, "version": created }),
                )?;
            } else {
                say!("Recorded {} for {id}.", created.short());
            }
            Ok(0)
        }
        Command::Log { id, branch, all } => show_log(&ctx, &id, branch.as_deref(), all),
        Command::Diff {
            target,
            other,
            definition,
            subject,
            stat,
        } => show_diff(
            &ctx,
            &target,
            other.as_deref(),
            DiffFilter {
                definition,
                subject,
                stat,
            },
        ),
        Command::Gc => {
            let report = ctx.client.gc()?;
            if ctx.out.json {
                emit_json("gc", &report)?;
            } else {
                say!(
                    "Checked {} record(s) and object(s). Removed {} unreferenced snapshot(s).",
                    report.checked,
                    report.removed
                );
                for id in &report.corrupt {
                    say!("Corrupt object {id}");
                }
            }
            Ok(i32::from(!report.corrupt.is_empty()))
        }
        Command::Update(args) => run_update(&ctx, args),
        Command::Reproduce { targets } => run_reproduce(&ctx, &targets),
        Command::Status => show_status(&ctx),
        Command::Config(cmd) => config(&ctx, cmd),
        Command::Extension(_) => unreachable!("extensions are dispatched before built-ins"),
    }
}

fn init(ctx: &Ctx, path: Option<&Path>, bare: bool) -> Result<i32> {
    let root = ctx.client.initialize(path, bare)?;
    if ctx.out.json {
        emit_json("init", &serde_json::json!({ "root": root, "bare": bare }))?;
    } else {
        say!("Initialized evidence project in {}", root.display());
    }
    Ok(0)
}

fn run_reproduce(ctx: &Ctx, targets: &[String]) -> Result<i32> {
    let report = ctx.client.reproduce(targets)?;
    let mismatched = report
        .results
        .iter()
        .any(|item| matches!(item.status, Reproducibility::Mismatch { .. }));
    if ctx.out.json {
        emit_json("reproduce", &report)?;
        return Ok(i32::from(mismatched));
    }
    for item in &report.results {
        match &item.status {
            Reproducibility::Reproduced { snapshot } => {
                say!(
                    "{} {}  {}",
                    ctx.out.paint("reproduced", Style::Green),
                    ctx.out.paint(&item.id, Style::Bold),
                    snapshot.short()
                );
            }
            Reproducibility::Mismatch { expected, actual } if expected == actual => {
                say!(
                    "{} {}  file and directory differ despite the same digest {}",
                    ctx.out.paint("mismatch  ", Style::Red),
                    ctx.out.paint(&item.id, Style::Bold),
                    expected.short()
                );
            }
            Reproducibility::Mismatch { expected, actual } => {
                say!(
                    "{} {}  expected {}, got {}",
                    ctx.out.paint("mismatch  ", Style::Red),
                    ctx.out.paint(&item.id, Style::Bold),
                    expected.short(),
                    actual.short()
                );
            }
            Reproducibility::NonReproducible { reason } => {
                say!(
                    "{} {}  {}",
                    ctx.out.paint("non-repro ", Style::Yellow),
                    ctx.out.paint(&item.id, Style::Bold),
                    reason
                );
            }
        }
    }
    Ok(i32::from(mismatched))
}

fn run_update(ctx: &Ctx, args: crate::cli::UpdateArgs) -> Result<i32> {
    if !args.pin.is_empty() {
        let report = match ctx.client.pin(
            &PinOptions {
                targets: args.pin,
                dry_run: args.dry_run,
                ..PinOptions::default()
            },
            args.offline,
        ) {
            Ok(report) => report,
            Err(Error::Conflict(message)) => {
                if ctx.out.json {
                    emit_json(
                        "pin",
                        &serde_json::json!({ "recorded": false, "error": message }),
                    )?;
                } else {
                    crate::warn_line!("Cannot pin: {message}");
                }
                return Ok(EXIT_PROBLEMS);
            }
            Err(error) => return Err(error.into()),
        };
        if ctx.out.json {
            emit_json("pin", &report)?;
        } else {
            for knowledge in &report.knowledge {
                if knowledge.failed.is_empty() {
                    say!(
                        "{} {}  {} claim(s)",
                        if report.recorded {
                            "Pinned"
                        } else {
                            "Would pin"
                        },
                        knowledge.id,
                        knowledge.pinned.len()
                    );
                }
                for problem in &knowledge.failed {
                    say!(
                        "Cannot pin {}  {}",
                        knowledge.id,
                        problem.reasons.join(", ")
                    );
                }
            }
        }
        return Ok(i32::from(report.has_failures()));
    }
    let report = ctx.client.update(
        &UpdateOptions {
            targets: args.targets,
            force: args.force,
            isolated: args.isolated,
            dry_run: args.dry_run,
            jobs: args.jobs,
        },
        &SyncOptions {
            offline: args.offline,
            branch: args.branch,
        },
    )?;
    show_update(ctx, &report)
}

fn show_update(ctx: &Ctx, report: &UpdateReport) -> Result<i32> {
    let code = i32::from(report.needs_attention());
    if ctx.out.json {
        emit_json("update", &report)?;
        return Ok(code);
    }
    let o = &ctx.out;
    if report.fetched > 0 {
        say!("Received {} record(s).", report.fetched);
    }
    show_issues(ctx, "update", &report.distributed)?;
    for diagnostic in &report.diagnostics {
        show_diagnostic(ctx, diagnostic);
    }
    for s in &report.skipped {
        say!("{} {}", o.paint("note     ", Style::Cyan), s.message);
    }
    for id in &report.restored {
        say!(
            "{} {}",
            o.paint("restored ", Style::Green),
            o.paint(id, Style::Bold)
        );
    }
    if report.runs.is_empty()
        && report.skipped.is_empty()
        && report.restored.is_empty()
        && report.distributed.is_empty()
        && report.diagnostics.is_empty()
        && report.fetched == 0
    {
        if report.dry_run {
            say!("No commands would run.");
        } else {
            say!("No commands were run.");
        }
    }
    for run in &report.runs {
        let status = match run.status {
            None => o.paint("would run", Style::Cyan),
            Some(RunStatus::Changed) => o.paint("changed  ", Style::Green),
            Some(RunStatus::Unchanged) => o.paint("unchanged", Style::Dim),
            Some(RunStatus::Failed) => o.paint("failed   ", Style::Red),
        };
        let mut detail = Vec::new();
        if let Some(c) = &run.content {
            detail.push(format!(
                "subject {} {}",
                if c.changed { "changed" } else { "unchanged" },
                short(&c.snapshot)
            ));
        }
        let reasons: Vec<&str> = run.reasons.iter().map(|r| r.message.as_str()).collect();
        say!(
            "{status} {}/{}  {}  {}",
            o.paint(&run.id, Style::Bold),
            run.command,
            detail.join(", "),
            o.paint(reasons.join("; "), Style::Dim)
        );
        if let Some(msg) = &run.message
            && run.status == Some(RunStatus::Failed)
        {
            say!("          {}", o.paint(msg, Style::Red));
        }
    }
    if !report.affected.is_empty() {
        say!(
            "{} {}",
            o.paint("Affected:", Style::Yellow),
            report.affected.join(", ")
        );
    }
    Ok(code)
}

fn short(id: &str) -> String {
    id.parse::<ObjectId>()
        .map_or_else(|_| id.to_owned(), |o| o.short())
}

fn show_status(ctx: &Ctx) -> Result<i32> {
    let report = ctx.client.status()?;
    if ctx.out.json {
        emit_json("status", &report)?;
        return Ok(0);
    }
    let StatusReport {
        knowledge,
        diagnostics,
        pending_adoptions: pending,
        distributed,
        unreliable,
    } = report;
    for status in &knowledge {
        say!(
            "{} {}  {}",
            ctx.out.currency(status.currency),
            status.id,
            status.subject
        );
        // The individual claim reasons below include the claim key and each cause.
        for reason in &status.reasons {
            if !matches!(
                reason.code,
                "claim-broken" | "claim-stale" | "claim-suspect"
            ) {
                say!("  {}", reason.message);
            }
        }
        for claim in status
            .claims
            .iter()
            .filter(|claim| claim.state != ClaimState::Matched)
        {
            for reason in &claim.reasons {
                say!("  #{} {}", claim.id, reason.message);
            }
        }
    }
    for diagnostic in &diagnostics {
        show_diagnostic(ctx, diagnostic);
    }
    show_issues(ctx, "status", &distributed)?;
    for entry in &unreliable {
        let label = ctx.out.paint("unreliable", Style::Yellow);
        if let Some(reason) = &entry.reason {
            say!("{label}  {}#{}  {reason}", entry.id, entry.entry);
        }
        for ground in &entry.grounds {
            say!(
                "{label}  {}#{}  rests on {}#{}: {}{}",
                entry.id,
                entry.entry,
                ground.id,
                ground.entry,
                ground.reason,
                ground.extent()
            );
        }
    }
    if pending > 0 {
        say!("{pending} interrupted adoption(s) will be completed by the next update.");
    }
    if knowledge.is_empty() && diagnostics.is_empty() && pending == 0 && distributed.is_empty() {
        say!("Everything is up to date.");
    }
    Ok(0)
}

fn show_diagnostic(ctx: &Ctx, diagnostic: &Diagnostic) {
    let severity = match diagnostic.severity {
        Severity::Error => ctx.out.paint("error", Style::Red),
        Severity::Warning => ctx.out.paint("warning", Style::Yellow),
    };
    let mut location = diagnostic
        .file
        .as_ref()
        .map_or_else(String::new, |file| format!(" {}", file.display()));
    if let Some(line) = diagnostic.line {
        location.push_str(&format!(":{line}"));
    }
    if let Some(pointer) = &diagnostic.pointer {
        location.push_str(&format!(" {pointer}"));
    }
    say!(
        "{severity}[{}]{location}: {}",
        diagnostic.code,
        diagnostic.message
    );
}

fn show_issues(ctx: &Ctx, kind: &str, issues: &[SyncIssue]) -> Result<()> {
    if ctx.out.json {
        emit_json(kind, &issues)?;
    } else {
        for issue in issues {
            say!("{}  {}  {}", issue.code, issue.id, issue.message);
        }
    }
    Ok(())
}

fn show_log(ctx: &Ctx, id: &str, branch: Option<&str>, all: bool) -> Result<i32> {
    let entries = ctx.client.version_log(id, branch, all)?;
    if ctx.out.json {
        emit_json("log", &entries)?;
    } else {
        for e in entries {
            let kind = match e.record.kind {
                RecordKind::Define => "define",
                RecordKind::Run => "run",
                RecordKind::Pin => "pin",
                RecordKind::Merge => "merge",
                RecordKind::Conflict => "conflict",
                RecordKind::Resolve => "resolve",
                RecordKind::Revert => "revert",
            };
            let parents: Vec<_> = e.record.parents.iter().map(ObjectId::short).collect();
            say!(
                "{} {}  {}  {}  {}  {}",
                e.version.short(),
                kind,
                e.record.at.map(|t| t.to_string()).unwrap_or_default(),
                e.record.author.as_deref().unwrap_or_default(),
                e.changes.join(" "),
                parents.join(" ")
            );
        }
    }
    Ok(0)
}

fn show_diff(ctx: &Ctx, a: &str, b: Option<&str>, filter: DiffFilter) -> Result<i32> {
    let mut diff = ctx.client.version_diff(a, b)?;
    diff.changes.retain(|field| {
        (!filter.definition || field == "derivation" || diff.definition.contains(field))
            && (!filter.subject || field == "subject")
    });
    if filter.definition || filter.stat {
        diff.subject = None;
    }
    if filter.subject || filter.stat {
        diff.definition.clear();
    }
    if filter.definition || filter.subject || filter.stat {
        diff.claims.clear();
    }
    if ctx.out.json {
        emit_json("diff", &diff)?;
    } else if filter.stat {
        for changed in diff.changes {
            say!("{changed}");
        }
    } else {
        for line in &diff.definition {
            say!("{line}");
        }
        if let Some(subject) = &diff.subject {
            say!("{}", subject.trim_end_matches('\n'));
        }
        for line in &diff.claims {
            say!("{line}");
        }
        // Every change without a detailed rendering keeps its summary, including
        // derivation, encrypted pins, locators and future kinds of changes.
        for change in &diff.changes {
            if !(diff.definition.contains(change) || change == "subject" && diff.subject.is_some())
            {
                say!("{change}");
            }
        }
    }
    Ok(0)
}

fn config(ctx: &Ctx, cmd: ConfigCommand) -> Result<i32> {
    match cmd {
        ConfigCommand::List { show_origin } => {
            let entries = ctx.client.config_list()?;
            if ctx.out.json {
                let list: Vec<_> = entries
                    .iter()
                    .map(|(k, v, o)| serde_json::json!({ "key": k, "value": v, "origin": o }))
                    .collect();
                emit_json("config", &list)?;
            } else {
                for (k, v, origin) in entries {
                    if show_origin {
                        say!(
                            "{k} = {v}  {}",
                            ctx.out.paint(format!("# {origin}"), Style::Dim)
                        );
                    } else {
                        say!("{k} = {v}");
                    }
                }
            }
            Ok(0)
        }
        ConfigCommand::Get { key } => match ctx.client.config_get(&key)? {
            Some(v) => {
                if ctx.out.json {
                    emit_json("value", &v)?;
                } else {
                    say!(
                        "{}",
                        v.as_str().map_or_else(|| v.to_string(), str::to_owned)
                    );
                }
                Ok(0)
            }
            None => Ok(EXIT_PROBLEMS),
        },
        ConfigCommand::Set {
            key,
            value,
            global,
            local,
        } => {
            let layer = if global {
                Layer::Global
            } else if local {
                Layer::Local
            } else {
                Layer::Project
            };
            let path = ctx.client.config_set(layer, &key, &value)?;
            if ctx.out.json {
                emit_json("config", &serde_json::json!({ "key": key, "path": path }))?;
            } else {
                say!("Set {key} in {}", path.display());
            }
            Ok(0)
        }
        ConfigCommand::Path => {
            let files: Vec<_> = ctx
                .client
                .config_paths()?
                .into_iter()
                .map(|(l, p, e)| (format!("{l:?}").to_lowercase(), p, e))
                .collect();
            if ctx.out.json {
                let list: Vec<_> = files
                    .iter()
                    .map(|(l, p, e)| serde_json::json!({ "layer": l, "path": p, "exists": e }))
                    .collect();
                emit_json("files", &list)?;
            } else {
                for (layer, path, exists) in files {
                    let note = if exists { "" } else { " (not present)" };
                    say!("{layer:<8} {}{}", path.display(), note);
                }
            }
            Ok(0)
        }
    }
}
