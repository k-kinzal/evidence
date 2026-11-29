//! End-to-end behavior through the public interface ([`Project`]) on temporary projects, without
//! the SQLite index.
//!
//! Evidence files run ordinary programs; these tests use `cp`, `cat`, `jq`, and `git`, the
//! kind of tools real projects use.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use evidence::format::RunStatus;
use evidence::{
    AssessmentMethod, AssessmentOutcome, AssessmentResult, ClaimHealth, Health, LineStatus, Object,
    PinOptions, Project, UpdateOptions, UpdateReport,
};
use serde_json::json;

struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        Project::init(&root).unwrap();
        Self { _dir: dir, root }
    }

    fn write(&self, rel: &str, text: &str) -> PathBuf {
        let p = self.root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.root.join(rel)).unwrap()
    }

    /// Opens the project afresh, as a new `evidence` invocation would.
    fn project(&self) -> Project {
        Project::open(&self.root).unwrap()
    }

    fn update(&self, f: impl FnOnce(&mut UpdateOptions)) -> UpdateReport {
        let mut opts = UpdateOptions::default();
        f(&mut opts);
        self.project().update(&opts).unwrap()
    }

    fn pin(&self, targets: &[&str]) {
        let report = self
            .project()
            .pin(&PinOptions {
                targets: targets.iter().map(|t| (*t).to_owned()).collect(),
                by: Some("tester".into()),
                dry_run: false,
            })
            .unwrap();
        assert!(report.recorded, "{report:?}");
    }

    fn health(&self, id: &str) -> Health {
        let p = self.project();
        p.status(p.pair(id).unwrap()).health
    }

    /// upstream/vulns.json (outside evidence) -> raw (fetched with `cp`) -> high (filtered with
    /// `jq`) -> report.md (editable, with a claim on `high`).
    fn pipeline(&self) {
        self.write(
            "upstream/vulns.json",
            r#"[{"id":"CVE-1","severity":"high"},{"id":"CVE-2","severity":"low"}]"#,
        );
        self.write(
            "schemas/vulns.schema.json",
            r#"{"type":"array","items":{"type":"object","required":["id","severity"]}}"#,
        );
        self.write(
            "data/raw.json.evid",
            r#"version = 1
id = "raw"

[[productions]]
name = "fetch"
writes = ["subject"]
run = ["cp", "../upstream/vulns.json", "{output}"]
interval = "1h"
locator = { path = "upstream/vulns.json" }

[schema]
json_schema = "../schemas/vulns.schema.json"

[verify]
run = ["jq", "-e", "length > 0", "{output}"]
"#,
        );
        self.write(
            "data/high.json.evid",
            r#"version = 1
id = "high"

[[productions]]
name = "filter"
writes = ["subject"]
inputs = ["raw"]
run = ["jq", "[.[] | select(.severity == \"high\")]", "{input.raw}"]
stdout = true
"#,
        );
        self.write(
            "reports/triage.md",
            "# Triage\n\n## Findings\n\nCVE-1 is high severity.\n\n## Background\n\nWritten by the team.\n\nUnbacked remark.\n",
        );
        self.write(
            "reports/triage.md.evid",
            r###"version = 1
id = "triage"

[[claims]]
id = "findings"
select = { heading = "## Findings" }
evidence = [{ ref = "high", select = { json_pointer = "/0" } }]

[[primary]]
select = { lines = "9-10" }
"###,
        );
    }
}

#[test]
fn initializing_a_project_preserves_its_existing_marker_or_reports_an_occupied_path() {
    let fx = Fixture::new();
    let settings = "[execution]\njobs = 2\n";
    fx.write(".evidence/config.toml", settings);
    let error = Project::initialize(&fx.root).unwrap_err();
    assert!(
        matches!(&error, evidence::Error::AlreadyInitialized(root) if *root == fx.root),
        "{error:?}"
    );
    assert_eq!(fx.read(".evidence/config.toml"), settings);

    let occupied = fx.write("occupied/.evidence", "existing file\n");
    let error = Project::initialize(occupied.parent().unwrap()).unwrap_err();
    assert!(
        matches!(&error, evidence::Error::Io { path, source }
        if *path == occupied && source.kind() == std::io::ErrorKind::AlreadyExists),
        "{error:?}"
    );
    assert_eq!(fx.read("occupied/.evidence"), "existing file\n");
}

#[test]
fn project_locates_files_inside_directory_subjects_and_reads_their_text() {
    let fx = Fixture::new();
    let nested = fx.write("assets/spec/proof.md", "A recorded proof.\n");
    fx.write("assets.evid", "version = 1\nid = 'assets'\n");
    fx.write("notes.txt", "A single file.\n");
    fx.write("notes.txt.evid", "version = 1\nid = 'notes'\n");
    fx.pin(&["assets"]);

    let project = fx.project();
    assert_eq!(project.relative(&nested), "assets/spec/proof.md");
    let located = project
        .locate(&[
            "assets/spec/proof.md".into(),
            "assets".into(),
            "notes".into(),
        ])
        .unwrap();
    assert_eq!(
        located
            .iter()
            .map(|(pair, path)| (pair.id.as_str(), path.as_deref()))
            .collect::<Vec<_>>(),
        [
            ("assets", Some("spec/proof.md")),
            ("assets", None),
            ("notes", None)
        ]
    );
    assert!(matches!(
        project.locate(&["notes.txt/child".into()]),
        Err(evidence::Error::NotFound(path)) if path == "notes.txt/child"
    ));
    assert_eq!(
        project.usage_text("assets", Some("spec/proof.md")).unwrap(),
        "A recorded proof.\n"
    );
}

#[test]
fn project_fingerprint_changes_when_a_subject_is_edited() {
    let fx = Fixture::new();
    fx.write("notes.txt", "Original.\n");
    fx.write("notes.txt.evid", "version = 1\nid = 'notes'\n");
    let project = fx.project();
    let original = project.fingerprint();
    assert_eq!(project.fingerprint(), original);

    fx.write("notes.txt", "A longer observation after the edit.\n");
    assert_ne!(project.fingerprint(), original);
}

#[test]
fn graph_keeps_input_and_claim_edges_to_the_same_evidence_separate() {
    let fx = Fixture::new();
    fx.write(".evidence/config.toml", "[store]\nencryption = false\n");
    fx.write("source.txt", "current source\n");
    fx.write("source.txt.evid", "version = 1\nid = 'source'\n");
    fx.write("previous.txt", "another source\n");
    fx.write("previous.txt.evid", "version = 1\nid = 'previous'\n");
    let store = evidence_ledger::objects::Store::at(fx.root.join(".evidence/objects"));
    let archived = store.put_bytes(b"previously recorded source\n").unwrap();
    let archived_other = store
        .put_bytes(b"previously recorded other source\n")
        .unwrap();
    fx.write(
        "report.txt.evid",
        &format!(r#"version = 1
id = "report"

[[productions]]
name = "collect"
writes = ["subject"]
run = ["cat", "{{input.source}}"]
stdout = true
inputs = ["source"]

[[claims]]
id = "fixed"
select = {{ whole = true }}
evidence = [{{ ref = "source", revision = "{archived}" }}, {{ ref = "previous", revision = "{archived_other}" }}]

[[claims]]
id = "current"
select = {{ whole = true }}
evidence = ["source", "report"]
"#),
    );
    let updated = fx.update(|_| {});
    assert!(!updated.has_failures(), "{updated:?}");
    assert_eq!(fx.read("report.txt"), "current source\n");
    let project = fx.project();
    let report = project.pair("report").unwrap();
    assert_eq!(
        report
            .edges()
            .iter()
            .map(|edge| edge.relation.as_str())
            .collect::<Vec<_>>(),
        ["input", "claim", "claim"]
    );
    assert_eq!(
        serde_json::to_value(report.edges()).unwrap(),
        json!([
            {"id":"source", "relation":"input", "fixed":false},
            {"id":"source", "relation":"claim", "fixed":false},
            {"id":"previous", "relation":"claim", "fixed":true}
        ])
    );
    assert_eq!(
        project
            .dependencies("report")
            .iter()
            .map(|pair| pair.id.as_str())
            .collect::<Vec<_>>(),
        ["source", "previous"]
    );
    assert_eq!(
        project
            .dependents("source")
            .iter()
            .map(|pair| pair.id.as_str())
            .collect::<Vec<_>>(),
        ["report"]
    );
}

#[test]
fn project_views_serialize_recorded_state_neighbors_and_assessment_problems() {
    let f = Fixture::new();
    f.pipeline();
    f.write(".evidence/config.toml", "[store]\nencryption = false\n");
    let report = f.update(|_| {});
    assert!(!report.has_failures());

    let mut project = f.project();
    let high = project.pair("high").unwrap();
    let adopted = high.file.state().content.unwrap().snapshot;
    let view = serde_json::to_value(project.show(high)).unwrap();
    assert_eq!(view["evid"], "data/high.json.evid");
    assert_eq!(view["subject"], "data/high.json");
    assert_eq!(
        view["definition"]["state"]["content"]["snapshot"],
        adopted.to_string()
    );
    assert_eq!(
        view["dependencies"],
        json!([{"id": "raw", "relation": "input", "fixed": false}])
    );
    assert_eq!(
        view["dependents"],
        json!([{"id": "triage", "relation": "claim", "fixed": false}])
    );
    assert!(view.get("working_differs").is_none());
    assert!(view.get("assessments").is_none());

    let captured = project
        .capture_assessment_inputs(&[("triage".into(), "findings".into())])
        .unwrap();
    let [claim] = captured.as_slice() else {
        panic!("expected one captured claim, found {captured:?}");
    };
    assert!(claim.statement.contains("CVE-1 is high severity."));
    let citation: serde_json::Value = serde_json::from_str(&claim.citations[0]).unwrap();
    assert_eq!(citation["id"], "CVE-1");
    let verdict = json!({"supported": citation["severity"] == "high"});
    let assessment = project
        .record_assessment(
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
    let triage = project.pair("triage").unwrap();
    let view = serde_json::to_value(project.show(triage)).unwrap();
    assert_eq!(view["assessments"]["runs"][0]["id"], assessment.to_string());
    assert_eq!(
        view["assessments"]["runs"][0]["results"][0]["value"],
        json!({"supported": true})
    );
    assert!(view.get("assessment_problem").is_none());

    let archive = project.assessment_archive(triage, assessment).unwrap();
    assert_eq!(archive.results.len(), 1);
    assert_eq!(archive.results[0].target, claim.target);
    assert_eq!(archive.exchange, json!({"severity": "high"}));
    assert_eq!(archive.method.evaluator, "local-json-check");
    let sidecar = "reports/triage.md.asse";
    let written: serde_json::Value = serde_json::from_str(&f.read(sidecar)).unwrap();
    for (path, value) in [
        ("/runs/0/results/0/value", json!({"supported": false})),
        ("/runs/0/at", json!("2000-01-01T00:00:00Z")),
        ("/runs/0/evaluator", json!("different-evaluator")),
    ] {
        let mut edited = written.clone();
        *edited.pointer_mut(path).unwrap() = value;
        f.write(sidecar, &edited.to_string());
        let mismatch = project.assessment_archive(triage, assessment).unwrap_err();
        assert_eq!(
            mismatch.to_string(),
            format!("triage: assessment sidecar does not match archive {assessment}")
        );
    }

    let mut without_results = written;
    without_results["evidence"] = json!("high");
    without_results["runs"][0]["results"] = json!([]);
    let wrong_sidecar = f.write("data/high.json.asse", &without_results.to_string());
    let mismatch = project
        .assessment_archive(project.pair("high").unwrap(), assessment)
        .unwrap_err();
    assert_eq!(
        mismatch.to_string(),
        format!("high: assessment sidecar does not match archive {assessment}")
    );
    std::fs::remove_file(wrong_sidecar).unwrap();

    f.write(sidecar, "incomplete assessment");
    f.write("data/high.json", "[]\n");
    let project = f.project();
    let triage = serde_json::to_value(project.show(project.pair("triage").unwrap())).unwrap();
    assert!(triage.get("assessments").is_none());
    let problem = triage["assessment_problem"].as_str().unwrap();
    assert!(problem.contains("triage.md.asse"), "{problem}");
    assert!(problem.contains("expected value"), "{problem}");
    let high = serde_json::to_value(project.show(project.pair("high").unwrap())).unwrap();
    assert_eq!(high["working_differs"], true);
    assert_eq!(
        high["definition"]["state"]["content"]["snapshot"],
        adopted.to_string()
    );
}

fn plain_snapshot(root: &Path, body: &[u8]) -> PathBuf {
    let hex = evidence_ledger::objects::ObjectId::of(body).to_hex();
    root.join(".evidence/objects/blob")
        .join(&hex[..2])
        .join(&hex[2..])
}

#[test]
fn a_configured_store_can_read_adopted_bytes_and_reports_a_blocked_parent_path() {
    let fx = Fixture::new();
    fx.pipeline();
    fx.write(
        ".evidence/config.toml",
        "[store]\npath = 'separate/store'\nencryption = true\n",
    );
    let updated = fx.update(|_| {});
    assert!(!updated.has_failures(), "{updated:?}");
    let archived = fx.read("data/high.json");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&archived).unwrap(),
        json!([{
            "id": "CVE-1", "severity": "high"
        }])
    );
    let project = fx.project();
    let content = project.pair("high").unwrap().file.state().content.unwrap();
    assert_eq!(
        content.storage,
        Some(evidence::format::SnapshotStorage::Encrypted)
    );
    assert_eq!(
        fx.read("separate/store/.gitignore"),
        "/blob/\n/tree/\n/sealed/\n/tmp/\n"
    );
    assert!(fx.root.join("separate/store/sealed").is_dir());
    assert!(!fx.root.join(".evidence/objects/sealed").exists());
    fx.write("data/high.json", "[]\n");
    assert_eq!(
        project
            .snapshot_text(&content.snapshot.to_string())
            .unwrap(),
        archived
    );
    assert_eq!(fx.read("data/high.json"), "[]\n");

    std::fs::rename(fx.root.join("separate"), fx.root.join("previous-store")).unwrap();
    fx.write("separate", "replacement file\n");
    let Err(error) = Project::open(&fx.root) else {
        panic!("expected the configured store path to fail");
    };
    assert!(
        matches!(&error, evidence::Error::Io { path, source }
        if *path == fx.root.join("separate/store")
            && source.kind() == std::io::ErrorKind::NotADirectory),
        "{error:?}"
    );
    assert_eq!(fx.read("separate"), "replacement file\n");
}

#[test]
fn circular_claim_references_propagate_an_explicit_encryption_requirement() {
    use evidence::format::SnapshotStorage::{Encrypted, Plain};

    for (protection, storage) in [("", Plain), ("[storage]\nencryption = true\n\n", Encrypted)] {
        let f = Fixture::new();
        for (id, other, text, explicit) in [
            ("a", "b", "first note\n", ""),
            ("b", "a", "second note\n", protection),
        ] {
            f.write(&format!("{id}.md"), text);
            f.write(
                &format!("{id}.md.evid"),
                &format!("version = 1\nid = {id:?}\n\n{explicit}[[claims]]\nid = 'paired'\nselect = {{ whole = true }}\nevidence = [{other:?}]\n"),
            );
        }
        let mut project = f.project();
        let captured = project
            .capture_assessment_inputs(&[
                ("a".into(), "paired".into()),
                ("b".into(), "paired".into()),
            ])
            .unwrap();
        assert_eq!(captured.len(), 2);
        for (claim, other) in [(&captured[0], &captured[1]), (&captured[1], &captured[0])] {
            assert_eq!(claim.citations, [other.statement.as_str()]);
            assert_eq!(claim.target.statement.storage, Some(storage));
            assert_eq!(claim.target.citations[0].storage, Some(storage));
            assert_eq!(
                claim.target.citations[0].snapshot,
                other.target.statement.snapshot
            );
            assert_eq!(
                plain_snapshot(&f.root, claim.statement.as_bytes()).exists(),
                storage == Plain
            );
        }

        if storage == Encrypted {
            let public = f
                .read("a.md.evid")
                .replace("[[claims]]", "[storage]\nencryption = false\n\n[[claims]]");
            f.write("a.md.evid", &public);
            let diagnostic = f
                .project()
                .capture_assessment_inputs(&[("a".into(), "paired".into())])
                .unwrap_err()
                .to_string();
            assert!(
                diagnostic.contains("requests plaintext snapshots"),
                "{diagnostic}"
            );
            assert!(diagnostic.contains("`b` is encrypted"), "{diagnostic}");
            assert!(!plain_snapshot(&f.root, b"first note\n").exists());
        }
    }
}

#[test]
fn assessment_capture_uses_the_exact_directory_revision_named_by_a_citation() {
    let fx = Fixture::new();
    let old = "# Manual\n\nUse the north door.\n";
    let new = "# Manual\n\nUse the south door.\n";
    fx.write("manual/notes.md", old);
    fx.write(
        "manual.evid",
        "version = 1\nid = 'manual'\nformat = 'directory'\n",
    );
    fx.write("report.md", "The directions changed.\n");
    let definition = r#"version = 1
id = "report"

[[claims]]
id = "directions"
select = { lines = "1" }
evidence = [{ ref = "manual", path = "notes.md" }]
"#;
    fx.write("report.md.evid", definition);
    let targets = [("report".into(), "directions".into())];
    let first = fx.project().capture_assessment_inputs(&targets).unwrap();
    assert_eq!(first[0].citations, [old]);
    let historical = &first[0].target.citations[0];
    assert_eq!(
        historical.fragment,
        evidence_ledger::objects::ObjectId::of(old.as_bytes())
    );

    fx.write("manual/notes.md", new);
    fx.write(
        "report.md.evid",
        &definition.replace(
            r#"{ ref = "manual", path = "notes.md" }"#,
            &format!(
                r#"{{ ref = "manual", path = "notes.md", revision = "{}" }}, {{ ref = "manual", path = "notes.md" }}"#,
                historical.snapshot
            ),
        ),
    );
    let captured = fx.project().capture_assessment_inputs(&targets).unwrap();
    assert_eq!(captured[0].citations, [old, new]);
    let revisions = &captured[0].target.citations;
    assert_eq!(revisions[0].snapshot, historical.snapshot);
    assert_eq!(revisions[0].fragment, historical.fragment);
    assert_eq!(revisions[0].path.as_deref(), Some("notes.md"));
    assert_ne!(revisions[1].snapshot, historical.snapshot);
    assert_eq!(
        revisions[1].fragment,
        evidence_ledger::objects::ObjectId::of(new.as_bytes())
    );
    assert_eq!(fx.read("manual/notes.md"), new);
}

#[test]
fn assessment_capture_rejects_occupied_or_incompatible_sidecars() {
    let fx = Fixture::new();
    fx.pipeline();
    let assess = || {
        fx.project()
            .capture_assessment_inputs(&[("triage".into(), "findings".into())])
            .unwrap_err()
            .to_string()
    };
    let path = fx.root.join("reports/triage.md.asse");
    std::fs::create_dir(&path).unwrap();
    let error = assess();
    assert!(
        error.contains("triage.md.asse is not a regular file"),
        "{error}"
    );
    assert!(path.is_dir());
    std::fs::remove_dir(&path).unwrap();

    let incompatible = r#"{"version":1,"evidence":"another-report","runs":[]}"#;
    fx.write("reports/triage.md.asse", incompatible);
    let error = assess();
    assert!(
        error.contains("unsupported version or belongs to a different Evidence ID"),
        "{error}"
    );
    assert_eq!(fx.read("reports/triage.md.asse"), incompatible);

    fx.write(
        "reports/history.evid",
        "version = 1\nid = 'history'\nsubject = 'triage.md.asse'\n",
    );
    let error = assess();
    assert!(
        error.contains("triage.md.asse is already an Evidence subject"),
        "{error}"
    );
    assert_eq!(fx.read("reports/triage.md.asse"), incompatible);
}

#[test]
fn assessment_file_surfaces_directory_replacement_as_an_io_error() {
    let fx = Fixture::new();
    fx.pipeline();
    let project = fx.project();
    let pair = project.pair("triage").unwrap();
    assert!(project.assessment_file(pair).unwrap().is_none());

    std::fs::rename(fx.root.join("reports"), fx.root.join("previous-reports")).unwrap();
    std::fs::write(fx.root.join("reports"), "replacement file\n").unwrap();
    let error = project.assessment_file(pair).unwrap_err();
    assert!(
        matches!(&error, evidence::Error::Io { path, source }
            if *path == fx.root.join("reports/triage.md.asse")
                && source.kind() == std::io::ErrorKind::NotADirectory),
        "{error:?}"
    );
    assert_eq!(fx.read("reports"), "replacement file\n");
    assert_eq!(
        fx.read("previous-reports/triage.md"),
        "# Triage\n\n## Findings\n\nCVE-1 is high severity.\n\n## Background\n\nWritten by the team.\n\nUnbacked remark.\n"
    );
}

#[test]
fn assessment_publication_requires_all_captured_snapshots_and_can_be_retried() {
    use evidence::Error;

    let fx = Fixture::new();
    fx.write(".evidence/config.toml", "[store]\nencryption = false\n");
    fx.write("source.txt", "approved\n");
    fx.write("source.txt.evid", "version = 1\nid = 'source'\n");
    for (id, statement) in [("a", "approved\n"), ("b", "pending\n")] {
        fx.write(&format!("{id}.txt"), statement);
        fx.write(
            &format!("{id}.txt.evid"),
            &format!("version = 1\nid = {id:?}\n[[claims]]\nid = 'status'\nselect = {{ whole = true }}\nevidence = ['source']\n"),
        );
    }
    let mut project = fx.project().at("2026-05-10T01:00:00Z".parse().unwrap());
    let method = AssessmentMethod {
        kind: "status-check".into(),
        evaluator: "local-exact-match".into(),
        model: None,
    };
    let exchange = json!({"operation": "exact-match"});
    let empty = project
        .record_assessment(method.clone(), exchange.clone(), vec![])
        .unwrap_err();
    assert!(
        matches!(empty, Error::Invalid(message) if message == "an assessment must have at least one result")
    );
    let captured = project
        .capture_assessment_inputs(&[("a".into(), "status".into()), ("b".into(), "status".into())])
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
    assert_eq!(
        missing,
        evidence_ledger::objects::ObjectId::of(b"pending\n")
    );
    results[1].target.statement.storage = None;
    std::fs::remove_file(&snapshot).unwrap();
    let attempt = project
        .record_assessment(method.clone(), exchange.clone(), results.clone())
        .unwrap_err();
    assert!(matches!(attempt, Error::Conflict(message)
        if message == format!("b: snapshot {missing} is no longer available")));
    for id in ["a", "b"] {
        assert!(
            project
                .assessment_file(project.pair(id).unwrap())
                .unwrap()
                .is_none()
        );
    }

    std::fs::write(snapshot, b"pending\n").unwrap();
    results[1].target.statement.storage = Some(evidence::format::SnapshotStorage::Plain);
    let recorded = project
        .record_assessment(method.clone(), exchange.clone(), results.clone())
        .unwrap();
    let duplicate = project
        .record_assessment(method.clone(), exchange.clone(), results.clone())
        .unwrap();

    let reader = Fixture::new();
    reader.write("a.txt.evid", &fx.read("a.txt.evid"));
    reader.write("b.txt.evid", &fx.read("b.txt.evid"));
    reader.write("a.txt.asse", &fx.read("a.txt.asse"));
    let archived = format!(".evidence/assessments/{}", recorded.to_hex());
    reader.write(&archived, &fx.read(&archived));
    let mut copy = reader.project().at("2026-05-10T02:00:00Z".parse().unwrap());
    let replay = copy
        .record_assessment_replay(
            "a",
            recorded,
            method.clone(),
            json!({"replay_of": recorded}),
            results.clone(),
        )
        .unwrap();
    assert_ne!(replay, recorded);
    assert_eq!(
        copy.assessment_archive(copy.pair("a").unwrap(), replay)
            .unwrap()
            .results,
        results
    );
    assert_eq!(duplicate, recorded);
    for (index, id) in ["a", "b"].into_iter().enumerate() {
        let pair = project.pair(id).unwrap();
        let file = project.assessment_file(pair).unwrap().unwrap();
        assert_eq!(file.runs.len(), 1);
        assert_eq!(file.runs[0].id, recorded);
        assert_eq!(file.runs[0].results, [results[index].clone()]);
        let archive = project.assessment_archive(pair, recorded).unwrap();
        assert_eq!(archive.exchange, exchange);
        assert_eq!(archive.results, results);
    }
    for id in ["source", "a", "b"] {
        let path = format!("{id}.txt.evid");
        let definition = fx.read(&path);
        fx.write(
            &path,
            &format!("{definition}\n[storage]\nencryption = false\n"),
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
    let pair = copy.pair("a").unwrap();
    assert_eq!(
        copy.assessment_file(pair).unwrap().unwrap().runs[0].id,
        recorded
    );
    assert_eq!(
        copy.assessment_archive(pair, recorded).unwrap().results,
        results
    );
    copy.record_assessment_replay(
        "a",
        recorded,
        method.clone(),
        json!({"peer_replay_of": recorded}),
        results.clone(),
    )
    .unwrap();

    let later_exchange = json!({"operation": "exact-match", "attempt": 2});
    let later = project
        .record_assessment(method, later_exchange.clone(), results.clone())
        .unwrap();
    assert_ne!(later, recorded);
    for id in ["a", "b"] {
        let pair = project.pair(id).unwrap();
        let file = project.assessment_file(pair).unwrap().unwrap();
        assert_eq!(
            file.runs.iter().map(|run| run.id).collect::<Vec<_>>(),
            [recorded, later]
        );
        assert_eq!(
            project.assessment_archive(pair, later).unwrap().exchange,
            later_exchange
        );
    }
    assert_eq!(
        results[0].outcome,
        AssessmentOutcome::Assessed {
            value: json!({"matches": true})
        }
    );
    assert_eq!(
        results[1].outcome,
        AssessmentOutcome::Assessed {
            value: json!({"matches": false})
        }
    );

    let store = evidence_ledger::objects::Store::at(fx.root.join(".evidence/objects"));
    let unused = store.put_bytes(b"unreferenced draft\n").unwrap();
    for (id, body) in [
        ("source", "new source\n"),
        ("a", "new first statement\n"),
        ("b", "new second statement\n"),
    ] {
        fx.write(&format!("{id}.txt"), body);
    }
    let prune = project.prune_store(true).unwrap();
    assert!(prune.removed >= 1, "{prune:?}");
    assert!(!store.contains(&unused));
    for (index, id) in ["a", "b"].into_iter().enumerate() {
        let pair = project.pair(id).unwrap();
        for run in [recorded, later] {
            assert_eq!(
                project.assessment_archive(pair, run).unwrap().results,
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
fn assessment_replay_checks_the_archives_digest_and_schema_version() {
    let f = Fixture::new();
    f.pipeline();
    f.write(".evidence/config.toml", "[store]\nencryption = false\n");
    assert!(!f.update(|_| {}).has_failures());
    let mut project = f.project();
    let claim = project
        .capture_assessment_inputs(&[("triage".into(), "findings".into())])
        .unwrap()
        .pop()
        .unwrap();
    let citation: serde_json::Value = serde_json::from_str(&claim.citations[0]).unwrap();
    let assessment = project
        .record_assessment(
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
    let mut archive = project.assessment_archive(triage, assessment).unwrap();
    assert_eq!(archive.results.len(), 1);
    assert_eq!(archive.exchange["citation"]["id"], "CVE-1");
    let original = serde_json::to_vec(&archive).unwrap();
    assert_eq!(
        evidence_ledger::objects::ObjectId::of(&original),
        assessment
    );
    let path = plain_snapshot(&f.root, &original);
    std::fs::write(&path, b"damaged archive bytes").unwrap();
    let error = project.assessment_archive(triage, assessment).unwrap_err();
    assert!(
        error.to_string().contains("does not match its digest"),
        "{error}"
    );
    std::fs::write(path, original).unwrap();

    archive.version = 99;
    let sidecar = "reports/triage.md.asse";
    let original_sidecar = f.read(sidecar);
    let mut replaced: serde_json::Value = serde_json::from_str(&original_sidecar).unwrap();
    let store = evidence_ledger::objects::Store::at(f.root.join(".evidence/objects"));
    for (bytes, expected) in [
        (b"malformed record".to_vec(), "expected value"),
        (
            serde_json::to_vec(&archive).unwrap(),
            "unsupported assessment archive version",
        ),
    ] {
        let id = store.put_bytes(&bytes).unwrap();
        replaced["runs"][0]["id"] = json!(id.to_string());
        f.write(sidecar, &replaced.to_string());
        let error = project
            .assessment_archive(triage, id)
            .unwrap_err()
            .to_string();
        assert!(error.contains(expected), "{error}");
        assert!(error.contains(&id.to_string()), "{error}");
    }
    f.write(sidecar, &original_sidecar);
    assert_eq!(
        project
            .assessment_archive(triage, assessment)
            .unwrap()
            .version,
        1
    );
}

#[test]
fn replay_archive_is_reused_for_the_same_inputs_and_replaced_for_new_bytes() {
    let fx = Fixture::new();
    fx.write(
        "input.txt.evid",
        "version = 1\nid = 'input'\n[storage]\nencryption = true\n",
    );
    fx.write("input.txt", "first private input\n");
    fx.write(
        "output.txt.evid",
        r"version = 1
id = 'output'
[[productions]]
name = 'copy'
writes = ['subject']
inputs = ['input']
run = ['cp', '{input.input}', '{output}']
",
    );
    let replay = || {
        let lock: serde_json::Value =
            serde_json::from_str(&fx.read(".evidence/evidence.lock")).unwrap();
        let replay = &lock["evidence"]["output"]["replay"];
        assert_eq!(replay["inputs"], json!(["input"]));
        replay["object"]
            .as_str()
            .unwrap()
            .parse::<evidence_ledger::objects::ObjectId>()
            .unwrap()
    };

    let first = fx.update(|_| {});
    assert_eq!(first.runs.len(), 1);
    assert_eq!(first.runs[0].status, Some(RunStatus::Changed));
    assert_eq!(fx.read("output.txt"), "first private input\n");
    let original_archive = replay();

    let repeated = fx.update(|options| options.force = true);
    assert_eq!(repeated.runs.len(), 1);
    assert_eq!(repeated.runs[0].status, Some(RunStatus::Unchanged));
    assert_eq!(replay(), original_archive);

    fx.write("input.txt", "second private input\n");
    let revised = fx.update(|_| {});
    assert_eq!(revised.runs.len(), 1);
    assert_eq!(revised.runs[0].status, Some(RunStatus::Changed));
    assert_eq!(fx.read("output.txt"), "second private input\n");
    assert_ne!(replay(), original_archive);
}

#[test]
fn a_production_using_its_previous_subject_cannot_publish_it_as_plaintext() {
    use evidence::format::SnapshotStorage::Encrypted;

    let f = Fixture::new();
    let recipe = r#"version = 1
id = "journal"

[[productions]]
name = "append"
writes = ["subject"]
run = ["sh", "-c", 'if test -f "$1"; then cat "$1"; fi; printf "entry\n"', "sh", "{subject}"]
stdout = true
"#;
    f.write("journal.txt.evid", recipe);
    assert!(!f.update(|_| {}).has_failures());
    assert_eq!(f.read("journal.txt"), "entry\n");
    assert!(!f.update(|opts| opts.force = true).has_failures());
    let accepted = "entry\nentry\n";
    assert_eq!(f.read("journal.txt"), accepted);
    let project = f.project();
    let state = project.pair("journal").unwrap().file.state();
    let recorded = state.content.unwrap();
    assert_eq!(recorded.storage, Some(Encrypted));
    assert_eq!(
        recorded.snapshot,
        evidence_ledger::objects::ObjectId::of(accepted.as_bytes())
    );

    f.write(
        "journal.txt.evid",
        &recipe.replace(
            "[[productions]]",
            "[storage]\nencryption = false\n\n[[productions]]",
        ),
    );
    let denied = f.update(|opts| opts.force = true);
    assert!(denied.has_failures());
    assert_eq!(denied.runs[0].status, Some(RunStatus::Failed));
    let error = denied.runs[0].message.as_ref().unwrap();
    assert!(error.contains("`previous subject` is encrypted"), "{error}");
    assert_eq!(f.read("journal.txt"), accepted);
    assert!(!plain_snapshot(&f.root, accepted.as_bytes()).exists());
    let project = f.project();
    assert_eq!(
        project
            .pair("journal")
            .unwrap()
            .file
            .state()
            .content
            .unwrap()
            .snapshot,
        recorded.snapshot
    );
}

#[test]
fn snapshot_encryption_follows_used_versions_and_keeps_metadata_private() {
    use evidence::format::SnapshotStorage::{Encrypted, Plain};

    let fx = Fixture::new();
    for (id, storage) in [
        ("public", "[storage]\nencryption = false\n"),
        ("private", ""),
    ] {
        fx.write(
            &format!("{id}.txt.evid"),
            &format!(
                r#"version = 1
id = "{id}"
{storage}
[[productions]]
name = "fetch"
writes = ["subject"]
run = ["printf", "same input"]
stdout = true
"#
            ),
        );
    }
    for (id, inputs, storage) in [
        ("public-result", "\"public\"", ""),
        ("mixed-result", "\"public\", \"private\"", ""),
        (
            "forced-result",
            "\"public\"",
            "[storage]\nencryption = true\n",
        ),
        (
            "denied-result",
            "\"private\"",
            "[storage]\nencryption = false\n",
        ),
    ] {
        fx.write(
            &format!("{id}.txt.evid"),
            &format!(
                r#"version = 1
id = "{id}"
{storage}
[[productions]]
name = "derive"
writes = ["subject"]
inputs = [{inputs}]
run = ["printf", "{id} body"]
stdout = true
"#
            ),
        );
    }

    let report = fx.update(|_| {});
    let denied = report
        .runs
        .iter()
        .find(|r| r.id == "denied-result")
        .unwrap();
    assert_eq!(denied.status, Some(RunStatus::Failed));
    assert!(
        denied
            .message
            .as_ref()
            .unwrap()
            .contains("`private` is encrypted")
    );
    assert!(!fx.root.join("denied-result.txt").exists());
    assert!(!plain_snapshot(&fx.root, b"denied-result body").exists());
    let project = fx.project();
    let lock: serde_json::Value =
        serde_json::from_str(&fx.read(".evidence/evidence.lock")).unwrap();
    for (id, storage, name) in [
        ("public", Plain, "fetch"),
        ("private", Encrypted, "fetch"),
        ("public-result", Plain, "derive"),
        ("mixed-result", Encrypted, "derive"),
        ("forced-result", Encrypted, "derive"),
    ] {
        let state = project.pair(id).unwrap().file.state();
        assert_eq!(
            state.content.as_ref().unwrap().storage,
            Some(storage),
            "{id}"
        );
        assert_eq!(state.runs[name].subject_storage, Some(storage), "{id}");
        let evid = fx.read(&format!("{id}.txt.evid"));
        assert!(!evid.contains("[state"), "{id}");
        assert!(
            lock["evidence"][id]["replay"].is_null(),
            "all input bytes are publicly available: {id}"
        );
    }
    let mixed = project.pair("mixed-result").unwrap().file.state();
    let used = &mixed.runs["derive"].inputs;
    assert_eq!(used["public"].snapshot, used["private"].snapshot);
    assert_eq!(used["public"].storage, Some(Plain));
    assert_eq!(used["private"].storage, Some(Encrypted));
    assert_eq!(
        std::fs::read(plain_snapshot(&fx.root, b"public-result body")).unwrap(),
        b"public-result body"
    );
    assert!(!plain_snapshot(&fx.root, b"mixed-result body").exists());
    assert!(!plain_snapshot(&fx.root, b"forced-result body").exists());

    let checkout = Fixture::new();
    for file in ["public.txt.evid", "public-result.txt.evid"] {
        checkout.write(file, &fx.read(file));
    }
    checkout.write(
        ".evidence/evidence.lock",
        &fx.read(".evidence/evidence.lock"),
    );
    // A checkout needs the published chunks as well as the definition of an accepted revision.
    let error = checkout
        .project()
        .update(&UpdateOptions::default())
        .unwrap_err();
    assert!(error.to_string().contains("not found"), "{error}");
    assert!(!checkout.root.join("public-result.txt").exists());
}

#[test]
fn encrypted_pins_can_be_recovered_without_cached_state_and_missing_objects_are_reported() {
    use std::io::Read as _;

    let fx = Fixture::new();
    fx.pipeline();
    let report = fx.update(|_| {});
    assert!(!report.has_failures(), "{report:?}");
    fx.pin(&["triage"]);
    let project = fx.project();
    let expected = project.pair("triage").unwrap().file.state().pins;
    assert_eq!(expected.len(), 1);
    let findings = &expected["findings"];
    assert_eq!(findings.recorded_by.as_deref(), Some("tester"));
    let event = project
        .history("triage")
        .unwrap()
        .into_iter()
        .find(|event| event.operation == "pin")
        .unwrap();
    assert_eq!(event.claims, ["findings"]);
    assert_eq!(findings.evidence.len(), 1);
    assert_eq!(
        event.versions,
        [
            (
                findings.content.snapshot.unwrap().to_string(),
                findings.content.storage
            ),
            (
                findings.evidence[0].snapshot.to_string(),
                findings.evidence[0].storage
            ),
        ]
    );
    let lock: serde_json::Value =
        serde_json::from_str(&fx.read(".evidence/evidence.lock")).unwrap();
    let pin = &lock["evidence"]["triage"]["pins"];
    assert_eq!(pin["storage"], "encrypted");
    let object: evidence_ledger::objects::ObjectId =
        pin["object"].as_str().unwrap().parse().unwrap();
    let mut secret = zeroize::Zeroizing::new([0; 32]);
    std::fs::File::open(fx.root.join(".evidence/private/key"))
        .unwrap()
        .read_exact(secret.as_mut())
        .unwrap();
    let key = evidence_ledger::objects::EncryptionKey::new(secret);
    assert_eq!(pin["key"], key.id().to_string());
    let chunks = evidence_ledger::objects::ChunkStore::new(
        fx.root.join(".evidence/objects/pins/v1"),
        fx.root.join(".evidence/objects/tmp"),
    );
    let mut sealed = Vec::new();
    chunks
        .open(&object)
        .unwrap()
        .read_to_end(&mut sealed)
        .unwrap();
    let payload = key.open(b"evidence-pin-lock/v1\0triage", &sealed).unwrap();
    let archived = serde_json::from_slice::<std::collections::BTreeMap<_, _>>(&payload).unwrap();
    assert_eq!(archived, expected);
    assert!(key.open(b"evidence-pin-lock/v1\0another", &sealed).is_err());
    assert!(project.verify_store().unwrap().corrupt.is_empty());

    std::fs::rename(
        fx.root.join(".evidence/private/state"),
        fx.root.join(".evidence/private/saved-state"),
    )
    .unwrap();
    let reopened = fx.project();
    let actual = reopened.pair("triage").unwrap().file.state();
    assert_eq!(actual.pins, expected);
    assert!(!actual.pins_locked);

    let hex = object.to_hex();
    let manifest = fx
        .root
        .join(".evidence/objects/pins/v1/manifest")
        .join(&hex[..2])
        .join(&hex[2..]);
    let original = std::fs::read(&manifest).unwrap();
    std::fs::remove_file(&manifest).unwrap();
    assert_eq!(
        reopened.verify_store().unwrap().corrupt,
        [object.to_string()]
    );
    std::fs::write(manifest, original).unwrap();
    assert!(reopened.verify_store().unwrap().corrupt.is_empty());
}

#[test]
fn loading_rejects_unsupported_versions_and_conflicting_references_in_a_written_lockfile() {
    let fx = Fixture::new();
    fx.pipeline();
    fx.write(
        "public.txt.evid",
        r#"version = 1
id = "public"

[[productions]]
name = "fetch"
writes = ["subject"]
run = ["printf", "%s", "published text"]
stdout = true

[storage]
encryption = false
"#,
    );
    let result = fx.update(|_| {});
    assert!(!result.has_failures(), "{result:?}");
    let lock_path = ".evidence/evidence.lock";
    let saved = fx.read(lock_path);
    let lock: serde_json::Value = serde_json::from_str(&saved).unwrap();
    assert!(lock["evidence"]["public"]["plain"].is_object());
    assert!(lock["evidence"]["high"]["replay"].is_object());
    let mut document_version = lock.clone();
    document_version["version"] = json!(99);
    let mut replay_version = lock.clone();
    replay_version["evidence"]["high"]["replay"]["version"] = json!(99);
    let mut both = lock.clone();
    both["evidence"]["high"]["plain"] = lock["evidence"]["public"]["plain"].clone();
    for modified in [document_version, replay_version, both] {
        let bytes = modified.to_string();
        fx.write(lock_path, &bytes);
        let Err(error) = Project::open(&fx.root) else {
            panic!("read an invalid lockfile: {bytes}");
        };
        assert!(
            matches!(&error, evidence::Error::Invalid(message)
            if message.contains(".evidence/evidence.lock contains an unsupported version or incompatible references")),
            "{error:?}"
        );
        assert_eq!(fx.read(lock_path), bytes);
        assert_eq!(fx.read("public.txt"), "published text");
    }
    fx.write(lock_path, &saved);
    let reopened = fx.project();
    assert!(reopened.verify_store().unwrap().corrupt.is_empty());
    let published: evidence_ledger::objects::ObjectId =
        lock["evidence"]["public"]["plain"]["object"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
    let hex = published.to_hex();
    let manifest = fx
        .root
        .join(".evidence/objects/plain/v1/manifest")
        .join(&hex[..2])
        .join(&hex[2..]);
    let original = std::fs::read(&manifest).unwrap();
    std::fs::remove_file(&manifest).unwrap();
    assert_eq!(
        reopened.verify_store().unwrap().corrupt,
        [published.to_string()]
    );
    assert_eq!(fx.read("public.txt"), "published text");
    std::fs::write(manifest, original).unwrap();
    assert!(reopened.verify_store().unwrap().corrupt.is_empty());
    assert!(
        reopened
            .pair("high")
            .unwrap()
            .file
            .state()
            .content
            .is_some()
    );
}

#[test]
fn policy_change_on_identical_bytes_cascades_and_preserves_the_previous_copy_in_history() {
    use evidence::format::SnapshotStorage::Encrypted;

    let fx = Fixture::new();
    let source = r#"version = 1
id = "raw"

[[productions]]
name = "fetch"
writes = ["subject"]
run = ["printf", "fixed bytes"]
stdout = true
"#;
    fx.write(
        "raw.txt.evid",
        &format!("{source}\n[storage]\nencryption = false\n"),
    );
    fx.write(
        "derived.txt.evid",
        r#"version = 1
id = "derived"

[[productions]]
name = "copy"
writes = ["subject"]
inputs = ["raw"]
run = ["cp", "{input.raw}", "{output}"]
"#,
    );
    assert!(!fx.update(|_| {}).has_failures());
    let plain = plain_snapshot(&fx.root, b"fixed bytes");
    assert!(plain.exists());
    fx.write(
        "raw.txt.evid",
        &fx.read("raw.txt.evid")
            .replace("encryption = false", "encryption = true"),
    );
    let report = fx.update(|_| {});
    assert!(!report.has_failures(), "{report:?}");
    assert_eq!(report.runs.len(), 2, "{report:?}");
    for run in &report.runs {
        assert_eq!(run.status, Some(RunStatus::Changed));
        assert!(!run.content.as_ref().unwrap().changed);
    }
    let project = fx.project();
    let state = project.pair("derived").unwrap().file.state();
    assert_eq!(state.content.as_ref().unwrap().storage, Some(Encrypted));
    assert_eq!(state.runs["copy"].inputs["raw"].storage, Some(Encrypted));
    project.prune_store(false).unwrap();
    assert!(plain.exists());
    project.prune_store(true).unwrap();
    assert!(!plain.exists());
    let snapshot = state.content.unwrap().snapshot;
    assert_eq!(
        project.object(&snapshot.to_string()).unwrap(),
        Object::File(b"fixed bytes".to_vec())
    );
}

#[test]
fn written_and_generated_claims_inherit_protection_before_a_snapshot_is_written() {
    use evidence::format::SnapshotStorage::{Encrypted, Plain};

    let fx = Fixture::new();
    for (id, storage) in [
        ("manual-private", ""),
        ("manual-public", "[storage]\nencryption = false\n"),
        ("manual-derived", ""),
    ] {
        let target = if id == "manual-derived" {
            "manual-public"
        } else {
            id
        };
        fx.write(&format!("{id}.txt"), &format!("{id} body\n"));
        fx.write(
            &format!("{id}.txt.evid"),
            &format!(
                r#"version = 1
id = "{id}"
{storage}
[[claims]]
id = "boundary"
select = {{ lines = "1" }}
evidence = ["{target}"]
"#
            ),
        );
        fx.pin(&[id]);
    }
    let p = fx.project();
    let private = p.pair("manual-private").unwrap().file.state();
    assert_eq!(private.pins["boundary"].content.storage, Some(Encrypted));
    let public = p.pair("manual-public").unwrap().file.state();
    assert_eq!(public.pins["boundary"].content.storage, Some(Plain));
    let derived = p.pair("manual-derived").unwrap().file.state();
    assert_eq!(derived.pins["boundary"].content.storage, Some(Plain));
    assert!(!plain_snapshot(&fx.root, b"manual-private body\n").exists());
    assert!(plain_snapshot(&fx.root, b"manual-derived body\n").exists());

    fx.write("draft.txt", "new manual text\n");
    fx.write(
        "draft.txt.evid",
        r#"version = 1
id = "draft"
[storage]
encryption = false

[[claims]]
id = "check"
select = { lines = "1" }
evidence = ["manual-private"]
"#,
    );
    let pin = fx
        .project()
        .pin(&PinOptions {
            targets: vec!["draft".into()],
            ..PinOptions::default()
        })
        .unwrap();
    assert!(pin.has_failures());
    assert!(!plain_snapshot(&fx.root, b"new manual text\n").exists());

    let revision = private.pins["boundary"].content.snapshot.unwrap();
    fx.write(
        "manual-private.txt.evid",
        &fx.read("manual-private.txt.evid")
            .replace("[[claims]]", "[storage]\nencryption = false\n\n[[claims]]"),
    );
    fx.write("emit.sh", &format!(r#"printf 'generated body\n' > "$1"
printf '%s\n' '{{"claims":[{{"id":"out.check","select":{{"lines":"1"}},"evidence":[{{"ref":"manual-private","revision":"{revision}"}}]}}]}}' > "$2"
"#));
    let evid = r#"version = 1
id = "generated"
[storage]
encryption = false

[[productions]]
name = "derive"
writes = ["subject", "claims"]
namespace = "out"
inputs = ["manual-public"]
run = ["sh", "emit.sh", "{output}", "{claims}"]
"#;
    fx.write("generated.txt.evid", evid);
    let report = fx.update(|opts| opts.targets.push("generated".into()));
    assert!(report.has_failures(), "{report:?}");
    assert!(
        report.runs[0]
            .message
            .as_ref()
            .unwrap()
            .contains("`manual-private` is encrypted")
    );
    assert!(!plain_snapshot(&fx.root, b"generated body\n").exists());
    fx.write(
        "generated.txt.evid",
        &evid.replace("[storage]\nencryption = false\n", ""),
    );
    let report = fx.update(|opts| opts.targets.push("generated".into()));
    assert!(!report.has_failures(), "{report:?}");
    let p = fx.project();
    let state = p.pair("generated").unwrap().file.state();
    assert_eq!(state.content.as_ref().unwrap().storage, Some(Encrypted));
    assert_eq!(state.pins["out.check"].evidence[0].storage, Some(Encrypted));
    assert!(!plain_snapshot(&fx.root, b"generated body\n").exists());
}

#[test]
fn an_unpinned_input_inherits_storage_from_its_current_citation() {
    use evidence::format::SnapshotStorage::{Encrypted, Plain};

    let fx = Fixture::new();
    fx.write("source.txt", "cited source\n");
    fx.write(
        "reading.txt.evid",
        "version = 1\nid = 'reading'\n[[claims]]\nid = 'review'\nselect = { lines = '1' }\nevidence = ['source']\n",
    );
    fx.write(
        "report.txt.evid",
        "version = 1\nid = 'report'\n[[productions]]\nname = 'copy'\nwrites = ['subject']\ninputs = ['reading']\nrun = ['cp', '{input.reading}', '{output}']\n",
    );

    for (encrypted, body, storage) in [
        (false, "public reading\n", Plain),
        (true, "private reading\n", Encrypted),
    ] {
        fx.write(
            "source.txt.evid",
            &format!("version = 1\nid = 'source'\n[storage]\nencryption = {encrypted}\n"),
        );
        fx.write("reading.txt", body);
        let report = fx.update(|opts| opts.force = true);
        assert!(!report.has_failures(), "{report:?}");
        assert_eq!(fx.read("report.txt"), body);
        let project = fx.project();
        assert!(
            project
                .pair("reading")
                .unwrap()
                .file
                .state()
                .pins
                .is_empty()
        );
        let state = project.pair("report").unwrap().file.state();
        assert_eq!(state.runs["copy"].inputs["reading"].storage, Some(storage));
        assert_eq!(state.content.unwrap().storage, Some(storage));
        let public_object = plain_snapshot(&fx.root, body.as_bytes());
        if storage == Plain {
            assert_eq!(std::fs::read(public_object).unwrap(), body.as_bytes());
        } else {
            assert!(!public_object.exists());
        }
    }
}

#[test]
fn full_pipeline_update_pin_and_coverage() {
    let fx = Fixture::new();
    fx.pipeline();

    // First update runs everything in dependency order.
    let report = fx.update(|_| {});
    let ran: Vec<_> = report
        .runs
        .iter()
        .map(|r| (r.id.as_str(), r.status))
        .collect();
    assert_eq!(
        ran,
        vec![
            ("raw", Some(RunStatus::Changed)),
            ("high", Some(RunStatus::Changed))
        ]
    );
    assert!(fx.read("data/high.json").contains("CVE-1"));
    assert!(!fx.read("data/high.json").contains("CVE-2"));
    // Local state is separate from the untouched evidence definition.
    let evid = fx.read("data/raw.json.evid");
    assert!(evid.starts_with("version = 1\nid = \"raw\""));
    assert!(!evid.contains("[state"));
    assert!(!evid.contains("snapshot = \"sha256:"));
    assert!(
        evid.contains("path = \"upstream/vulns.json\""),
        "locator: {evid}"
    );
    let project = fx.project();
    let raw = project.pair("raw").unwrap().file.state();
    assert!(raw.content.is_some());
    assert_eq!(raw.runs["fetch"].locator["path"], "upstream/vulns.json");
    assert_eq!(project.history("raw").unwrap().len(), 1);

    // Nothing is due or stale now.
    assert!(fx.update(|_| {}).runs.is_empty());

    // The report is not pinned yet: stale claim; primary lines count as primary.
    assert_eq!(fx.health("triage"), Health::Stale);
    fx.pin(&["triage"]);
    assert_eq!(fx.health("triage"), Health::Ok);
    let p = fx.project();
    let cov = p.coverage(p.pair("triage").unwrap()).unwrap();
    assert_eq!(cov.counts.matched, 2, "{:?}", cov.segments);
    assert_eq!(cov.counts.primary, 1, "line 9 (line 10 is blank)");
    assert_eq!(
        cov.counts.uncovered, 3,
        "title, the Background heading, and the unbacked remark"
    );
    assert_eq!(cov.counts.total(), 6);
    assert!((cov.ratio - 0.5).abs() < f64::EPSILON);
    assert!((cov.evidence_ratio - 1.0 / 3.0).abs() < f64::EPSILON);
    assert_eq!(cov.lines[0], LineStatus::Uncovered);
    assert_eq!(
        [
            cov.lines[0].as_str(),
            cov.lines[4].as_str(),
            cov.lines[8].as_str()
        ],
        ["uncovered", "matched", "primary"]
    );

    // An upstream change irrelevant to the claimed fragment keeps the claim covered.
    fx.write(
        "upstream/vulns.json",
        r#"[{"id":"CVE-1","severity":"high"},{"id":"CVE-3","severity":"low"}]"#,
    );
    let report = fx.update(|o| o.force = true);
    assert_eq!(report.runs.len(), 2, "forced raw, then high cascades");
    assert_eq!(report.runs[1].status, Some(RunStatus::Unchanged));
    assert_eq!(fx.health("triage"), Health::Ok);

    // A relevant change makes the report stale, pointing at the claim's reference.
    fx.write(
        "upstream/vulns.json",
        r#"[{"id":"CVE-1","severity":"high","fixed":true}]"#,
    );
    let report = fx.update(|o| o.targets = vec!["data/raw.json".into()]);
    assert_eq!(
        report.runs.len(),
        2,
        "explicit path, then cascade to `high`"
    );
    assert_eq!(report.affected, vec!["triage".to_owned()]);
    let p = fx.project();
    let st = p.status(p.pair("triage").unwrap());
    assert_eq!(st.health, Health::Stale);
    assert_eq!(st.health.to_string(), "stale");
    let findings = st.claims.iter().find(|c| c.id == "findings").unwrap();
    assert_eq!(findings.health, ClaimHealth::Stale);
    assert_eq!(findings.health.to_string(), "stale");
    assert_eq!(findings.reasons[0].code, "reference-changed");
    let stale = p.coverage(p.pair("triage").unwrap()).unwrap();
    assert_eq!(stale.lines[4].as_str(), "stale");
    assert_eq!(stale.counts.stale, 2);
    assert_eq!(stale.counts.total(), 6);
    assert!((stale.ratio - 1.0 / 6.0).abs() < f64::EPSILON);
    assert_eq!(stale.evidence_ratio.to_bits(), 0.0_f64.to_bits());
    assert!(
        findings.reasons[0].message.contains("high#json_pointer=/0"),
        "{:?}",
        findings.reasons
    );
}

#[test]
fn coverage_json_records_excluded_lines_only_when_they_exist() {
    let fx = Fixture::new();
    fx.write("scope.txt", "included\nsecond line\n\n");
    let definition = r#"version = 1
id = "scope"
[[primary]]
select = { lines = "1" }
"#;
    fx.write("scope.txt.evid", definition);
    let coverage = || {
        let project = fx.project();
        project.coverage(project.pair("scope").unwrap()).unwrap()
    };
    let all = coverage();
    assert_eq!(all.counts.total(), 2);
    assert_eq!(all.lines[1], LineStatus::Uncovered);
    assert!(
        serde_json::to_value(&all).unwrap()["counts"]
            .get("excluded")
            .is_none()
    );

    fx.write(
        "scope.txt.evid",
        &format!(
            "{definition}\n[[scope]]\nselect = {{ lines = '2' }}\nexclude = true\n\
             \n[[primary]]\nselect = {{ lines = '2-3' }}\n"
        ),
    );
    let scoped = coverage();
    assert_eq!(scoped.counts.total(), 1);
    assert_eq!(scoped.counts.primary, 1);
    assert_eq!(scoped.lines[1].as_str(), "excluded");
    assert!((scoped.ratio - 1.0).abs() < f64::EPSILON);
    assert!((scoped.narrow_ratio - 1.0).abs() < f64::EPSILON);
    assert_eq!(
        serde_json::to_value(&scoped).unwrap()["counts"]["excluded"],
        1
    );
}

#[test]
fn coverage_breadth_and_ratios_ignore_blank_and_excluded_lines() {
    let fx = Fixture::new();
    let set_breadth = |minimum, share| {
        fx.write(
            ".evidence/config.local.toml",
            &format!("[coverage]\nbroad_min_lines = {minimum}\nbroad_share = {share}\n"),
        );
    };
    set_breadth(8, 0.5);
    fx.write("anchors.txt", "verified reference\n");
    fx.write("anchors.txt.evid", "version = 1\nid = 'anchors'\n");
    fx.write(
        "report.txt",
        "one\n\nthree\nfour\nfive\nsix\nseven\neight\nnine\nten\n",
    );
    fx.write(
        "report.txt.evid",
        r"version = 1
id = 'report'

[[scope]]
select = { lines = '4' }
exclude = true

[[primary]]
select = { lines = '9' }

[[claims]]
id = 'broad'
select = { lines = '1-7' }
broad = 'Single reference for this section'
evidence = [{ ref = 'anchors', select = { lines = '1' } }]

[[claims]]
id = 'narrow'
select = { lines = '8' }
evidence = [{ ref = 'anchors', select = { lines = '1' } }]
",
    );
    fx.pin(&["report"]);
    let coverage = || {
        let project = fx.project();
        project.coverage(project.pair("report").unwrap()).unwrap()
    };
    let report = coverage();
    assert_eq!(report.counts.total(), 8);
    assert_eq!(report.counts.excluded, 1);
    assert_eq!(report.lines[3], LineStatus::Excluded);
    assert_eq!(report.counts.matched, 6);
    assert_eq!(report.counts.primary, 1);
    assert_eq!(report.counts.uncovered, 1);
    assert!((report.ratio - 0.875).abs() < f64::EPSILON);
    assert!((report.evidence_ratio - 0.75).abs() < f64::EPSILON);
    assert!((report.narrow_ratio - 0.25).abs() < f64::EPSILON);
    assert!((report.narrow_evidence_ratio - 0.125).abs() < f64::EPSILON);
    let segments: Vec<_> = report
        .segments
        .iter()
        .map(|segment| {
            (
                segment.start,
                segment.end,
                segment.status,
                segment
                    .claims
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    assert_eq!(
        segments,
        [
            (1, 3, LineStatus::Matched, vec!["broad"]),
            (4, 4, LineStatus::Excluded, vec!["broad"]),
            (5, 7, LineStatus::Matched, vec!["broad"]),
            (8, 8, LineStatus::Matched, vec!["narrow"]),
            (9, 9, LineStatus::Primary, vec![]),
            (10, 10, LineStatus::Uncovered, vec![]),
        ]
    );
    assert_eq!(report.broad.len(), 1, "{:?}", report.broad);
    let wide = &report.broad[0];
    assert_eq!(wide.claim, "report#broad");
    assert_eq!(wide.target, "report");
    assert_eq!(wide.path, None);
    assert_eq!(wide.lines, (1, 7));
    assert_eq!((wide.selected, wide.total), (5, 8));
    assert!((wide.share - 0.625).abs() < f64::EPSILON);
    assert_eq!(
        wide.acknowledged.as_deref(),
        Some("Single reference for this section")
    );

    set_breadth(9, 0.5);
    let short = coverage();
    assert!(short.broad.is_empty());
    assert!((short.narrow_ratio - 0.875).abs() < f64::EPSILON);
    set_breadth(8, 0.625);
    let boundary = coverage();
    assert!(boundary.broad.is_empty());
    assert!((boundary.narrow_evidence_ratio - 0.75).abs() < f64::EPSILON);
    set_breadth(8, 0.5);

    std::fs::remove_file(fx.root.join("anchors.txt.evid")).unwrap();
    let broken = coverage();
    assert_eq!(broken.counts.total(), 8);
    assert_eq!(broken.counts.broken, 6);
    assert_eq!(broken.counts.matched, 0);
    assert_eq!(broken.lines[4].as_str(), "broken");
    assert!((broken.ratio - 0.125).abs() < f64::EPSILON);
    assert!((broken.narrow_ratio - 0.125).abs() < f64::EPSILON);

    let definition = fx.read("report.txt.evid");
    fx.write(
        "report.txt.evid",
        &definition.replace("lines = '1-7'", "whole = true"),
    );
    let whole = coverage();
    assert_eq!(whole.broad.len(), 1);
    assert_eq!(whole.broad[0].lines, (1, 10));
    assert_eq!((whole.broad[0].selected, whole.broad[0].total), (8, 8));
    assert!((whole.broad[0].share - 1.0).abs() < f64::EPSILON);
}

#[test]
fn merging_public_pins_records_concurrent_changes_to_the_same_claim() {
    let fx = Fixture::new();
    let source = "stable source text\n";
    let body = "shared statement\nleft statement\nright statement\n";
    fx.write("source.txt", source);
    fx.write(
        "source.txt.evid",
        "version = 1\nid = 'source'\n[storage]\nencryption = false\n",
    );
    fx.write("notes.txt", body);
    let definition = r"version = 1
id = 'notes'
[storage]
encryption = false

[[claims]]
id = 'shared'
select = { lines = '1' }
evidence = [{ ref = 'source', select = { lines = '1' } }]

[[claims]]
id = 'left'
select = { lines = '2' }
evidence = [{ ref = 'source', select = { lines = '1' } }]

[[claims]]
id = 'right'
select = { lines = '3' }
evidence = [{ ref = 'source', select = { lines = '1' } }]
";
    fx.write("notes.txt.evid", definition);
    assert!(!fx.update(|_| {}).has_failures());
    fx.pin(&["source"]);
    let base_at = "2025-01-01T00:00:00Z".parse().unwrap();
    let left_at = "2025-01-02T00:00:00Z".parse().unwrap();
    let right_at = "2025-01-03T00:00:00Z".parse().unwrap();
    let pin = |project: &mut Project, claims: &[&str]| {
        let report = project
            .pin(&PinOptions {
                targets: claims
                    .iter()
                    .map(|claim| format!("notes#{claim}"))
                    .collect(),
                by: None,
                dry_run: false,
            })
            .unwrap();
        assert!(report.recorded && !report.has_failures(), "{report:?}");
        let history = project.version_log("notes", None, false).unwrap();
        let record = serde_json::to_value(&history[0].record).unwrap();
        assert_eq!(record["lock"]["pins"]["storage"], "plain", "{record}");
        history[0].version
    };
    let mut project = fx.project().at(base_at);
    let base = pin(&mut project, &["shared"]);
    project.change_branch("left-pins", false).unwrap();
    project.change_branch("right-pins", false).unwrap();

    project.switch_branch("left-pins").unwrap();
    let mut project = project.at(left_at);
    let left = pin(&mut project, &["shared", "left"]);
    let left_pins = project.pair("notes").unwrap().file.state().pins;
    assert_eq!(left_pins["shared"].recorded_at, left_at);
    assert!(!left_pins.contains_key("right"));

    project.switch_branch("right-pins").unwrap();
    let mut project = project.at(right_at);
    let right = pin(&mut project, &["shared", "right"]);
    let right_pins = project.pair("notes").unwrap().file.state().pins;
    assert_eq!(right_pins["shared"].recorded_at, right_at);
    assert!(!right_pins.contains_key("left"));

    let issues = project.merge_branch("left-pins").unwrap();
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].code, "conflict");
    let history = project.version_log("notes", None, false).unwrap();
    let last = &history[0].record;
    assert_eq!(last.kind, evidence::distributed::RecordKind::Conflict);
    assert_eq!(last.conflicts, ["pins.shared"]);
    assert_eq!(last.ancestor, Some(base));
    let mut parents = [left, right];
    parents.sort_unstable();
    assert_eq!(last.parents, parents);
    let notes = project.pair("notes").unwrap();
    let pins = notes.file.state().pins;
    assert_eq!(pins, right_pins);
    assert_eq!(fx.read("notes.txt"), body);
    assert_eq!(fx.read("notes.txt.evid"), definition);
}

#[test]
fn fixed_revisions_ignore_upstream_changes_but_not_edits() {
    let fx = Fixture::new();
    fx.pipeline();
    fx.update(|_| {});
    let p = fx.project();
    let high = p.status(p.pair("high").unwrap()).snapshot.unwrap();
    let evid = fx.read("reports/triage.md.evid").replace(
        "select = { json_pointer = \"/0\" } }",
        &format!("select = {{ json_pointer = \"/0\" }}, revision = \"{high}\" }}"),
    );
    fx.write("reports/triage.md.evid", &evid);
    fx.pin(&["reports/triage.md"]);
    fx.write(
        "upstream/vulns.json",
        r#"[{"id":"CVE-9","severity":"high"}]"#,
    );
    fx.update(|o| o.force = true);
    assert_eq!(
        fx.health("triage"),
        Health::Ok,
        "a fixed revision does not follow upstream changes"
    );

    // Editing the claimed text breaks the claim: its heading is gone.
    let text = fx
        .read("reports/triage.md")
        .replace("## Findings", "## Findings (updated)");
    fx.write("reports/triage.md", &text);
    let p = fx.project();
    let st = p.status(p.pair("triage").unwrap());
    assert_eq!(
        st.health,
        Health::Broken,
        "heading no longer exists: {:?}",
        st.reasons
    );
}

#[test]
fn invalid_output_keeps_previous_snapshot() {
    let fx = Fixture::new();
    fx.pipeline();
    fx.update(|_| {});
    let before = fx.read("data/raw.json");

    // Violates the schema.
    fx.write("upstream/vulns.json", r#"[{"id":"CVE-1"}]"#);
    let report = fx.update(|o| o.targets = vec!["raw".into()]);
    assert_eq!(report.runs[0].status, Some(RunStatus::Failed));
    assert!(
        report.runs[0]
            .message
            .as_deref()
            .unwrap()
            .contains("schema")
    );
    assert_eq!(
        fx.read("data/raw.json"),
        before,
        "good data is never replaced by bad data"
    );
    assert_eq!(fx.health("raw"), Health::Failed);
    assert_eq!(report.runs.len(), 1, "failed runs do not cascade");

    // Fails verification (empty array).
    fx.write("upstream/vulns.json", "[]");
    let report = fx.update(|o| o.targets = vec!["raw".into()]);
    assert!(
        report.runs[0]
            .message
            .as_deref()
            .unwrap()
            .contains("verification failed")
    );
    assert_eq!(fx.read("data/raw.json"), before);

    // Recovery clears the failure.
    fx.write(
        "upstream/vulns.json",
        r#"[{"id":"CVE-5","severity":"high"}]"#,
    );
    fx.update(|o| o.targets = vec!["raw".into()]);
    assert_eq!(fx.health("raw"), Health::Ok);
}

#[test]
fn intervals_isolation_and_dry_run() {
    let fx = Fixture::new();
    fx.pipeline();
    fx.update(|_| {});

    // Two hours later the 1h source is due; `update` without paths picks it up.
    let later = jiff::Timestamp::now()
        .checked_add(jiff::SignedDuration::from_hours(2))
        .unwrap();
    let plan = fx
        .project()
        .at(later)
        .update(&UpdateOptions {
            dry_run: true,
            ..UpdateOptions::default()
        })
        .unwrap();
    assert!(plan.dry_run);
    assert_eq!(
        plan.runs.len(),
        2,
        "raw is due; high would cascade: {:?}",
        plan.runs
    );
    assert_eq!(plan.runs[0].reasons[0].code, "due");
    assert!(plan.runs.iter().all(|r| r.status.is_none()));

    // --isolated updates only the selection and reports dependents as affected.
    fx.write(
        "upstream/vulns.json",
        r#"[{"id":"CVE-7","severity":"high"}]"#,
    );
    let report = fx.update(|o| {
        o.targets = vec!["raw".into()];
        o.isolated = true;
    });
    assert!(!report.dry_run);
    assert_eq!(report.runs.len(), 1);
    assert_eq!(
        report.affected,
        vec!["high".to_owned(), "triage".to_owned()]
    );
    assert_eq!(fx.health("high"), Health::Stale);

    // A plain update now catches up the stale filtered pair.
    let report = fx.update(|_| {});
    assert_eq!(report.runs.len(), 1);
    assert_eq!(report.runs[0].id, "high");
}

#[test]
fn modified_subjects_and_missing_subjects_are_detected() {
    let fx = Fixture::new();
    fx.pipeline();
    fx.update(|_| {});
    fx.write("data/high.json", "[]\n");
    assert_eq!(fx.health("high"), Health::Modified);
    let report = fx.update(|_| {});
    assert_eq!(report.runs[0].id, "high");
    assert_eq!(fx.health("high"), Health::Ok);

    std::fs::remove_file(fx.root.join("data/high.json")).unwrap();
    assert_eq!(fx.health("high"), Health::Missing);
    fx.update(|_| {});
    assert!(fx.root.join("data/high.json").is_file());
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// A git sync is an ordinary directory source: `git clone` writes `{output}`, and the commit
/// is recorded through a locator command. Nothing in Evidence knows about git.
#[test]
fn directory_sources_and_store_prune() {
    let fx = Fixture::new();
    let upstream = fx.root.join("upstream-repo");
    fx.write("upstream-repo/a.txt", "a");
    fx.write("upstream-repo/sub/b.txt", "b");
    git(&upstream, &["init", "-q", "-b", "main"]);
    git(&upstream, &["add", "."]);
    git(&upstream, &["commit", "-q", "-m", "one"]);
    let first = git(&upstream, &["rev-parse", "HEAD"]);
    fx.write(
        "mirror.evid",
        r#"version = 1
id = "mirror"

[[productions]]
name = "sync"
writes = ["subject"]
run = ["git", "clone", "-q", "--depth=1", "--branch", "main", "file://{root}/upstream-repo", "{output}"]
locator = { remote = "upstream-repo", ref = "main", commit = ["git", "-C", "{output}", "rev-parse", "HEAD"] }
"#,
    );
    fx.update(|_| {});
    assert_eq!(fx.read("mirror/sub/b.txt"), "b");
    let p = fx.project();
    let state = p.pair("mirror").unwrap().file.state();
    assert_eq!(state.runs["sync"].locator["commit"], first);
    assert_eq!(state.runs["sync"].locator["ref"], "main");
    let snap = state.content.unwrap().snapshot;
    let a = evidence_ledger::objects::ObjectId::of(b"a").short();
    let b = evidence_ledger::objects::ObjectId::of(b"b").short();
    assert_eq!(
        p.snapshot_text(&snap.to_string()).unwrap(),
        format!("a.txt  {a}\nsub/b.txt  {b}")
    );
    assert_eq!(
        p.object(&format!("{snap}:sub/b.txt")).unwrap(),
        Object::File(b"b".to_vec())
    );
    assert!(
        p.object(&format!("{snap}:.git")).is_err(),
        "the .git directory is not part of the snapshot"
    );

    fx.write("upstream-repo/a.txt", "changed");
    git(&upstream, &["commit", "-q", "-am", "two"]);
    let report = fx.update(|o| o.force = true);
    assert_eq!(report.runs[0].status, Some(RunStatus::Changed));
    let p = fx.project();
    let state = p.pair("mirror").unwrap().file.state();
    assert_eq!(
        state.runs["sync"].locator["commit"],
        git(&upstream, &["rev-parse", "HEAD"])
    );
    // The old tree is still referenced by history, so it survives a normal prune.
    let kept = fx.project().prune_store(false).unwrap();
    assert_eq!(kept.removed, 0);
    assert!(fx.project().object(&snap.to_string()).is_ok());
    let dropped = fx.project().prune_store(true).unwrap();
    assert!(dropped.removed > 0);
    assert!(fx.project().object(&snap.to_string()).is_err());
}

#[test]
fn cycles_and_unknown_refs_are_reported() {
    let fx = Fixture::new();
    fx.write(
        "a.json.evid",
        "version = 1\nid = \"a\"\n[[productions]]\nname = \"t\"\nwrites = [\"subject\"]\ninputs = [\"b\"]\nrun = [\"cp\", \"{input.b}\", \"{output}\"]\n",
    );
    fx.write(
        "b.json.evid",
        "version = 1\nid = \"b\"\n[[productions]]\nname = \"t\"\nwrites = [\"subject\"]\ninputs = [\"a\", \"ghost\"]\nrun = [\"cp\", \"{input.a}\", \"{output}\"]\n",
    );
    let p = fx.project();
    let diagnostics = p.problems();
    assert!(
        diagnostics.iter().any(|diagnostic| {
            diagnostic.code == "cycle"
                && diagnostic.message == "production cycle: a/t -> b/t -> a/t"
        }),
        "{diagnostics:?}"
    );
    assert!(
        diagnostics.iter().any(|diagnostic| {
            diagnostic.code == "unknown-ref"
                && diagnostic.message.contains("ghost")
                && diagnostic.file.as_deref() == Some(Path::new("b.json.evid"))
        }),
        "{diagnostics:?}"
    );
    let err = fx
        .project()
        .update(&UpdateOptions {
            ..UpdateOptions::default()
        })
        .unwrap_err();
    assert!(
        matches!(&err, evidence::Error::Cycle(path) if path == &["a/t", "b/t", "a/t"]),
        "{err}"
    );
    assert!(!fx.root.join("a.json").exists());
    assert!(!fx.root.join("b.json").exists());
}

#[test]
fn directory_subjects_are_not_scanned_for_evidence_files() {
    let fx = Fixture::new();
    fx.write("vendor/repo/inner.json.evid", "garbage");
    fx.write(
        "vendor/repo.evid",
        "version = 1\nid = \"repo\"\n[[productions]]\nname = \"sync\"\nwrites = [\"subject\"]\nrun = [\"git\", \"clone\", \"x\", \"{output}\"]\n",
    );
    let p = fx.project();
    assert_eq!(p.pairs().len(), 1);
    assert!(p.problems().is_empty(), "{:?}", p.problems());
}

#[test]
fn version_diffs_report_changed_definitions_and_pins_for_identical_subject_bytes() {
    let fx = Fixture::new();
    fx.write("notes.txt", "first observation\nsecond observation\n");
    let before = r#"version = 1
id = "notes"
title = "First title"
description = "Obsolete notes"

[storage]
encryption = false

[[claims]]
id = "fact"
select = { lines = "1" }
evidence = ["notes"]
"#;
    fx.write("notes.txt.evid", before);
    fx.pin(&["notes"]);
    let history = fx.project().version_log("notes", None, false).unwrap();
    let first = format!("notes@{}", history[0].version);
    assert!(history[0].changes.contains(&"subject".into()));
    assert!(history[0].changes.contains(&"pin:fact".into()));

    let after = before
        .replace("First title", "Revised title")
        .replace("description = \"Obsolete notes\"", "tags = [\"reviewed\"]")
        .replace("lines = \"1\"", "lines = \"2\"");
    fx.write("notes.txt.evid", &after);
    fx.pin(&["notes"]);
    let project = fx.project();
    let result = project.version_diff(&first, Some("notes")).unwrap();
    let changes = [
        "~claims.fact.select.lines",
        "-description",
        "+tags",
        "~title",
        "subject",
        "pin:fact",
    ];
    assert_eq!(result.changes, changes);
    assert_eq!(
        result.definition,
        [
            "~claims.fact.select.lines",
            "    - \"1\"",
            "    + \"2\"",
            "-description",
            "    - \"Obsolete notes\"",
            "+tags",
            "    + [\"reviewed\"]",
            "~title",
            "    - \"First title\"",
            "    + \"Revised title\"",
        ]
    );
    assert_eq!(result.subject, None);
    assert!(result.claims.is_empty());

    let history = project.version_log("notes", None, false).unwrap();
    assert_eq!(history[0].changes, changes);
    let same = project.version_diff("notes", Some("notes")).unwrap();
    assert!(same.changes.is_empty(), "{same:?}");
    assert!(same.definition.is_empty());
    assert_eq!(same.subject, None);
    assert!(same.claims.is_empty());
}

#[test]
fn merges_disjoint_text_edits_at_the_size_limit_and_keeps_both_oversized_versions() {
    use evidence::distributed::RecordKind;

    const LIMIT: usize = 256 * 1024;
    for size in [LIMIT, LIMIT + 1] {
        let fx = Fixture::new();
        let middle = "x".repeat(size - "first\n\nthird\n".len());
        let body = |first, third| format!("{first}\n{middle}\n{third}\n");
        fx.write("notes.txt", &body("first", "third"));
        fx.write(
            "notes.txt.evid",
            "version = 1\nid = 'notes'\n[storage]\nencryption = false\n",
        );
        fx.pin(&["notes"]);
        let mut project = fx.project();
        let head =
            |project: &Project| project.version_log("notes", None, false).unwrap()[0].version;
        let base = head(&project);
        project.change_branch("proposal", false).unwrap();
        project.switch_branch("proposal").unwrap();
        fx.write("notes.txt", &body("first", "THIRD"));
        fx.pin(&["notes"]);
        let proposal = head(&project);
        project.switch_branch("main").unwrap();
        assert!(fx.read("notes.txt") == body("first", "third"));
        let current = body("FIRST", "third");
        fx.write("notes.txt", &current);
        fx.pin(&["notes"]);
        let main = head(&project);

        let issues = project.merge_branch("proposal").unwrap();
        let history = project.version_log("notes", None, false).unwrap();
        let result = &history[0].record;
        let mut parents = [main, proposal];
        parents.sort_unstable();
        assert_eq!(result.parents, parents);
        assert_eq!(result.ancestor, Some(base));
        if size == LIMIT {
            assert!(issues.is_empty(), "{issues:?}");
            assert_eq!(result.kind, RecordKind::Merge);
            assert!(result.conflicts.is_empty());
            assert!(fx.read("notes.txt") == body("FIRST", "THIRD"));
        } else {
            assert_eq!(result.kind, RecordKind::Conflict);
            assert_eq!(result.conflicts, ["subject"]);
            assert_eq!(issues.len(), 1, "{issues:?}");
            assert_eq!(issues[0].code, "conflict");
            assert_eq!(issues[0].id, "notes");
            assert!(fx.read("notes.txt") == current);
        }
    }
}

#[test]
fn version_history_reports_an_acquisition_locator_change_for_identical_content() {
    let fx = Fixture::new();
    let content = "verified source text\n";
    fx.write("source/v1", content);
    fx.write("source/v2", content);
    fx.write("source/latest", "v1\n");
    fx.write(
        "raw.txt.evid",
        r#"version = 1
id = "raw"

[[productions]]
name = "fetch"
writes = ["subject"]
run = ["sh", "-c", 'cp "source/$(cat source/latest)" "$1"', "sh", "{output}"]
reconstruct = ["cp", "source/{locator.version}", "{output}"]
locator.version = ["cat", "source/latest"]
"#,
    );
    let acquire = || {
        let report = fx.update(|opts| {
            opts.targets.push("raw".into());
            opts.force = true;
        });
        assert_eq!(report.runs.len(), 1, "{report:?}");
        assert!(!report.has_failures(), "{report:?}");
        assert_eq!(fx.read("raw.txt"), content);
        let mut history = fx.project().version_log("raw", None, false).unwrap();
        history.remove(0)
    };
    let first = acquire();
    let previous = serde_json::to_value(&first.record).unwrap();
    assert_eq!(previous["lock"]["acquisition"]["locator"]["version"], "v1");
    fx.write("source/latest", "v2\n");
    let latest = acquire();
    assert_eq!(latest.record.parents, [first.version]);
    assert_eq!(latest.changes, ["acquisition"]);
    let current = serde_json::to_value(&latest.record).unwrap();
    assert_eq!(current["lock"]["acquisition"]["locator"]["version"], "v2");
    let diff = fx
        .project()
        .version_diff(&format!("raw@{}", first.version), Some("raw"))
        .unwrap();
    assert_eq!(diff.changes, ["acquisition"]);
    assert!(diff.definition.is_empty());
    assert_eq!(diff.subject, None);
}

#[test]
fn validate_reports_command_and_schema_problems() {
    let fx = Fixture::new();
    fx.pipeline();
    fx.write(
        "bad.json.evid",
        "version = 1\nid = \"bad\"\n[[productions]]\nname = \"p\"\nwrites = [\"subject\"]\nrun = [\"cp\", \"{input.nope}\", \"{output}\"]\nnot_an_option = 1\n",
    );
    fx.write(
        "ghost.json.evid",
        "version = 1\nid = \"ghost\"\n[[productions]]\nname = \"p\"\nwrites = [\"subject\"]\nrun = [\"no-such-program-xyz\", \"{output}\"]\n",
    );
    let p = fx.project();
    let diags = p.validate(&[]).unwrap();
    let codes: Vec<_> = diags.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"schema"), "unknown key: {codes:?}");
    assert!(codes.contains(&"program-not-found"), "{codes:?}");
    assert!(
        codes.contains(&"input-not-ready"),
        "never produced: {codes:?}"
    );
    std::fs::remove_file(fx.root.join("reports/triage.md")).unwrap();
    let codes: Vec<_> = fx
        .project()
        .validate(&[])
        .unwrap()
        .iter()
        .map(|d| d.code)
        .collect();
    assert!(
        codes.contains(&"missing-subject"),
        "an editable subject: {codes:?}"
    );

    fx.write(
        "bad.json.evid",
        "version = 1\nid = \"bad\"\n[[productions]]\nname = \"p\"\nwrites = [\"subject\"]\nrun = [\"cp\", \"{input.nope}\", \"{output}\"]\n",
    );
    let p = fx.project();
    let diags = p.validate(&[]).unwrap();
    assert!(
        diags
            .iter()
            .any(|d| d.code == "placeholder" && d.message.contains("input.nope")),
        "{diags:?}"
    );
}

#[test]
fn validation_reports_a_missing_adopted_snapshot_and_the_broken_claim() {
    let fx = Fixture::new();
    let subject = "a recorded observation\n";
    fx.write("seed.txt", subject);
    let definition = r#"version = 1
id = "notes"

[storage]
encryption = false

[[claims]]
id = "fact"
select = { lines = "1" }
evidence = ["notes"]

[[productions]]
name = "build"
writes = ["subject"]
run = ["cp", "seed.txt", "{output}"]
"#;
    fx.write("notes.txt.evid", definition);
    let report = fx.update(|opts| opts.targets.push("notes".into()));
    assert_eq!(report.runs.len(), 1, "{report:?}");
    assert!(!report.has_failures(), "{report:?}");
    fx.pin(&["notes"]);
    let targets = ["notes".into()];
    assert!(fx.project().validate(&targets).unwrap().is_empty());

    let hash = evidence_ledger::objects::ObjectId::of(subject.as_bytes());
    let project = fx.project();
    let adopted = project.pair("notes").unwrap().file.state().content.unwrap();
    assert_eq!(adopted.snapshot, hash);
    fx.write(
        "notes.txt.evid",
        &definition.replace("lines = \"1\"", "lines = \"20\""),
    );
    let diagnostics = fx.project().validate(&targets).unwrap();
    let [claim] = diagnostics.as_slice() else {
        panic!("expected just the claim error: {diagnostics:?}");
    };
    assert_eq!(claim.code, "claim-broken");
    assert!(claim.message.contains("claim `fact`: range"), "{claim:?}");
    assert!(claim.message.contains("20"), "{claim:?}");

    std::fs::remove_file(plain_snapshot(&fx.root, subject.as_bytes())).unwrap();
    let diagnostics = fx.project().validate(&targets).unwrap();
    let codes: Vec<_> = diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code)
        .collect();
    assert_eq!(
        codes,
        ["snapshot-missing", "claim-broken"],
        "{diagnostics:?}"
    );
    let [snapshot, claim] = diagnostics.as_slice() else {
        panic!("expected the snapshot warning and the claim error");
    };
    assert_eq!(
        snapshot.message,
        format!(
            "adopted version {} is not in the object store",
            hash.short()
        )
    );
    assert!(!snapshot.is_error());
    assert!(claim.message.contains("claim `fact`:"), "{claim:?}");
    assert!(claim.is_error());
    for diagnostic in diagnostics {
        assert_eq!(
            diagnostic.file.as_deref(),
            Some(Path::new("notes.txt.evid"))
        );
    }
    assert_eq!(fx.read("notes.txt"), subject);
}

#[test]
fn validation_resolves_relative_programs_and_defers_template_paths() {
    use std::os::unix::fs::PermissionsExt;

    let fx = Fixture::new();
    for (file, body) in [
        ("notes.txt", "#!/bin/sh\nprintf '%s\\n' 'field note'\n"),
        ("in-root", "#!/bin/sh\ngrep -q 'field note' \"$1\"\n"),
        ("tools/inspect", "#!/bin/sh\ngrep -q 'field note' \"$1\"\n"),
    ] {
        let path = fx.write(file, body);
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    fx.write("source.txt", "field note\n");
    let definition = |cwd, run| {
        format!(
            r"version = 1
id = 'notes'

[verify]
cwd = '{cwd}'
run = ['{run}', '{{subject}}']

[[productions]]
name = 'build'
writes = ['subject']
run = ['cp', 'source.txt', '{{output}}']
"
        )
    };
    let targets = ["notes".into()];
    for (cwd, run) in [
        ("tools", "./inspect"),
        ("{root}", "./in-root"),
        ("{root}", "{subject}"),
    ] {
        fx.write("notes.txt.evid", &definition(cwd, run));
        let diagnostics = fx.project().validate(&targets).unwrap();
        assert!(diagnostics.is_empty(), "{cwd}, {run}: {diagnostics:?}");
    }
    fx.write("notes.txt.evid", &definition(".", "./inspect"));
    let diagnostics = fx.project().validate(&targets).unwrap();
    let [missing] = diagnostics.as_slice() else {
        panic!("expected one missing program diagnostic: {diagnostics:?}");
    };
    assert_eq!(missing.code, "program-not-found");
    assert_eq!(missing.pointer.as_deref(), Some("/verify"));
    assert_eq!(missing.file.as_deref(), Some(Path::new("notes.txt.evid")));
    assert!(missing.message.contains("`./inspect`"));
    assert!(!missing.is_error());
}

#[test]
fn validation_filters_requested_pairs_and_reports_subject_schema_errors() {
    let fx = Fixture::new();
    fx.write(
        "ready.schema.json",
        r#"{"type":"object","properties":{"ready":{"type":"boolean"}},"required":["ready"]}"#,
    );
    fx.write("wrong.json", r#"{"ready":"pending"}"#);
    fx.write(
        "wrong.json.evid",
        r#"version = 1
id = "wrong"

[schema]
json_schema = "ready.schema.json"

[verify]
run = ["./nonexistent-validator", "{output}"]
cwd = "./unavailable"
"#,
    );
    fx.write("missing.json", "{}");
    fx.write(
        "missing.json.evid",
        "version = 1\nid = \"missing\"\n[schema]\njson_schema = \"not-there.schema.json\"\n",
    );
    let p = fx.project();
    let scoped = p.validate(&["wrong".into()]).unwrap();
    assert!(
        scoped.iter().any(|d| {
            d.code == "subject-schema"
                && d.file.as_deref() == Some(std::path::Path::new("wrong.json"))
                && d.message.contains("boolean")
                && d.is_error()
        }),
        "{scoped:?}"
    );
    assert!(
        scoped.iter().any(|d| {
            d.code == "program-not-found"
                && d.pointer.as_deref() == Some("/verify")
                && d.message.contains("./nonexistent-validator")
                && !d.is_error()
        }),
        "{scoped:?}"
    );
    assert!(!scoped.iter().any(|d| d.code == "schema-file"));

    let all = p.validate(&[]).unwrap();
    assert!(
        all.iter().any(|d| {
            d.code == "schema-file"
                && d.file.as_deref() == Some(std::path::Path::new("missing.json.evid"))
                && d.pointer.as_deref() == Some("/schema/json_schema")
                && d.message.contains("not-there.schema.json")
                && d.is_error()
        }),
        "{all:?}"
    );
}

#[test]
fn validation_checks_each_json_lines_record_and_limits_diagnostics() {
    let fx = Fixture::new();
    fx.write(
        "schemas/item.json",
        r#"{"type":"object","properties":{"name":{"type":"string"}},"required":["name"]}"#,
    );
    fx.write("schemas/record.json", r#"{"$ref":"item.json"}"#);
    fx.write(
        "data/records.events.evid",
        r#"version = 1
id = "records"
format = "jsonl"

[schema]
json_schema = "../schemas/record.json"
"#,
    );
    fx.write(
        "data/records.events",
        "{\"name\":\"first\"}\n\n{\"name\":3}\n[]\n",
    );
    let p = fx.project();
    let validate = || {
        let diagnostics = p.validate(&["records".into()]).unwrap();
        assert!(
            diagnostics.iter().all(|d| {
                d.code == "subject-schema"
                    && d.is_error()
                    && d.file.as_deref() == Some(Path::new("data/records.events"))
            }),
            "{diagnostics:?}"
        );
        diagnostics
            .iter()
            .map(|d| d.message.clone())
            .collect::<Vec<_>>()
    };
    let diagnostics = validate();
    assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
    assert!(
        diagnostics[0].starts_with("line 3: /name: "),
        "{diagnostics:?}"
    );
    assert!(diagnostics[0].contains("string"), "{diagnostics:?}");
    assert!(diagnostics[1].starts_with("line 4: /: "), "{diagnostics:?}");
    assert!(diagnostics[1].contains("object"), "{diagnostics:?}");

    fx.write("data/records.events", &"{}\n".repeat(22));
    let diagnostics = validate();
    assert_eq!(diagnostics.len(), 21, "{diagnostics:?}");
    for (line, message) in diagnostics[..20].iter().enumerate() {
        assert!(
            message.starts_with(&format!("line {}: /: ", line + 1)),
            "{message}"
        );
        assert!(message.contains("name"), "{message}");
    }
    assert_eq!(diagnostics[20], "… (more errors omitted)");

    fx.write(
        "data/records.events",
        "{\"name\":\"first\"}\n\n{not json}\n",
    );
    let diagnostics = validate();
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert!(
        diagnostics[0].starts_with("line 3: invalid JSON: "),
        "{diagnostics:?}"
    );

    fx.write(
        "data/records.events",
        "{\"name\":\"first\"}\n  \n{\"name\":\"last\"}\n",
    );
    assert!(validate().is_empty());
}

#[test]
fn validation_distinguishes_schema_loading_from_subject_parsing_errors() {
    let fx = Fixture::new();
    fx.write("schema.json", r#"{"type":"object","required":["name"]}"#);
    fx.write("bad-syntax.json", "{");
    fx.write("bad-schema.json", r#"{"type":42}"#);
    for (id, file, schema, expected) in [
        ("valid", "valid.toml", "schema.json", ""),
        ("broken", "broken.toml", "schema.json", "invalid TOML:"),
        (
            "text",
            "text.txt",
            "schema.json",
            "a JSON Schema needs a json, jsonl, toml, yaml, csv, tsv, or markdown subject (this one is Text)",
        ),
        (
            "unreadable",
            "unreadable.toml",
            "schema.json",
            "cannot read ",
        ),
        (
            "bad-syntax",
            "bad-syntax.toml",
            "bad-syntax.json",
            "cannot load schema ",
        ),
        (
            "bad-schema",
            "bad-schema.toml",
            "bad-schema.json",
            "invalid schema ",
        ),
    ] {
        let contents = match file {
            "broken.toml" => "name = [\n",
            "text.txt" => "name = working\n",
            _ => "name = 'working'\n",
        };
        fx.write(file, contents);
        if id == "unreadable" {
            std::fs::write(fx.root.join(file), [0xff]).unwrap();
        }
        fx.write("bad-syntax.json", "{");
        fx.write("bad-schema.json", r#"{"type":42}"#);
        fx.write(
            &format!("{file}.evid"),
            &format!("version = 1\nid = \"{id}\"\n[schema]\njson_schema = \"{schema}\"\n"),
        );
        let diagnostics = fx.project().validate(&[id.into()]).unwrap();
        if expected.is_empty() {
            assert!(diagnostics.is_empty(), "{diagnostics:?}");
        } else {
            let [diagnostic] = diagnostics.as_slice() else {
                panic!("{id}: {diagnostics:?}");
            };
            if schema == "schema.json" {
                assert_eq!(diagnostic.code, "subject-schema", "{diagnostic:?}");
                assert_eq!(diagnostic.file.as_deref(), Some(Path::new(file)));
            } else {
                assert_eq!(diagnostic.code, "schema-definition", "{diagnostic:?}");
                assert_eq!(
                    diagnostic.file.as_deref(),
                    Some(Path::new(&format!("{file}.evid")))
                );
                assert_eq!(diagnostic.pointer.as_deref(), Some("/schema/json_schema"));
            }
            assert!(diagnostic.is_error(), "{diagnostic:?}");
            assert!(diagnostic.message.starts_with(expected), "{diagnostic:?}");
            if schema != "schema.json" {
                assert!(diagnostic.message.contains(schema), "{diagnostic:?}");
            }
        }
    }
}

#[test]
fn production_without_schema_refuses_malformed_json_without_replacing_the_snapshot() {
    let fx = Fixture::new();
    fx.write("source.txt", "{\"ready\":true}\n");
    fx.write(
        "output.json.evid",
        r#"version = 1
id = "output"

[[productions]]
name = "copy"
writes = ["subject"]
run = ["cp", "source.txt", "{output}"]
"#,
    );
    let first = fx.update(|_| {});
    assert!(!first.has_failures(), "{first:?}");
    let before = fx
        .project()
        .pair("output")
        .unwrap()
        .file
        .state()
        .content
        .unwrap();
    assert_eq!(fx.read("output.json"), "{\"ready\":true}\n");

    fx.write("source.txt", "{\"ready\":\n");
    let report = fx.update(|options| options.force = true);
    let [run] = report.runs.as_slice() else {
        panic!("{report:?}");
    };
    assert_eq!(run.status, Some(RunStatus::Failed), "{run:?}");
    assert!(
        run.message
            .as_deref()
            .unwrap()
            .starts_with("output is not well-formed: invalid JSON:"),
        "{run:?}"
    );
    assert_eq!(fx.read("output.json"), "{\"ready\":true}\n");
    let after = fx
        .project()
        .pair("output")
        .unwrap()
        .file
        .state()
        .content
        .unwrap();
    assert_eq!(after.snapshot, before.snapshot);
}

#[test]
fn concurrent_modification_is_refused() {
    let fx = Fixture::new();
    // Another `evidence` process holds the lock.
    let held = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(fx.root.join(".evidence/lock"))
        .unwrap();
    held.lock().unwrap();
    let err = fx
        .project()
        .update(&UpdateOptions {
            ..UpdateOptions::default()
        })
        .unwrap_err();
    assert!(matches!(err, evidence::Error::Locked(_)));
}

/// A production that writes the subject and claims (e.g. an AI command) runs when its inputs
/// change, and pins the claims it generated, so they never need a manual pin. Its claims are
/// replaced as a set; a hand-written claim beside them keeps its own pin.
#[test]
fn productions_regenerate_subjects_and_their_claims() {
    let fx = Fixture::new();
    fx.pipeline();
    std::fs::remove_file(fx.root.join("reports/triage.md")).unwrap();
    // The formatter uses jq to write the subject and a claim per finding.
    fx.write(
        "reports/write.sh",
        r#"jq -r '.[] | .id' "$1" > "$2"
jq '{claims: [to_entries[] | {id: ("finding." + (.key|tostring)), select: {lines: ((.key + 1)|tostring)}, evidence: [{ref: "high", select: {json_pointer: ("/" + (.key|tostring))}}]}]}' "$1" > "$3"
"#,
    );
    fx.write(
        "reports/triage.md.evid",
        r#"version = 1
id = "triage"
author = "ai:test"

[[productions]]
name = "write"
writes = ["subject", "claims"]
namespace = "finding"
inputs = ["high"]
run = ["sh", "write.sh", "{input.high}", "{output}", "{claims}"]
"#,
    );
    let run = |force: bool| {
        fx.project()
            .update(&UpdateOptions {
                force,
                ..UpdateOptions::default()
            })
            .unwrap()
    };

    let report = run(false);
    let ids: Vec<_> = report.runs.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["raw", "high", "triage"], "{:?}", report.runs);
    assert_eq!(fx.read("reports/triage.md"), "CVE-1\n");
    assert_eq!(report.runs[2].pinned, ["finding.0"]);
    assert_eq!(
        fx.health("triage"),
        Health::Ok,
        "the run pinned the claims it generated"
    );

    fx.write(
        "upstream/vulns.json",
        r#"[{"id":"CVE-8","severity":"high"},{"id":"CVE-9","severity":"high"}]"#,
    );
    let report = run(true);
    let last = report.runs.last().unwrap();
    assert_eq!(last.id, "triage");
    assert_eq!(last.pinned, ["finding.0", "finding.1"]);
    assert_eq!(
        fx.read("reports/triage.md"),
        "CVE-8\nCVE-9\n",
        "regenerated from the new evidence"
    );
    assert_eq!(fx.health("triage"), Health::Ok);
    let history = fx.project().history("triage").unwrap();
    assert_eq!(history.len(), 2);
    assert!(
        history
            .iter()
            .all(|e| e.operation == "run" && e.production.as_deref() == Some("write")),
        "{history:?}"
    );
    assert_eq!(history[1].pins.len(), 2);
}

#[test]
fn production_timeout_keeps_the_previous_snapshot_and_stops_the_command() {
    let fx = Fixture::new();
    fx.write(".evidence/config.toml", "[execution]\ntimeout = '1h'\n");
    fx.write("upstream.txt", "approved output\n");
    let definition = r#"version = 1
id = "note"

[[productions]]
name = "build"
writes = ["subject"]
run = ["cp", "upstream.txt", "{output}"]
"#;
    fx.write("note.txt.evid", definition);
    let initial = fx.update(|_| {});
    assert!(!initial.has_failures(), "{initial:?}");
    let state = || fx.project().pair("note").unwrap().file.state();
    let previous = state().content.unwrap().snapshot;
    assert_eq!(fx.read("note.txt"), "approved output\n");

    fx.write(
        "note.txt.evid",
        &fx.read("note.txt.evid").replace(
            r#"run = ["cp", "upstream.txt", "{output}"]"#,
            r#"run = ["sh", "-c", 'sleep 3; printf "late output\n" > "$1"; touch "$2"', "sh", "{output}", "{root}/completed"]
timeout = "100ms""#,
        ),
    );
    let timed_out = fx.update(|opts| opts.force = true);
    assert_eq!(timed_out.runs[0].status, Some(RunStatus::Failed));
    assert_eq!(
        timed_out.runs[0].message.as_deref(),
        Some("`sh` did not finish within 100ms")
    );
    assert_eq!(fx.read("note.txt"), "approved output\n");
    assert_eq!(state().content.unwrap().snapshot, previous);
    assert!(!fx.root.join("completed").exists());
}

#[test]
fn production_passes_context_and_stdin_and_keeps_the_last_result_when_its_locator_fails() {
    use std::os::unix::fs::PermissionsExt;

    let fx = Fixture::new();
    fx.write("payload.txt", "actual input\n");
    let render = fx.write(
        "tools/render",
        r#"#!/bin/sh
set -eu
test "$1" = "$EVIDENCE_CONTEXT"
test "$2" = "$EVIDENCE_CACHE"
test "$(pwd -P)" = "$EVIDENCE_ROOT/tools"
read -r line
jq -r --arg directory "$RUN_DIRECTORY" --arg line "$line" \
    '[.id, .production, $directory, $line] | @tsv' "$1"
"#,
    );
    std::fs::set_permissions(render, std::fs::Permissions::from_mode(0o755)).unwrap();
    let definition = r#"version = 1
id = "report"

[[productions]]
name = "render"
writes = ["subject"]
run = ["./render", "{context}", "{cache}"]
cwd = "../tools"
stdin = "../payload.txt"
stdout = true
timeout = "30s"
locator.revision = ["cat", "../payload.txt"]

[productions.env]
RUN_DIRECTORY = "{dir}"
"#;
    fx.write("reports/note.txt.evid", definition);
    let first = fx.update(|_| {});
    assert!(!first.has_failures(), "{first:?}");
    let output = format!(
        "report\trender\t{}\tactual input\n",
        fx.root.join("reports").display()
    );
    assert_eq!(fx.read("reports/note.txt"), output);
    let state = || fx.project().pair("report").unwrap().file.state();
    let adopted = state().content.unwrap().snapshot;
    assert_eq!(state().runs["render"].locator["revision"], "actual input");

    fx.write("payload.txt", "replacement input\n");
    fx.write(
        "tools/invalid-locator.sh",
        &format!("printf '%s\\n' '{}尾部' >&2\nexit 7\n", "あ".repeat(668)),
    );
    fx.write(
        "reports/note.txt.evid",
        &fx.read("reports/note.txt.evid").replace(
            r#"locator.revision = ["cat", "../payload.txt"]"#,
            r#"locator.revision = ["sh", "invalid-locator.sh"]"#,
        ),
    );
    let failure = fx.update(|opts| opts.force = true);
    assert_eq!(failure.runs[0].status, Some(RunStatus::Failed));
    assert_eq!(
        failure.runs[0].message.as_deref().unwrap(),
        format!(
            "locator `revision`: `sh` exited with code 7: {}尾部",
            "あ".repeat(664)
        )
    );
    assert_eq!(fx.read("reports/note.txt"), output);
    assert_eq!(state().content.unwrap().snapshot, adopted);
    assert_eq!(state().runs["render"].locator["revision"], "actual input");
}

/// Evidence files can describe a subject elsewhere; outside the project it works with a warning
/// and is never deleted by `remove`.
#[test]
fn declared_subjects_live_elsewhere() {
    let fx = Fixture::new();
    fx.write("upstream.json", r#"[{"id":"CVE-1"}]"#);
    fx.write(
        "catalog/raw.evid",
        "version = 1\nid = \"raw\"\nsubject = \"../data/raw.json\"\n[[productions]]\nname = \"fetch\"\nwrites = [\"subject\"]\nrun = [\"cp\", \"../upstream.json\", \"{output}\"]\n",
    );
    // A directory subject declared elsewhere: evidence files inside it are content.
    fx.write("vendor/repo/inner.json.evid", "garbage");
    fx.write(
        "catalog/repo.evid",
        "version = 1\nid = \"repo\"\nsubject = \"../vendor/repo\"\n[[primary]]\nselect = { whole = true }\n",
    );
    let p = fx.project();
    assert!(p.problems().is_empty(), "{:?}", p.problems());
    assert_eq!(p.pairs().len(), 2);

    fx.update(|_| {});
    assert_eq!(fx.read("data/raw.json"), r#"[{"id":"CVE-1"}]"#);
    let p = fx.project();
    assert_eq!(
        p.find("data/raw.json").unwrap().id,
        "raw",
        "found by subject path"
    );
    assert_eq!(
        p.find("catalog/raw.evid").unwrap().id,
        "raw",
        "and by evidence file"
    );
    std::os::unix::fs::symlink(fx.root.join("catalog"), fx.root.join("catalog-link")).unwrap();
    for (target, expected) in [
        ("catalog", &["raw", "repo"][..]),
        ("catalog-link", &["raw", "repo"][..]),
        ("data", &["raw"][..]),
        ("vendor", &["repo"][..]),
        ("vendor/repo", &["repo"][..]),
        (".", &["raw", "repo"][..]),
    ] {
        let pairs = p.select(&[target.into()]).unwrap();
        let ids: Vec<_> = pairs.iter().map(|pair| pair.id.as_str()).collect();
        assert_eq!(ids, expected, "{target}");
    }
    let selected = p
        .select(&[
            "raw".into(),
            "catalog/raw.evid".into(),
            "data/raw.json".into(),
        ])
        .unwrap();
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].id, "raw");
    let nested = "vendor/repo/inner.json.evid";
    assert!(
        matches!(p.select(&[nested.into()]), Err(evidence::Error::NotFound(target)) if target == nested)
    );
    assert_eq!(p.status(p.pair("raw").unwrap()).health, Health::Ok);

    // Two evidence files cannot describe the same subject.
    fx.write(
        "other/raw-again.evid",
        "version = 1\nid = \"again\"\nsubject = \"../data/raw.json\"\n",
    );
    let codes: Vec<_> = fx.project().problems().iter().map(|d| d.code).collect();
    assert_eq!(codes, ["duplicate-subject"]);
    std::fs::remove_file(fx.root.join("other/raw-again.evid")).unwrap();

    // Outside the project: a warning, updates still work, remove keeps the subject.
    let elsewhere = tempfile::tempdir().unwrap();
    let outside = std::fs::canonicalize(elsewhere.path())
        .unwrap()
        .join("shared/copy.json");
    fx.write(
        "catalog/shared.evid",
        &format!(
            "version = 1\nid = \"shared\"\nsubject = \"{}\"\n[[productions]]\nname = \"copy\"\nwrites = [\"subject\"]\ninputs = [\"raw\"]\nrun = [\"cp\", \"{{input.raw}}\", \"{{output}}\"]\n",
            outside.display()
        ),
    );
    let p = fx.project();
    let warnings: Vec<_> = p
        .problems()
        .iter()
        .map(|d| (d.code, d.is_error()))
        .collect();
    assert_eq!(warnings, [("subject-outside-project", false)]);
    assert!(p.pair("shared").unwrap().outside_project);
    fx.update(|_| {});
    assert_eq!(
        std::fs::read_to_string(&outside).unwrap(),
        r#"[{"id":"CVE-1"}]"#
    );
    let removed = fx.project().remove("shared", false, false).unwrap();
    assert_eq!(removed.files, ["catalog/shared.evid"]);
    assert_eq!(
        removed.kept_outside.as_deref(),
        Some(outside.display().to_string().as_str())
    );
    assert!(outside.exists(), "never deleted outside the project");
}

#[test]
fn editable_members_refresh_the_recorded_list_entry_without_running_a_production() {
    let f = Fixture::new();
    f.write(
        "catalog.json.evid",
        r#"version = 1
id = "catalog"

[members]
key = "/id"
id = "page-{member.id}"
subject = "pages/{member.id}.md"

[members.template]
title = "{member.title}"
"#,
    );
    f.write("catalog.json", r#"[{"id":"notes","title":"First title"}]"#);
    f.write("pages/notes.md", "manually maintained text\n");
    let added = f.update(|_| {});
    assert!(!added.has_failures());
    assert!(added.runs.is_empty());
    assert_eq!(added.members.len(), 1);
    assert_eq!(added.members[0].action, evidence::MemberAction::Added);
    assert_eq!(added.members[0].evid, "pages/notes.md.evid");
    let project = f.project();
    let first = project.pair("page-notes").unwrap();
    assert_eq!(first.file.title.as_deref(), Some("First title"));
    let first_entry = first.file.state().member.unwrap();
    assert_eq!(first_entry.fields["title"], "First title");

    f.write("catalog.json", r#"[{"id":"notes","title":"New title"}]"#);
    let refreshed = f.update(|_| {});
    assert!(!refreshed.has_failures());
    assert!(refreshed.runs.is_empty());
    assert!(refreshed.members.is_empty());
    let project = f.project();
    let member = project.pair("page-notes").unwrap();
    assert_eq!(member.file.title.as_deref(), Some("New title"));
    let updated = member.file.state().member.unwrap();
    assert_ne!(updated.entry, first_entry.entry);
    assert_eq!(updated.fields["title"], "New title");
    assert_eq!(f.read("pages/notes.md"), "manually maintained text\n");
}

#[test]
fn a_member_move_retries_after_its_occupied_destination_is_cleared() {
    let f = Fixture::new();
    f.write(
        "catalog.json.evid",
        r#"version = 1
id = "catalog"

[members]
key = "/id"
id = "page-{member.id}"
subject = "pages/{member.path}.md"
"#,
    );
    f.write("catalog.json", r#"[{"id":"notes","path":"old/notes"}]"#);
    f.write("pages/old/notes.md", "member text\n");
    let added = f.update(|_| {});
    assert_eq!(added.members.len(), 1);
    assert_eq!(added.members[0].action, evidence::MemberAction::Added);
    let original = f.read("pages/old/notes.md.evid");

    f.write("catalog.json", r#"[{"id":"notes","path":"new/notes"}]"#);
    f.write("pages/new/notes.md", "unrelated local text\n");
    let blocked = f.update(|_| {});
    assert_eq!(blocked.members.len(), 1);
    assert_eq!(blocked.members[0].action, evidence::MemberAction::Skipped);
    assert_eq!(blocked.members[0].evid, "pages/new/notes.md.evid");
    let message = blocked.members[0].message.as_deref().unwrap();
    assert!(message.contains("already exists"), "{message}");
    assert_eq!(f.read("pages/new/notes.md"), "unrelated local text\n");
    assert_eq!(f.read("pages/old/notes.md"), "member text\n");
    assert_eq!(f.read("pages/old/notes.md.evid"), original);

    std::fs::remove_file(f.root.join("pages/new/notes.md")).unwrap();
    let moved = f.update(|_| {});
    assert_eq!(moved.members.len(), 1);
    assert_eq!(moved.members[0].action, evidence::MemberAction::Moved);
    assert_eq!(moved.members[0].evid, "pages/new/notes.md.evid");
    assert_eq!(f.read("pages/new/notes.md"), "member text\n");
    assert_eq!(f.read("pages/new/notes.md.evid"), original);
    assert!(!f.root.join("pages/old").exists());
    let project = f.project();
    assert_eq!(
        project.pair("page-notes").unwrap().subject_rel,
        "pages/new/notes.md"
    );
}

#[test]
fn duplicate_member_paths_report_the_conflict_and_keep_other_members() {
    let f = Fixture::new();
    f.write(
        "catalog.json.evid",
        r#"version = 1
id = "catalog"

[members]
key = "/id"
id = "page-{member.id}"
subject = "pages/{member.path}.md"
"#,
    );
    f.write(
        "catalog.json",
        r#"[{"id":"a","path":"notes"},{"id":"b","path":"notes"},{"id":"c","path":"other"}]"#,
    );
    let report = f.update(|_| {});
    let added: Vec<_> = report
        .members
        .iter()
        .map(|member| member.key.as_str())
        .collect();
    assert_eq!(added, ["a", "c"]);
    assert!(
        report
            .members
            .iter()
            .all(|member| member.action == evidence::MemberAction::Added)
    );
    let project = f.project();
    assert_eq!(
        project.pair("page-a").unwrap().subject_rel,
        "pages/notes.md"
    );
    assert_eq!(
        project.pair("page-c").unwrap().subject_rel,
        "pages/other.md"
    );
    assert!(project.pair("page-b").is_none());
    assert!(
        project.problems().iter().any(|diagnostic| {
            diagnostic
                .message
                .contains("pages/notes.md.evid is already used by another entry")
        }),
        "{:?}",
        project.problems()
    );
}

/// A list source whose entries become member pairs: created, re-run when their entry changes,
/// moved when their path changes, reported (or deleted) when they leave the list.
#[test]
fn members_follow_their_list() {
    use evidence::MemberAction;
    let fx = Fixture::new();
    let list = |entries: &str| fx.write("upstream/list.json", entries);
    list(
        r#"[{"id":1,"path":"a","title":"A","v":1},{"id":2,"path":"x/b","title":"B","v":1},{"id":9,"path":"../../escape","title":"E"}]"#,
    );
    fx.write("upstream/1.md", "one\n");
    fx.write("upstream/2.md", "two\n");
    fx.write("upstream/3.md", "three\n");
    fx.write(
        "docs/pages.json.evid",
        r#"version = 1
id = "space"

[[productions]]
name = "fetch"
writes = ["subject"]
run = ["cp", "../upstream/list.json", "{output}"]

[members]
key = "/id"
id = "page-{member.id}"
subject = "pages/{member.path}.md"

[members.template]
title = "{member.title}"
tags = ["page"]

[[members.template.productions]]
name = "fetch"
writes = ["subject"]
run = ["cp", "{root}/upstream/{member.id}.md", "{output}"]
"#,
    );

    // First update: the list is fetched, members are created and fetched in the same run.
    let report = fx.update(|_| {});
    let actions: Vec<_> = report
        .members
        .iter()
        .map(|m| (m.key.as_str(), m.action))
        .collect();
    assert_eq!(
        actions,
        [("1", MemberAction::Added), ("2", MemberAction::Added)],
        "{report:#?}"
    );
    let ran: Vec<_> = report.runs.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ran, ["space", "page-1", "page-2"]);
    assert_eq!(fx.read("docs/pages/x/b.md"), "two\n");
    assert!(
        fx.read("docs/pages/a.md.evid")
            .contains("member_of = \"space\"")
    );
    let p = fx.project();
    // An entry whose path would leave the list's directory tree is not used.
    let problems: Vec<_> = p
        .problems()
        .iter()
        .map(|d| (d.code, d.message.as_str()))
        .collect();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].0, "member-list");
    assert!(problems[0].1.contains("entry `9`"), "{problems:?}");
    let page = p.pair("page-1").unwrap();
    assert_eq!(page.file.title.as_deref(), Some("A"));
    assert_eq!(page.membership.as_ref().unwrap().parent, "space");
    assert!(p.statuses().iter().all(|s| s.health == Health::Ok));
    assert!(p.dependents("space").iter().any(|d| d.id == "page-2"));
    assert!(fx.update(|_| {}).runs.is_empty(), "nothing is due");

    // Overrides in a member file win over the template.
    let evid = fx.read("docs/pages/a.md.evid");
    fx.write(
        "docs/pages/a.md.evid",
        &evid.replace("member = \"1\"\n", "member = \"1\"\ntitle = \"Custom\"\n"),
    );
    let p = fx.project();
    assert_eq!(
        p.pair("page-1").unwrap().file.title.as_deref(),
        Some("Custom")
    );

    // Entry 1 changes, entry 2 moves, entry 3 is new; updating the list alone carries the
    // change to exactly those members.
    list(
        r#"[{"id":1,"path":"a","title":"A","v":2},{"id":2,"path":"y/b","title":"B","v":1},{"id":3,"path":"c","title":"C"}]"#,
    );
    fx.write("upstream/1.md", "one, revised\n");
    let report = fx.update(|o| o.targets = vec!["space".into()]);
    let actions: Vec<_> = report
        .members
        .iter()
        .map(|m| (m.key.as_str(), m.action))
        .collect();
    assert_eq!(
        actions,
        [("2", MemberAction::Moved), ("3", MemberAction::Added)]
    );
    let mut ran: Vec<_> = report.runs.iter().map(|r| r.id.as_str()).collect();
    ran.sort_unstable();
    assert_eq!(ran, ["page-1", "page-2", "page-3", "space"]);
    assert_eq!(fx.read("docs/pages/a.md"), "one, revised\n");
    assert_eq!(fx.read("docs/pages/y/b.md"), "two\n");
    assert!(
        !fx.root.join("docs/pages/x").exists(),
        "emptied directory removed"
    );
    let p = fx.project();
    assert_eq!(
        p.history("page-2").unwrap().len(),
        2,
        "history follows the move"
    );
    assert!(p.statuses().iter().all(|s| s.health == Health::Ok));

    // A report backed by page 2.
    fx.write("report.md", "# R\n\nPage two says two.\n");
    fx.write(
        "report.md.evid",
        "version = 1\nid = \"report\"\n[[claims]]\nid = \"two\"\nselect = { lines = \"3\" }\nevidence = [\"page-2\"]\n",
    );

    // Entries leave the list: kept and reported by default.
    list(r#"[{"id":1,"path":"a","title":"A","v":2}]"#);
    let report = fx.update(|o| o.targets = vec!["space".into()]);
    assert!(report.members.is_empty());
    assert_eq!(fx.health("page-3"), Health::Stale);
    let p = fx.project();
    let reasons = &p.status(p.pair("page-3").unwrap()).reasons;
    assert_eq!(reasons[0].code, "member-removed");
    assert!(fx.root.join("docs/pages/c.md").exists());
    assert!(
        fx.update(|o| o.force = true)
            .runs
            .iter()
            .all(|r| r.id != "page-3")
    );
    // Removing a listed member is refused: the next update would bring it back.
    assert!(fx.project().remove("page-1", false, false).is_err());

    // With on_removed = "delete", unlisted members go, unless something depends on them.
    let parent = fx.read("docs/pages.json.evid");
    fx.write(
        "docs/pages.json.evid",
        &parent.replace(
            "[members.template]",
            "on_removed = \"delete\"\n\n[members.template]",
        ),
    );
    let report = fx.update(|_| {});
    let actions: Vec<_> = report
        .members
        .iter()
        .map(|m| (m.key.as_str(), m.action))
        .collect();
    assert_eq!(
        actions,
        [("3", MemberAction::Removed), ("2", MemberAction::Kept)]
    );
    assert!(!fx.root.join("docs/pages/c.md.evid").exists());
    assert!(!fx.root.join("docs/pages/c.md").exists());

    // Removing the parent removes its members; refused while the report depends on one.
    assert!(fx.project().remove("space", false, false).is_err());
    let removed = fx.project().remove("space", false, true).unwrap();
    assert_eq!(removed.orphaned, ["report"]);
    assert!(removed.files.contains(&"docs/pages/a.md.evid".to_owned()));
    assert!(!fx.root.join("docs/pages/y/b.md.evid").exists());
    assert_eq!(fx.project().pairs().len(), 1);
}

#[test]
fn public_storage_follows_cycles_and_shared_dependencies() {
    let fx = Fixture::new();
    let document = |id: &str, protection: &str, sources: &[&str]| {
        fx.write(&format!("{id}.txt"), "Statement.\n");
        fx.write(
            &format!("{id}.txt.evid"),
            &format!(
                "version = 1\nid = {id:?}\n{protection}\n[[claims]]\nid = 'fact'\nselect = {{ whole = true }}\nevidence = {sources:?}\n"
            ),
        );
    };
    document("a", "[storage]\nencryption = false", &["b"]);
    document("b", "", &["a"]);
    let project = fx.project();
    assert_eq!(
        project.public_subjects(),
        std::collections::HashSet::from(["a", "b"])
    );

    for level in 0..16 {
        let parents = if level == 0 {
            ["b".into(), "a".into()]
        } else {
            [
                format!("left-{}", level - 1),
                format!("right-{}", level - 1),
            ]
        };
        for side in ["left", "right"] {
            document(&format!("{side}-{level}"), "", &[&parents[0], &parents[1]]);
        }
    }
    assert_eq!(fx.project().public_subjects().len(), 34);
    document("b", "[storage]\nencryption = true", &["a"]);
    assert!(fx.project().public_subjects().is_empty());
}

#[test]
fn command_markers_follow_the_source_and_record_the_parser_input() {
    let fx = Fixture::new();
    let source = "impl Parser {\n    fn parse(&self) {}\n}\n";
    let parser = r#"LC_ALL=C awk '
        /fn parse/ {
            printf "[[\"Parser::parse\",%d,%d]]\n", offset, offset + length($0)
        }
        { offset += length($0) + 1 }
    ' "$1"
"#;
    fx.write("parser.rs", source);
    fx.write("parser.rs.evid", "version = 1\nid = 'source'\n");
    fx.write("ranges.sh", parser);
    fx.write("ranges.sh.evid", "version = 1\nid = 'parser'\n");
    fx.write(
        "parser.marked.evid",
        r#"version = 1
id = "marked"
format = "text"

[[productions]]
name = "mark"
writes = ["subject"]
inputs = ["source", "parser"]
marker_input = "source"
run = ["sh", "{input.parser}", "{input.source}"]
stdout = true
"#,
    );
    fx.write("review.txt", "The parser exposes a parse method.");
    fx.write(
        "review.txt.evid",
        r#"version = 1
id = "review"

[[claims]]
id = "method"
select = { whole = true }
evidence = [{ ref = "marked", select = { command_marker = "Parser::parse" } }]
"#,
    );

    let extract = |doc: &str| {
        evidence::format::Selector::CommandMarker("Parser::parse".into())
            .extract(doc)
            .unwrap()
            .to_owned()
    };
    assert_eq!(fx.update(|_| {}).runs[0].status, Some(RunStatus::Changed));
    let first = fx.read("parser.marked");
    assert!(first.starts_with(source));
    assert_eq!(extract(&first), "    fn parse(&self) {}");
    assert_eq!(fx.read("parser.rs"), source);

    let project = fx.project();
    let history = project.history("marked").unwrap();
    assert_eq!(history[0].production.as_deref(), Some("mark"));
    assert!(history[0].inputs.contains_key("parser"));
    assert!(history[0].inputs.contains_key("source"));
    let revision = history[0].snapshot.as_ref().unwrap();
    fx.write("fixed.txt", "The first version exposes a parse method.");
    fx.write(
        "fixed.txt.evid",
        &format!(
            r#"version = 1
id = "fixed"

[[claims]]
id = "method"
select = {{ whole = true }}
evidence = [{{ ref = "marked", revision = "{revision}", select = {{ command_marker = "Parser::parse" }} }}]
"#,
        ),
    );
    fx.pin(&["review", "fixed"]);
    let claim_health = || {
        let project = fx.project();
        project.status(project.pair("review").unwrap()).claims[0].health
    };
    assert_eq!(claim_health(), ClaimHealth::Matched);

    let moved = format!("// moved down\n{source}");
    fx.write("parser.rs", &moved);
    assert_eq!(fx.update(|_| {}).runs[0].status, Some(RunStatus::Changed));
    assert_eq!(claim_health(), ClaimHealth::Matched);
    assert_eq!(extract(&fx.read("parser.marked")), extract(&first));

    fx.write(
        "parser.rs",
        &moved.replace("&self) {}", "&self) { work(); }"),
    );
    assert_eq!(claim_health(), ClaimHealth::Matched);
    assert_eq!(fx.update(|_| {}).runs[0].status, Some(RunStatus::Changed));
    assert_eq!(claim_health(), ClaimHealth::Stale);
    let adopted = fx.read("parser.marked");
    assert!(extract(&adopted).contains("work();"));

    fx.write("ranges.sh", "printf '[[\"Parser::parse\",0,99999]]'");
    assert_eq!(fx.update(|_| {}).runs[0].status, Some(RunStatus::Failed));
    assert_eq!(fx.read("parser.marked"), adopted);
    assert_eq!(claim_health(), ClaimHealth::Stale);

    fx.write("ranges.sh", "printf '[]'");
    assert_eq!(fx.update(|_| {}).runs[0].status, Some(RunStatus::Changed));
    assert_eq!(claim_health(), ClaimHealth::Broken);
    let project = fx.project();
    assert_eq!(
        project.status(project.pair("fixed").unwrap()).claims[0].health,
        ClaimHealth::Matched
    );
}

#[test]
fn structured_selectors_track_current_values_and_preserve_fixed_citations() {
    let fx = Fixture::new();
    let original = "先頭: source\nlimits: {max: 7, min: 2}\nother: original\n";
    fx.write("sources/policy.yaml", original);
    fx.write(
        "sources.evid",
        "version = 1\nid = 'sources'\nsubject = 'sources'\n",
    );
    fx.write("report.tsv", "id\tpoint\tother\n1\t7\tkeep\n");
    let claim = r#"
[[claims]]
id = "limit"
select = { tsv = "cell=2,2" }
evidence = [{ ref = "sources", path = "policy.yaml", select = { yaml_pointer = "/limits" } }]
"#;
    fx.write(
        "report.tsv.evid",
        &format!("version = 1\nid = 'report'\n{claim}"),
    );
    fx.write(
        "copy.yaml.evid",
        r#"version = 1
id = "copy"

[[productions]]
name = "copy"
writes = ["subject"]
inputs = [{ ref = "sources", path = "policy.yaml", select = { yaml_pointer = "/limits" } }]
run = ["cp", "{input.sources}", "{output}"]
"#,
    );

    assert_eq!(fx.update(|_| {}).runs[0].status, Some(RunStatus::Changed));
    assert_eq!(fx.read("copy.yaml"), original);
    let revision = fx.project().history("copy").unwrap()[0].inputs["sources"].clone();
    fx.write("fixed.tsv", "id\tpoint\n1\t7\n");
    fx.write(
        "fixed.tsv.evid",
        &format!(
            "version = 1\nid = 'fixed'\n{}",
            claim.replace(
                "path = \"policy.yaml\"",
                &format!("path = \"policy.yaml\", revision = \"{revision}\"")
            ),
        ),
    );
    fx.pin(&["report", "fixed"]);
    let claim_status = |id| {
        let project = fx.project();
        project.status(project.pair(id).unwrap()).claims.remove(0)
    };
    assert_eq!(claim_status("report").lines, Some((2, 2)));
    assert_eq!(claim_status("report").health, ClaimHealth::Matched);

    fx.write(
        "sources/policy.yaml",
        "other: changed\nlimits:\n  min: 2\n  max: 7\n",
    );
    fx.write("report.tsv", "id\tpoint\tother\n1\t\"7\"\tchanged\n");
    assert_eq!(claim_status("report").health, ClaimHealth::Matched);
    assert!(fx.update(|_| {}).runs.is_empty());
    assert_eq!(fx.read("copy.yaml"), original);

    let changed = "limits: {max: 8, min: 2}\n";
    fx.write("sources/policy.yaml", changed);
    assert_eq!(claim_status("report").health, ClaimHealth::Stale);
    assert_eq!(fx.update(|_| {}).runs[0].status, Some(RunStatus::Changed));
    assert_eq!(fx.read("copy.yaml"), changed);

    fx.write("sources/policy.yaml", "renamed: {max: 8, min: 2}\n");
    assert_eq!(claim_status("report").health, ClaimHealth::Broken);
    assert_eq!(claim_status("fixed").health, ClaimHealth::Matched);
}

#[test]
fn yaml_schema_checks_the_candidate_as_json_compatible_data() {
    let fx = Fixture::new();
    fx.write("input.template", "limits:\n  max: 7\n");
    fx.write(
        "input.template.evid",
        "version = 1\nid = 'input'\nformat = 'text'\n",
    );
    fx.write(
        "schema.json",
        r#"{"type":"object","required":["limits"],"properties":{"limits":{"type":"object","required":["max"],"properties":{"max":{"type":"integer"}}}}}"#,
    );
    fx.write(
        "policy.yml.evid",
        r#"version = 1
id = "policy"

[[productions]]
name = "write"
writes = ["subject"]
inputs = ["input"]
run = ["cp", "{input.input}", "{output}"]

[schema]
json_schema = "schema.json"
"#,
    );
    assert_eq!(fx.update(|_| {}).runs[0].status, Some(RunStatus::Changed));
    fx.write("input.template", "limits:\n  max: 'wrong'\n");
    assert_eq!(fx.update(|_| {}).runs[0].status, Some(RunStatus::Failed));
    assert_eq!(fx.read("policy.yml"), "limits:\n  max: 7\n");
}

#[test]
fn status_reads_fresh_citations_on_each_inspection() {
    let fx = Fixture::new();
    fx.write("source.txt", "old\n");
    fx.write("source.txt.evid", "version = 1\nid = 'source'\n");
    for id in ["first", "second"] {
        fx.write(&format!("{id}.txt"), "report\n");
        fx.write(
            &format!("{id}.txt.evid"),
            &format!(
                "version = 1\nid = '{id}'\n[[claims]]\nid = 'statement'\n\
                 select = {{ whole = true }}\nevidence = ['source']\n"
            ),
        );
    }
    let mut project = fx.project();
    assert!(
        project
            .pin(&PinOptions {
                targets: vec!["first".into(), "second".into()],
                ..PinOptions::default()
            })
            .unwrap()
            .recorded
    );
    let before = project.statuses();
    assert_eq!(before[0].claims[0].health, ClaimHealth::Matched);
    assert_eq!(before[1].claims[0].health, ClaimHealth::Matched);

    fx.write("source.txt", "new\n");
    let after = project.statuses();
    assert_ne!(before[2].snapshot, after[2].snapshot);
    for report in &after[..2] {
        assert_eq!(report.claims[0].health, ClaimHealth::Stale);
        assert_eq!(report.claims[0].references[0].snapshot, after[2].snapshot);
    }
}

#[test]
fn inline_schema_rejects_generated_output_and_rechecks_when_definition_changes() {
    let fx = Fixture::new();
    let definition = |minimum| {
        format!(
            r##"version = 1
id = "data"

[schema.json_schema]
type = "object"
required = ["count"]

[schema.json_schema.properties.count]
"$ref" = "#/$defs/count"

[schema.json_schema."$defs".count]
type = "integer"
minimum = {minimum}

[[productions]]
name = "fetch"
writes = ["subject"]
run = ["cp", "source.txt", "{{output}}"]
"##,
        )
    };
    fx.write("data.json.evid", &definition(0));
    fx.write("source.txt", r#"{"count":1}"#);
    assert!(!fx.update(|_| {}).has_failures());

    fx.write("source.txt", r#"{"count":"pending"}"#);
    let failed = fx.update(|opts| opts.targets.push("data".into()));
    assert!(failed.has_failures(), "{failed:?}");
    assert!(
        failed.runs[0]
            .message
            .as_deref()
            .unwrap()
            .contains("/count")
    );
    assert_eq!(fx.read("data.json"), r#"{"count":1}"#);

    fx.write("data.json.evid", &definition(2));
    fx.write("source.txt", r#"{"count":2}"#);
    let fixed = fx.update(|_| {});
    assert!(!fixed.has_failures(), "{fixed:?}");
    assert_eq!(fixed.runs[0].reasons[0].code, "production-changed");
    assert!(fixed.schema_issues.is_empty());
    assert_eq!(fx.read("data.json"), r#"{"count":2}"#);
}

#[test]
fn changes_to_referenced_schema_files_make_productions_stale() {
    let fx = Fixture::new();
    fx.write("schema details/main.json", r#"{"$ref":"limits.json"}"#);
    fx.write("schema details/limits.json", r#"{"minimum":1}"#);
    fx.write(
        "data.json.evid",
        r#"version = 1
id = "data"
[schema]
json_schema = "schema details/main.json"

[[productions]]
name = "fetch"
writes = ["subject"]
run = ["cat", "source.txt"]
stdout = true
"#,
    );
    fx.write("source.txt", "1");
    let first = fx.update(|_| {});
    assert!(!first.has_failures(), "{first:?}");
    assert!(fx.update(|_| {}).runs.is_empty());
    fx.write("schema details/limits.json", r#"{"minimum":2}"#);
    let failed = fx.update(|_| {});
    assert!(failed.has_failures(), "{failed:?}");
    assert_eq!(failed.runs[0].reasons[0].code, "production-changed");
    assert_eq!(failed.schema_issues[0].id, "data");
    assert_eq!(fx.read("data.json"), "1");
}

#[test]
fn editable_markdown_schema_blocks_pins_and_use_as_a_current_input() {
    let fx = Fixture::new();
    fx.write("source.txt", "recorded fact");
    fx.write("source.txt.evid", "version = 1\nid = 'source'\n");
    fx.write(
        "notes.md.evid",
        r####"version = 1
id = "notes"
[schema.json_schema]
const = ["# Notes", "## Summary", "### Details"]
[[claims]]
id = "summary"
select = { heading = "## Summary" }
evidence = ["source"]
"####,
    );
    let valid = "# Notes\n\n## Summary\n\n```\n## Ignored\n```\n\n### *Details*\n";
    fx.write("notes.md", valid);
    fx.write(
        "copy.txt.evid",
        r#"version = 1
id = "copy"
[[productions]]
name = "copy"
writes = ["subject"]
inputs = ["notes"]
run = ["cp", "{input.notes}", "{output}"]
"#,
    );
    fx.pin(&["notes"]);
    assert!(!fx.update(|_| {}).has_failures());

    let invalid = "# Notes\n\n## Summary\n\n## Details\n";
    fx.write("notes.md", invalid);
    let report = fx.update(|_| {});
    assert_eq!(report.schema_issues[0].id, "notes");
    assert_eq!(
        report.schema_issues[0].diagnostics[0].code,
        "subject-schema"
    );
    assert!(
        report.runs[0]
            .message
            .as_deref()
            .unwrap()
            .contains("input `notes`")
    );
    let pin = fx
        .project()
        .pin(&PinOptions {
            targets: vec!["notes".into()],
            ..PinOptions::default()
        })
        .unwrap();
    assert!(pin.has_failures() && !pin.recorded, "{pin:?}");
    assert_eq!(fx.read("notes.md"), invalid);
    assert_eq!(fx.read("copy.txt"), valid);
}

#[test]
fn delimited_schemas_check_headers_and_typed_cells_even_with_quoted_fields() {
    let fx = Fixture::new();
    for (extension, separator) in [("csv", ','), ("tsv", '\t')] {
        let file = format!("data.{extension}");
        fx.write(
            &format!("{file}.evid"),
            &format!(
                r#"version = 1
id = "{extension}"
[schema.column_types]
count = "integer"

[schema.json_schema.properties.columns]
const = ["sku", "count", "note"]

[schema.json_schema.properties.rows]
minItems = 1

[schema.json_schema.properties.rows.items.properties.sku]
const = "001"

[schema.json_schema.properties.rows.items.properties.count]
minimum = 1
"#,
            ),
        );
        let header = format!("sku{separator}count{separator}note\r\n");
        let validate = || fx.project().validate(&[extension.into()]).unwrap();
        fx.write(
            &file,
            &format!("{header}001{separator}1{separator}\"a{separator}b\nc\"\r\n"),
        );
        assert!(validate().is_empty());
        fx.write(&file, &format!("{header}001{separator}0{separator}ok\n"));
        let diagnostics = validate();
        assert!(
            diagnostics[0].message.starts_with("/rows/0/count:"),
            "{diagnostics:?}"
        );
        fx.write(&file, &format!("{header}001{separator}none{separator}ok\n"));
        assert!(
            validate()[0]
                .message
                .contains("data row 1, column \"count\"")
        );
        fx.write(
            &file,
            &format!("{header}001{separator}1{separator}\"unterminated\n"),
        );
        assert!(validate()[0].message.contains("unterminated quoted field"));
        fx.write(&file, &format!("sku{separator}count{separator}sku\n"));
        assert!(validate()[0].message.contains("nonempty and unique"));
    }
}
