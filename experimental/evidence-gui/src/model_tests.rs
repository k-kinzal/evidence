use std::fs;
use std::path::Path;

use evidence_client::{ClaimState, Client, Currency, Relation};

use super::{Detail, Excerpt, Operation, Preview, Tab, Workspace, detail, excerpt, preview};

const SCHEMA: &str = "https://evidence-cli.github.io/schemas/v1/evid.schema.json";

fn write(dir: &Path, path: &str, text: &str) {
    fs::write(dir.join(path), text).unwrap();
}

fn public_project() -> tempfile::TempDir {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    Client::new(root).initialize(None, false).unwrap();
    write(
        root,
        ".evidence/config.toml",
        "[store]\nencryption = false\n",
    );
    directory
}

fn fixture() -> tempfile::TempDir {
    let directory = public_project();
    let root = directory.path();
    write(root, "source.txt", "2026: 18\n");
    write(
        root,
        "source.txt.evid",
        &format!(
            r#"
"$schema" = "{SCHEMA}"
id = "source"

[meta]
title = "Measured rainfall"
"#
        ),
    );
    write(root, "brief.md", "Rainfall was 18 mm in 2026.\n");
    write(
        root,
        "brief.md.evid",
        &format!(
            r#"
"$schema" = "{SCHEMA}"
id = "brief"

[[evidence]]
id = "rainfall"
at = "lines:1"
from = ["source#lines:1"]

[meta]
title = "Rainfall summary"
description = "Annual rainfall summary"
tags = ["weather"]
author = "analyst"
"#
        ),
    );
    write(
        root,
        "total.txt.evid",
        &format!(
            r#"
"$schema" = "{SCHEMA}"
id = "total"

[evidence]
from = ["source"]
by = "calculate"

[commands.calculate]
run = ["cat", "{{input.source}}"]
stdout = true

[meta]
title = "Rainfall total"
"#
        ),
    );
    directory
}

fn update(target: Option<&str>, dry_run: bool) -> Operation {
    Operation::Update {
        target: target.map(str::to_owned),
        dry_run,
        offline: true,
        force: false,
        isolated: false,
        branch: None,
        jobs: Some(1),
    }
}

#[test]
fn an_invalid_definition_needs_attention_in_update_and_review() {
    let project = public_project();
    let root = project.path();
    write(
        root,
        "broken.txt.evid",
        &format!(
            r#""$schema" = "{SCHEMA}"
id = "broken"

[evidence]
by = "build"

[commands.build]
run = ["cat", "{{wrong}}"]
stdout = true
"#
        ),
    );
    for dry_run in [true, false] {
        let report = update(None, dry_run).run(root).unwrap();
        assert!(report.needs_attention);
        assert!(report.summary.ends_with("1 definition diagnostic"));
        let super::ReportDetail::Update(update_report) = report.detail else {
            panic!("expected update report");
        };
        assert_eq!(update_report.diagnostics[0].code, "placeholder");
        assert!(update_report.runs.is_empty());
    }
    let workspace = Workspace::load(root).unwrap();
    assert!(
        workspace
            .diagnostics
            .iter()
            .any(|d| d.code == "placeholder")
    );
}

#[test]
fn browse_preview_update_pin_and_review_a_changed_citation() {
    let project = fixture();
    let root = project.path();
    let workspace = Workspace::load(root).unwrap();
    assert_eq!(workspace.rows.len(), 3);
    let results = super::query(root, "MATCH (e:Evidence) RETURN e.id AS id LIMIT 20").unwrap();
    assert_eq!(results.result.unwrap().rows.len(), 3);
    assert_eq!(
        workspace.neighbors("brief", false)[0].relation,
        Relation::Claim
    );
    let incoming = workspace.neighbors("source", true);
    assert_eq!(incoming.len(), 2);
    assert!(
        incoming
            .iter()
            .any(|edge| edge.id == "total" && edge.relation == Relation::Input)
    );

    let plan = update(Some("total"), true).run(root).unwrap();
    let super::ReportDetail::Update(plan_report) = plan.detail else {
        panic!("expected update plan report");
    };
    assert_eq!(plan_report.runs[0].id, "total");
    assert!(!root.join("total.txt").exists());
    let applied = update(Some("total"), false).run(root).unwrap();
    assert!(!applied.needs_attention, "{:?}", applied.detail);
    assert_eq!(
        fs::read_to_string(root.join("total.txt")).unwrap(),
        "2026: 18\n"
    );

    let pin = Operation::Pin {
        target: "brief#rainfall".into(),
        dry_run: false,
    };
    assert!(!pin.run(root).unwrap().needs_attention);
    write(root, "source.txt", "2026: 21\n");
    let workspace = Workspace::load(root).unwrap();
    assert_eq!(workspace.rows["brief"].title, "Rainfall summary");
    assert_eq!(workspace.rows["brief"].tags, vec!["weather"]);
    assert_eq!(workspace.rows["brief"].health, Some(Currency::Stale));
    let Detail::Knowledge {
        knowledge,
        description,
        author,
        tags,
        resolved_targets,
    } = detail(root, "brief", Tab::Claims, false).unwrap()
    else {
        panic!("expected knowledge");
    };
    assert_eq!(description.as_deref(), Some("Annual rainfall summary"));
    assert_eq!(author.as_deref(), Some("analyst"));
    assert_eq!(tags, vec!["weather"]);
    assert_eq!(knowledge.status.claims[0].state, ClaimState::Stale);
    let claim = knowledge.definition.claim("rainfall").unwrap();
    let refs = claim.from.refs();
    assert_eq!(resolved_targets[refs[0].target()], "source");
    let pin = &knowledge.state().pins["rainfall"];
    let current = knowledge.status.claims[0].references[0]
        .snapshot
        .as_deref()
        .unwrap();
    let pinned = pin.evidence[0].snapshot.to_string();
    assert_ne!(current, pinned);
    let mut request = Excerpt {
        id: resolved_targets[refs[0].target()].clone(),
        revision: None,
        path: None,
        select: refs[0].selector().cloned(),
    };
    assert_eq!(excerpt(root, request.clone()).unwrap().trim(), "2026: 21");
    request.revision = Some(pinned);
    assert_eq!(excerpt(root, request).unwrap().trim(), "2026: 18");
    let Detail::Knowledge {
        knowledge: total_knowledge,
        resolved_targets: total_targets,
        ..
    } = detail(root, "total", Tab::Overview, false).unwrap()
    else {
        panic!("expected total knowledge");
    };
    let (producer, cmd_name, cmd) = total_knowledge.definition.subject_producer().unwrap();
    assert_eq!(cmd_name, "calculate");
    assert!(cmd.is_some());
    assert_eq!(total_targets[producer.from.refs()[0].target()], "source");
    let Detail::Coverage(coverage) = detail(root, "brief", Tab::Coverage, false).unwrap() else {
        panic!("expected coverage");
    };
    assert!(coverage.subject.is_ok());
    assert!(coverage.usage.is_ok());
    let Detail::History(history) = detail(root, "brief", Tab::History, false).unwrap() else {
        panic!("expected history");
    };
    assert!(!history.versions.is_empty());
}

#[test]
fn an_unavailable_fixed_source_stays_in_the_graph() {
    let project = fixture();
    let root = project.path();
    let missing = "sha256:1111111111111111111111111111111111111111111111111111111111111111";
    write(
        root,
        "brief.md.evid",
        &format!(
            r#"
"$schema" = "{SCHEMA}"
id = "brief"

[[evidence]]
id = "claim"
from = ["not-here@{missing}"]
"#
        ),
    );
    let workspace = Workspace::load(root).unwrap();
    assert!(!workspace.rows.contains_key("not-here"));
    assert!(workspace.is_known("not-here"));
    let edge = &workspace.neighbors("brief", false)[0];
    assert!(edge.fixed);
    assert_eq!(workspace.neighbors("not-here", true)[0].id, "brief");
    let error = excerpt(
        root,
        Excerpt {
            id: "not-here".into(),
            revision: Some(missing.into()),
            path: None,
            select: None,
        },
    )
    .unwrap_err();
    assert!(!error.to_string().is_empty());
}

#[test]
fn branches_peers_and_diffs_use_the_durable_records() {
    let project = fixture();
    let root = project.path();
    update(None, false).run(root).unwrap();
    Operation::Pin {
        target: "brief".into(),
        dry_run: false,
    }
    .run(root)
    .unwrap();
    let Detail::History(before) = detail(root, "brief", Tab::History, false).unwrap() else {
        panic!("expected history");
    };
    let prior = before.versions[0].version.to_string();
    Operation::CreateBranch("experiment".into())
        .run(root)
        .unwrap();
    Operation::Switch("experiment".into()).run(root).unwrap();
    write(root, "brief.md", "Rainfall was 18 mm.\n");
    Operation::Pin {
        target: "brief".into(),
        dry_run: false,
    }
    .run(root)
    .unwrap();
    let difference = super::diff(root, &format!("brief@{prior}"), Some("brief")).unwrap();
    assert!(
        difference
            .subject
            .as_ref()
            .is_some_and(|diff| diff.contains("in 2026."))
    );
    Operation::Switch("main".into()).run(root).unwrap();
    assert_eq!(Workspace::load(root).unwrap().branch, "main");
    assert!(
        fs::read_to_string(root.join("brief.md"))
            .unwrap()
            .contains("in 2026.")
    );

    let copy = tempfile::tempdir().unwrap();
    let destination = copy.path().join("copy");
    let cloned = Operation::Clone {
        remote: root.display().to_string(),
        destination: destination.clone(),
    }
    .run(root)
    .unwrap();
    assert!(!cloned.needs_attention, "{:?}", cloned.detail);
    let copy = Workspace::load(&destination).unwrap();
    assert!(copy.rows.contains_key("brief"));
    assert_eq!(copy.peers[0].0, "origin");
}

#[test]
fn template_preview_shows_the_member_definition_while_open_points_to_the_template() {
    let dir = public_project();
    let root = dir.path().canonicalize().unwrap();
    write(&root, "items.json", r#"[{"key":"a"}]"#);
    write(
        &root,
        "items.json.evid",
        &format!("\"$schema\" = '{SCHEMA}'\nid = 'items'\n"),
    );
    write(
        &root,
        "notes.evid",
        &format!(
            r#""$schema" = "{SCHEMA}"
subject = "${{/key}}.txt"
[each]
id = "notes"
from = "./items.json"
key = "/key"
"#
        ),
    );
    write(&root, "a.txt", "one\n");
    let snapshot = Client::new(&root).snapshot().unwrap();
    let member = snapshot
        .knowledge
        .iter()
        .find(|k| k.subject_rel == "a.txt")
        .unwrap();
    let Detail::Files {
        source_path,
        rendered,
        definition: Ok(Preview::Text(text, false)),
        ..
    } = detail(&root, &member.id, Tab::Content, false).unwrap()
    else {
        panic!("expected rendered definition")
    };
    assert!(rendered);
    assert_eq!(source_path, root.join("notes.evid"));
    assert!(text.contains("a.txt") && !text.contains("[each]"), "{text}");
}

#[test]
fn review_does_not_mark_a_changed_listing_as_clear() {
    let dir = fixture();
    let root = dir.path();
    let mut workspace = Workspace::open(root).unwrap();
    let mut review = super::inspect_review(root).unwrap();
    review
        .knowledge
        .iter_mut()
        .find(|s| s.id == "brief")
        .unwrap()
        .subject = "moved.md".into();
    workspace.apply_review(review);
    assert!(workspace.rows["brief"].health.is_none());
    assert!(!workspace.review_complete);
    let mut pending = super::inspect_review(root).unwrap();
    pending.pending_adoptions = 1;
    workspace.apply_review(pending);
    assert!(!workspace.review_complete);
    assert!(workspace.rows.values().all(|row| row.health.is_none()));
}

#[test]
fn preview_is_bounded_and_does_not_treat_binary_as_text() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("file");
    fs::write(&path, "あ".repeat(30_000)).unwrap();
    let Preview::Text(text, truncated) = preview(&path).unwrap() else {
        panic!("expected text");
    };
    assert!(truncated);
    assert!(text.len() <= 64 * 1024);
    fs::write(&path, b"abc\0def").unwrap();
    assert!(preview(&path).is_err());
}

#[test]
fn a_working_definition_without_records_has_empty_history() {
    let project = fixture();
    let Detail::History(history) = detail(project.path(), "brief", Tab::History, false).unwrap()
    else {
        panic!("expected history");
    };
    assert!(history.versions.is_empty());
}

#[test]
fn an_assessment_with_no_observations_is_reported_as_skipped() {
    let directory = public_project();
    let root = directory.path();
    write(root, "note.txt", "Text\n");
    write(
        root,
        "note.txt.evid",
        &format!(
            "\"$schema\" = '{SCHEMA}'\nid = 'note'\n[meta.assess]\ncoverage = false\ndecision = false\n"
        ),
    );
    let report = Operation::Assess {
        target: "note".into(),
        record: true,
        settings: evidence_assess::Assess::default(),
    }
    .run(root)
    .unwrap();
    assert_eq!(report.summary, "Assessed 0 subject(s) · 1 skipped");
    assert!(!report.needs_attention);
    let text = std::fs::read_to_string(root.join("note.txt.asse")).unwrap();
    let saved = evidence_assess::AssessmentFile::parse(&text).unwrap();
    assert!(!saved.has_observations());
}
