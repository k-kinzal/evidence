//! Persistence, replay, and peer synchronization through the assessment extension.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use evidence_assess::{AssessmentMethod, AssessmentOutcome, AssessmentResult, Assessments};
use serde_json::json;
use std::path::{Path, PathBuf};

mod support;
use support::Fixture;

fn plain_snapshot(root: &Path, body: &[u8]) -> PathBuf {
    let hex = evidence::format::ObjectId::of(body).to_hex();
    root.join(".evidence/objects/blob")
        .join(&hex[..2])
        .join(&hex[2..])
}

fn write_plain_snapshot(root: &Path, bytes: &[u8]) -> evidence::format::ObjectId {
    let path = plain_snapshot(root, bytes);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
    evidence::format::ObjectId::of(bytes)
}

#[test]
fn assessment_archives_record_and_round_trip_without_unmanaged_sidecars() {
    let f = Fixture::new();
    f.pipeline();
    f.write(".evidence/config.toml", "[store]\nencryption = false\n");
    let report = f.update(|_| {});
    assert!(!report.has_failures());

    let mut project = f.project();
    let captured =
        Assessments::capture(&mut project, &[("triage".into(), "findings".into())]).unwrap();
    let [claim] = captured.as_slice() else {
        panic!("expected one captured claim, found {captured:?}");
    };
    assert!(claim.statement.contains("CVE-1 is high severity."));
    let citation: serde_json::Value = serde_json::from_str(&claim.citations[0]).unwrap();
    assert_eq!(citation["id"], "CVE-1");
    let verdict = json!({"supported": citation["severity"] == "high"});
    let assessment = Assessments::record(
        &mut project,
        AssessmentMethod {
            kind: "severity-check".into(),
            evaluator: "local-json-check".into(),
            model: None,
        },
        json!({"severity": citation["severity"]}),
        vec![AssessmentResult {
            target: claim.target.clone(),
            request: 0,
            question: "severity".into(),
            outcome: AssessmentOutcome::Assessed { value: verdict },
        }],
    )
    .unwrap();
    assert!(!f.root.join("reports/triage.md.asse").exists());

    let triage = project.pair("triage").unwrap();
    let assessments = Assessments::new(&project);
    let view = serde_json::to_value(assessments.file(triage).unwrap().unwrap()).unwrap();
    assert_eq!(view["runs"][0]["id"], assessment.to_string());
    assert_eq!(
        view["runs"][0]["results"][0]["value"],
        json!({"supported": true})
    );

    let archive = assessments.archive(triage, assessment).unwrap();
    assert_eq!(archive.results.len(), 1);
    assert_eq!(archive.results[0].target, claim.target);
    assert_eq!(archive.exchange, json!({"severity": "high"}));
    assert_eq!(archive.method.evaluator, "local-json-check");
    assert!(
        assessments
            .archive(project.pair("high").unwrap(), assessment)
            .is_err()
    );
}

#[test]
fn assessment_capture_uses_the_exact_directory_revision_named_by_a_citation() {
    let fx = Fixture::new();
    let old = "# Manual\n\nUse the north door.\n";
    let new = "# Manual\n\nUse the south door.\n";
    fx.write("manual/notes.md", old);
    fx.write(
        "manual.evid",
        "\"$schema\" = 'https://evidence-cli.github.io/schemas/v1/evid.schema.json'\nid = 'manual'\nformat = 'directory'\n",
    );
    fx.write("report.md", "The directions changed.\n");
    let definition = r#""$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "report"

[evidence]
id = "directions"
at = "lines:1"
from = ["manual:notes.md"]
"#;
    fx.write("report.md.evid", definition);
    let targets = [("report".into(), "directions".into())];
    let first = Assessments::capture(&mut fx.project(), &targets).unwrap();
    assert_eq!(first[0].citations, [old]);
    let historical = &first[0].target.citations[0];
    assert_eq!(
        historical.fragment,
        evidence::format::ObjectId::of(old.as_bytes())
    );

    fx.write("manual/notes.md", new);
    fx.write(
        "report.md.evid",
        &definition.replace(
            r#"["manual:notes.md"]"#,
            &format!(
                r#"["manual:notes.md@{}", "manual:notes.md"]"#,
                historical.snapshot
            ),
        ),
    );
    let captured = Assessments::capture(&mut fx.project(), &targets).unwrap();
    assert_eq!(captured[0].citations, [old, new]);
    let revisions = &captured[0].target.citations;
    assert_eq!(revisions[0].snapshot, historical.snapshot);
    assert_eq!(revisions[0].fragment, historical.fragment);
    assert_eq!(revisions[0].path.as_deref(), Some("notes.md"));
    assert_ne!(revisions[1].snapshot, historical.snapshot);
    assert_eq!(
        revisions[1].fragment,
        evidence::format::ObjectId::of(new.as_bytes())
    );
    assert_eq!(fx.read("manual/notes.md"), new);
}

#[test]
fn assessment_publication_requires_all_captured_snapshots_and_syncs_across_peers() {
    use evidence::Error;

    let fx = Fixture::new();
    fx.write(".evidence/config.toml", "[store]\nencryption = false\n");
    fx.write("source.txt", "approved\n");
    fx.write(
        "source.txt.evid",
        "\"$schema\" = 'https://evidence-cli.github.io/schemas/v1/evid.schema.json'\nid = 'source'\n",
    );
    for (id, statement) in [("a", "approved\n"), ("b", "pending\n")] {
        fx.write(&format!("{id}.txt"), statement);
        fx.write(
            &format!("{id}.txt.evid"),
            &format!(
                "\"$schema\" = 'https://evidence-cli.github.io/schemas/v1/evid.schema.json'\nid = {id:?}\n[evidence]\nid = 'status'\nfrom = 'source'\n"
            ),
        );
    }
    let mut project = fx.project().at("2026-05-10T01:00:00Z".parse().unwrap());
    let method = AssessmentMethod {
        kind: "status-check".into(),
        evaluator: "local-exact-match".into(),
        model: None,
    };
    let exchange = json!({"operation": "exact-match"});
    let empty =
        Assessments::record(&mut project, method.clone(), exchange.clone(), vec![]).unwrap_err();
    assert!(
        matches!(empty, Error::Invalid(message) if message == "an assessment must have at least one result")
    );
    let captured = Assessments::capture(
        &mut project,
        &[("a".into(), "status".into()), ("b".into(), "status".into())],
    )
    .unwrap();
    let mut results = captured
        .into_iter()
        .enumerate()
        .map(|(index, capture)| AssessmentResult {
            target: capture.target,
            request: index,
            question: "status".into(),
            outcome: AssessmentOutcome::Assessed {
                value: json!({"matches": capture.statement == capture.citations[0]}),
            },
        })
        .collect::<Vec<_>>();
    let missing = results[1].target.statement.snapshot;
    let snapshot = plain_snapshot(&fx.root, b"pending\n");
    assert_eq!(std::fs::read(&snapshot).unwrap(), b"pending\n");
    assert_eq!(missing, evidence::format::ObjectId::of(b"pending\n"));
    results[1].target.statement.storage = None;
    std::fs::remove_file(&snapshot).unwrap();
    let attempt = Assessments::record(
        &mut project,
        method.clone(),
        exchange.clone(),
        results.clone(),
    )
    .unwrap_err();
    assert!(matches!(attempt, Error::Conflict(message)
        if message == format!("snapshot {missing} is no longer available")));
    for id in ["a", "b"] {
        assert!(
            Assessments::new(&project)
                .file(project.pair(id).unwrap())
                .unwrap()
                .is_none()
        );
    }

    std::fs::write(snapshot, b"pending\n").unwrap();
    results[1].target.statement.storage = Some(evidence::format::SnapshotStorage::Plain);
    let recorded = Assessments::record(
        &mut project,
        method.clone(),
        exchange.clone(),
        results.clone(),
    )
    .unwrap();
    let duplicate = Assessments::record(
        &mut project,
        method.clone(),
        exchange.clone(),
        results.clone(),
    )
    .unwrap();
    assert_eq!(duplicate, recorded);
    for (index, id) in ["a", "b"].into_iter().enumerate() {
        let pair = project.pair(id).unwrap();
        let file = Assessments::new(&project).file(pair).unwrap().unwrap();
        assert_eq!(file.runs.len(), 1);
        assert_eq!(file.runs[0].id, recorded);
        assert_eq!(file.runs[0].results, [results[index].clone()]);
        let archive = Assessments::new(&project).archive(pair, recorded).unwrap();
        assert_eq!(archive.exchange, exchange);
        assert_eq!(archive.results, results);
    }

    for id in ["source", "a", "b"] {
        let path = format!("{id}.txt.evid");
        let definition = fx.read(&path);
        fx.write(
            &path,
            &format!("visibility = \"public\"\n{definition}"),
        );
    }
    project.reload().unwrap();
    assert!(
        project
            .pin(&evidence::PinOptions {
                targets: vec!["source".into(), "a".into(), "b".into()],
                ..evidence::PinOptions::default()
            })
            .unwrap()
            .recorded
    );
    let peer = tempfile::tempdir().unwrap();
    let (_, report) = evidence::distributed::clone_peer(
        peer.path(),
        fx.root.to_str().unwrap(),
        Some(std::path::Path::new("reader")),
    )
    .unwrap();
    assert!(!report.has_failures());
    let mut copy = evidence::Project::open(&peer.path().join("reader")).unwrap();
    assert!(!copy.root().join("a.txt.asse").exists());
    assert!(!copy.root().join(".evidence/assessments").exists());
    {
        let pair = copy.pair("a").unwrap();
        assert_eq!(
            Assessments::new(&copy).file(pair).unwrap().unwrap().runs[0].id,
            recorded
        );
        assert_eq!(
            Assessments::new(&copy)
                .archive(pair, recorded)
                .unwrap()
                .results,
            results
        );
    }
    let replay = Assessments::record_replay(
        &mut copy,
        "a",
        recorded,
        method.clone(),
        json!({"peer_replay_of": recorded}),
        results.clone(),
    )
    .unwrap();
    assert_ne!(replay, recorded);
    assert_eq!(
        Assessments::new(&copy)
            .archive(copy.pair("a").unwrap(), replay)
            .unwrap()
            .results,
        results
    );

    let later_exchange = json!({"operation": "exact-match", "attempt": 2});
    let later = Assessments::record(
        &mut project,
        method,
        later_exchange.clone(),
        results.clone(),
    )
    .unwrap();
    assert_ne!(later, recorded);
    for id in ["a", "b"] {
        let pair = project.pair(id).unwrap();
        let file = Assessments::new(&project).file(pair).unwrap().unwrap();
        let ids: Vec<_> = file.runs.iter().map(|run| run.id).collect();
        assert_eq!(ids.len(), 2);
        assert!(ids.contains(&recorded));
        assert!(ids.contains(&later));
        assert_eq!(
            Assessments::new(&project)
                .archive(pair, later)
                .unwrap()
                .exchange,
            later_exchange
        );
    }

    let unused = b"unreferenced draft\n";
    write_plain_snapshot(&fx.root, unused);
    for (id, body) in [
        ("source", "new source\n"),
        ("a", "new first statement\n"),
        ("b", "new second statement\n"),
    ] {
        fx.write(&format!("{id}.txt"), body);
    }
    let prune = project.prune_store(true).unwrap();
    assert!(prune.removed >= 1, "{prune:?}");
    assert!(!plain_snapshot(&fx.root, unused).exists());
    for (index, id) in ["a", "b"].into_iter().enumerate() {
        let pair = project.pair(id).unwrap();
        for run in [recorded, later] {
            assert_eq!(
                Assessments::new(&project)
                    .archive(pair, run)
                    .unwrap()
                    .results,
                results
            );
        }
        let target = &results[index].target;
        let old_statement = project
            .snapshot_text(&target.statement.snapshot.to_string())
            .unwrap();
        assert_eq!(old_statement, ["approved\n", "pending\n"][index]);
        assert_eq!(
            project
                .snapshot_text(&target.citations[0].snapshot.to_string())
                .unwrap(),
            "approved\n"
        );
    }
}

#[test]
fn assessment_replay_checks_the_archives_digest() {
    let f = Fixture::new();
    f.pipeline();
    f.write(".evidence/config.toml", "[store]\nencryption = false\n");
    assert!(!f.update(|_| {}).has_failures());
    let mut project = f.project();
    let claim = Assessments::capture(&mut project, &[("triage".into(), "findings".into())])
        .unwrap()
        .pop()
        .unwrap();
    let citation: serde_json::Value = serde_json::from_str(&claim.citations[0]).unwrap();
    let assessment = Assessments::record(
        &mut project,
        AssessmentMethod {
            kind: "severity-check".into(),
            evaluator: "local-json-check".into(),
            model: None,
        },
        json!({"citation": citation}),
        vec![AssessmentResult {
            target: claim.target,
            request: 0,
            question: "severity".into(),
            outcome: AssessmentOutcome::Assessed {
                value: json!(citation["severity"] == "high"),
            },
        }],
    )
    .unwrap();
    let triage = project.pair("triage").unwrap();
    let archive = Assessments::new(&project)
        .archive(triage, assessment)
        .unwrap();
    assert_eq!(archive.results.len(), 1);
    assert_eq!(archive.exchange["citation"]["id"], "CVE-1");
    let original = serde_json::to_vec(&archive).unwrap();
    assert_eq!(evidence::format::ObjectId::of(&original), assessment);
    let path = plain_snapshot(&f.root, &original);
    std::fs::write(&path, b"damaged archive bytes").unwrap();
    let error = Assessments::new(&project)
        .archive(triage, assessment)
        .unwrap_err();
    assert!(
        error.digest_mismatch() || error.to_string().contains("corrupt"),
        "{error}"
    );
    std::fs::write(path, original).unwrap();
    assert_eq!(
        Assessments::new(&project)
            .archive(triage, assessment)
            .unwrap()
            .version,
        1
    );
}
