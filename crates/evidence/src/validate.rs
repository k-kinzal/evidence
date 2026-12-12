//! Project-wide diagnostics.

use jiff::Timestamp;

use crate::exec::find_program;
use crate::format::{Command, Config, Diagnostic, KnowledgeOrigin, LocatorValue};
use crate::layout::{Layer, Layout};
use crate::snapshot::Resolver;
use crate::status::{ClaimState, evaluate_claims_at};
use crate::subject_schema;
use crate::workspace::{Knowledge, Workspace};

/// Validates configuration files, every evidence file, the programs it runs, schemas, and citations.
/// `only` limits knowledge checks to the given ids.
pub(crate) fn validate(
    layout: &Layout,
    ws: &Workspace,
    only: Option<&[String]>,
    now: Timestamp,
) -> Vec<Diagnostic> {
    validate_with(layout, &Resolver::for_inspection(ws), only, now)
}

pub(crate) fn validate_with(
    layout: &Layout,
    resolver: &Resolver<'_>,
    only: Option<&[String]>,
    now: Timestamp,
) -> Vec<Diagnostic> {
    let ws = resolver.ws;
    let mut out = Vec::new();
    if only.is_none() {
        out.extend(validate_config(layout));
        out.extend(ws.diagnostics.iter().cloned());
    } else {
        out.extend(
            ws.diagnostics
                .iter()
                .filter(|d| {
                    d.file.as_ref().is_some_and(|f| {
                        ws.knowledge().iter().any(|p| {
                            only.is_some_and(|o| o.contains(&p.id))
                                && f.to_string_lossy() == p.evid_rel
                        })
                    })
                })
                .cloned(),
        );
    }
    for knowledge in ws.knowledge() {
        if only.is_some_and(|o| !o.contains(&knowledge.id)) {
            continue;
        }
        out.extend(validate_knowledge(resolver, knowledge, now));
    }
    out
}

fn validate_config(layout: &Layout) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for (layer, path) in layout.config().files() {
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        let label = match layer {
            Layer::Global => path.display().to_string(),
            _ => layout.relative(path),
        };
        match toml::from_str::<toml::Value>(&text) {
            Ok(toml_val) => {
                match serde_json::to_value(toml_val).and_then(serde_json::from_value::<Config>) {
                    Ok(_) => {}
                    Err(error) => {
                        out.push(Diagnostic::error("config", error.to_string()).in_file(&label));
                    }
                }
            }
            Err(e) => out.push(Diagnostic::error("toml", e.to_string()).in_file(&label)),
        }
    }
    out
}

fn validate_knowledge(
    resolver: &Resolver<'_>,
    knowledge: &Knowledge,
    now: Timestamp,
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let file = &knowledge.evid_rel;
    for (name, cmd) in &knowledge.definition.commands {
        for d in check_command_programs(knowledge, cmd) {
            out.push(d.in_file(file).at_pointer(format!("/commands/{name}")));
        }
    }

    let exists = knowledge.subject_path.exists();
    if !exists && knowledge.definition.origin() == KnowledgeOrigin::Written {
        out.push(
            Diagnostic::warning(
                "missing-subject",
                format!("subject {} does not exist yet", knowledge.subject_rel),
            )
            .in_file(file),
        );
    }
    if knowledge.definition.schema.is_some() {
        out.extend(subject_schema::check_knowledge(
            knowledge,
            resolver.ws.root(),
        ));
    }
    if let Some(snapshot) = knowledge
        .state
        .as_ref()
        .and_then(|s| s.content.as_ref())
        .map(|c| c.snapshot)
        && !resolver.ws.store().contains(&snapshot)
    {
        out.push(
            Diagnostic::warning(
                "snapshot-missing",
                format!(
                    "adopted version {} is not in the object store",
                    snapshot.short()
                ),
            )
            .in_file(file),
        );
    }
    for eval in evaluate_claims_at(resolver, knowledge, now) {
        if eval.status.state == ClaimState::Broken {
            out.push(
                Diagnostic::error(
                    "claim-broken",
                    format!(
                        "evidence `{}`: {}",
                        eval.status.id,
                        eval.status
                            .reasons
                            .iter()
                            .map(|r| r.message.as_str())
                            .collect::<Vec<_>>()
                            .join("; ")
                    ),
                )
                .in_file(file),
            );
        }
    }
    for entry in knowledge.definition.citations() {
        for query in entry.from.queries() {
            if resolver.select(query).is_ok_and(|found| found.is_empty()) {
                out.push(
                    Diagnostic::warning(
                        "query-empty",
                        format!(
                            "evidence `{}`: query `{query}` selects nothing",
                            entry.key()
                        ),
                    )
                    .in_file(file),
                );
            }
        }
    }
    if let Some((entry, _, _)) = knowledge.definition.subject_producer() {
        for input in entry.from.refs() {
            if input.is_fixed() {
                continue;
            }
            let Some(dep) = resolver.ws.resolve_ref(knowledge, input) else {
                continue;
            };
            if dep.definition.origin() == KnowledgeOrigin::Generated
                && resolver.current_snapshot(dep).is_none()
            {
                out.push(
                    Diagnostic::warning(
                        "input-not-ready",
                        format!("input `{}` has not been produced yet", dep.id),
                    )
                    .in_file(file),
                );
            }
        }
    }
    out
}

/// Programs that cannot be found are reported as warnings: they may exist only on the machine
/// that runs `evidence update` (e.g. CI).
fn check_command_programs(knowledge: &Knowledge, cmd: &Command) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let resolve_dir = |cwd: Option<&str>| match cwd {
        Some(cwd) if !cwd.contains('{') => knowledge.evid_dir().join(cwd),
        _ => knowledge.evid_dir().to_path_buf(),
    };
    let mut check = |run: &[String], cwd: Option<&str>| {
        if let Some(program) = run.first()
            && !program.contains('{')
            && !program.trim().is_empty()
            && find_program(program, &resolve_dir(cwd)).is_none()
        {
            out.push(Diagnostic::warning(
                "program-not-found",
                format!("program `{program}` was not found on PATH"),
            ));
        }
    };
    check(&cmd.run, cmd.cwd.as_deref());
    if let Some(verify) = &cmd.verify {
        check(&verify.run, verify.cwd.as_deref().or(cmd.cwd.as_deref()));
    }
    if let Some(reproduce) = &cmd.reproduce {
        let dir = reproduce.cwd.as_deref().or(cmd.cwd.as_deref());
        check(&reproduce.run, dir);
        for value in reproduce.locate.values() {
            if let LocatorValue::Command(run) = value {
                check(run, dir);
            }
        }
    }
    out
}
