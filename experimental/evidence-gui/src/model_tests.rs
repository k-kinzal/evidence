use std::fs;
use std::path::Path;

use evidence_client::{
    Client,
    core::{ClaimHealth, Health, Relation, format::Selector},
};

use super::{Detail, Excerpt, Operation, Preview, Tab, Workspace, detail, excerpt, preview};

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
        r#"
version = 2
id = "source"
title = "Measured rainfall"
[[primary]]
select = { whole = true }

[[extensions.assess.requirements]]
id = "measurement"
select = { lines = 1 }
"#,
    );
    write(root, "brief.md", "Rainfall was 18 mm in 2026.\n");
    write(
        root,
        "brief.md.evid",
        r#"
version = 2
id = "brief"
title = "Rainfall summary"
[[claims]]
id = "rainfall"
select = { lines = 1 }
evidence = [{ ref = "source", select = { lines = 1 }, extensions = { assess = { satisfies = "measurement" } } }]
"#,
    );
    write(
        root,
        "total.txt.evid",
        r#"
version = 2
id = "total"
title = "Rainfall total"
[[productions]]
name = "calculate"
run = ["cat", "{input.source}"]
stdout = true
writes = ["subject"]
inputs = ["source"]
"#,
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
        r#"version = 2
id = "broken"
[[productions]]
name = "build"
run = ["cat", "{wrong}"]
stdout = true
writes = ["subject"]
"#,
    );
    for dry_run in [true, false] {
        let outcome = update(None, dry_run).run(root).unwrap();
        assert!(outcome.needs_attention);
        assert!(outcome.summary.ends_with("1 definition diagnostic"));
        assert_eq!(outcome.data["diagnostics"][0]["code"], "placeholder");
        assert_eq!(outcome.data["runs"], serde_json::json!([]));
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
    assert_eq!(plan.data["runs"][0]["id"], "total");
    assert!(!root.join("total.txt").exists());
    let applied = update(Some("total"), false).run(root).unwrap();
    assert!(!applied.needs_attention, "{}", applied.data);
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
    assert_eq!(workspace.rows["brief"].health, Some(Health::Stale));
    let Detail::Pair {
        pair,
        cited_requirements,
    } = detail(root, "brief", Tab::Claims, false).unwrap()
    else {
        panic!("expected a pair");
    };
    assert_eq!(pair.status.claims[0].health, ClaimHealth::Stale);
    let (claim, _) = pair.definition.claim("rainfall").unwrap();
    assert!(claim.evidence[0].extension("assess").is_none());
    assert_eq!(
        cited_requirements["rainfall"][0].as_deref(),
        Some("measurement")
    );
    let pin = &pair.definition.state().pins["rainfall"];
    let current = pair.status.claims[0].references[0]
        .snapshot
        .as_deref()
        .unwrap();
    let pinned = pin.evidence[0].snapshot.to_string();
    assert_ne!(current, pinned);
    let mut request = Excerpt {
        id: "source".into(),
        revision: None,
        path: None,
        select: claim.evidence[0].selector().cloned(),
    };
    assert_eq!(excerpt(root, request.clone()).unwrap().trim(), "2026: 21");
    request.revision = Some(pinned);
    assert_eq!(excerpt(root, request).unwrap().trim(), "2026: 18");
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
version = 2
id = "brief"
[[claims]]
id = "claim"
select = {{ whole = true }}
evidence = [{{ ref = "not-here", revision = "{missing}", select = {{ whole = true }} }}]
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
            select: Some(Selector::Whole(true)),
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
    let outcome = Operation::Clone {
        remote: root.display().to_string(),
        destination: destination.clone(),
    }
    .run(root)
    .unwrap();
    assert!(!outcome.needs_attention, "{}", outcome.data);
    let copy = Workspace::load(&destination).unwrap();
    assert!(copy.rows.contains_key("brief"));
    assert_eq!(copy.peers[0].0, "origin");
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
    assert!(history.events.unwrap().is_empty());
}
