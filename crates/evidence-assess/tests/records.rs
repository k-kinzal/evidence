//! `.asse` v1 schema validation, TOML round-trip, storage-independent identity, snapshot
//! retention without Ledger history pollution, and external re-examination (追試) proof.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use evidence::Extension as _;
use evidence::format::ObjectId;
use evidence_assess::{
    ASSE_SCHEMA_URL, Assess, AssessReport, AssessRequest, AssessmentFile, BroadFinding,
    CitedFragment, CoverageAssessment, DecisionAssessment, DecisionLabel, DecisionProbabilities,
    DecisionSet, DecisionStatus, EvaluatedEvidence, Provider, asse_schema,
};
use serde_json::{Value, json};
use tiny_http::{Header, Method, Response, Server};

mod support;
use support::Fixture;

fn validate_against_published_schema(toml_text: &str) {
    let parsed_toml: toml::Value = toml::from_str(toml_text).unwrap();
    let instance = serde_json::to_value(parsed_toml).unwrap();
    let schema = asse_schema();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let errors: Vec<String> = validator
        .iter_errors(&instance)
        .map(|e| format!("{}: {e}", e.instance_path()))
        .collect();
    assert!(errors.is_empty(), "schema errors: {errors:?}\n{toml_text}");
}

fn plain_snapshot(root: &Path, body: &[u8]) -> PathBuf {
    let hex = ObjectId::of(body).to_hex();
    root.join(".evidence/objects/blob")
        .join(&hex[..2])
        .join(&hex[2..])
}

fn write_plain_snapshot(root: &Path, bytes: &[u8]) -> ObjectId {
    let path = plain_snapshot(root, bytes);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
    ObjectId::of(bytes)
}

fn mock_server(
    calls: usize,
    respond: impl Fn(&Value) -> Value + Send + 'static,
) -> (String, JoinHandle<Vec<Value>>) {
    let server = Server::http("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}/decision", server.server_addr());
    let handle =
        thread::spawn(move || {
            (0..calls)
                .map(|_| {
                    let mut req = server
                        .recv_timeout(Duration::from_secs(10))
                        .unwrap()
                        .expect("request");
                    assert_eq!(req.method(), &Method::Post);
                    let body: Value = serde_json::from_reader(req.as_reader()).unwrap();
                    let out = respond(&body);
                    req.respond(Response::from_string(out.to_string()).with_header(
                        Header::from_bytes("Content-Type", "application/json").unwrap(),
                    ))
                    .unwrap();
                    body
                })
                .collect()
        });
    (endpoint, handle)
}

#[test]
fn asse_v1_toml_round_trips_and_validates_against_asse_schema() {
    let snap = ObjectId::of(b"subject-bytes");
    let def = ObjectId::of(b"evid-definition");
    let entry_def = ObjectId::of(b"entry-def");
    let stmt_frag = ObjectId::of(b"statement-text");
    let cite_snap = ObjectId::of(b"cited-source");
    let cite_frag = ObjectId::of(b"cited-excerpt");
    let ts: jiff::Timestamp = "2026-12-07T00:00:00Z".parse().unwrap();

    // Single `[decision]` form with defaults omitted.
    let single = AssessmentFile {
        schema_url: ASSE_SCHEMA_URL.into(),
        subject: None,
        snapshot: snap,
        definition: def,
        coverage: Some(CoverageAssessment {
            broad_share: 0.5,
            broad_min_lines: 40,
            matched: 4,
            suspect: 0,
            stale: 0,
            broken: 0,
            uncovered: 2,
            narrow_matched: 4,
            uncovered_lines: vec!["1-2".into()],
            broad: vec![BroadFinding {
                id: Some("alice".into()),
                at: Some("heading:## Alice".parse().unwrap()),
                from: Some(
                    format!("./scores.csv@{cite_snap}#lines:1-60")
                        .parse()
                        .unwrap(),
                ),
                lines: "1-60".into(),
                selected: 60,
                total: 60,
            }],
        }),
        decision: DecisionSet(vec![DecisionAssessment {
            kind: "citation-correctness".into(),
            provider: Provider::Jev,
            model: "jev-1.14.0".into(),
            timestamp: ts,
            questions_per_request: None,
            evidence: vec![
                EvaluatedEvidence {
                    id: Some("total".into()),
                    at: Some("heading:## Total".parse().unwrap()),
                    definition: entry_def,
                    fragment: stmt_frag,
                    status: DecisionStatus::Assessed,
                    label: Some(DecisionLabel::Supported),
                    confidence: Some(0.92),
                    probabilities: Some(DecisionProbabilities {
                        supported: 0.94,
                        partial: 0.03,
                        insufficient: 0.02,
                        contradicted: 0.01,
                    }),
                    from: vec![CitedFragment {
                        reference: format!("./total.txt@{cite_snap}").parse().unwrap(),
                        fragment: cite_frag,
                    }],
                },
                EvaluatedEvidence {
                    id: Some("alice".into()),
                    at: Some("heading:## Alice".parse().unwrap()),
                    definition: entry_def,
                    fragment: stmt_frag,
                    status: DecisionStatus::Refused,
                    label: None,
                    confidence: None,
                    probabilities: None,
                    from: vec![CitedFragment {
                        reference: format!("./scores.csv@{cite_snap}#lines:3").parse().unwrap(),
                        fragment: cite_frag,
                    }],
                },
            ],
        }]),
    };

    let toml_text = single.to_toml().unwrap();
    assert!(toml_text.contains("[decision]\n"), "{toml_text}");
    assert!(!toml_text.contains("broad_share"), "{toml_text}");
    assert!(!toml_text.contains("stale ="), "{toml_text}");
    validate_against_published_schema(&toml_text);
    assert_eq!(AssessmentFile::parse(&toml_text).unwrap(), single);

    // Multiple `[[decision]]` cross-evaluations also round-trip and satisfy the schema.
    let mut multi = single.clone();
    multi.subject = Some("../summary.md".into());
    multi.decision.0.push(DecisionAssessment {
        kind: "citation-correctness".into(),
        provider: Provider::Gemini,
        model: "gemini-decision-1".into(),
        timestamp: ts,
        questions_per_request: Some(4),
        evidence: single.decision.0[0].evidence.clone(),
    });
    let multi_toml = multi.to_toml().unwrap();
    assert!(multi_toml.contains("[[decision]]\n"), "{multi_toml}");
    validate_against_published_schema(&multi_toml);
    assert_eq!(AssessmentFile::parse(&multi_toml).unwrap(), multi);
}

#[test]
fn asse_parser_rejects_broken_invariants_and_unfixed_references() {
    let snap = ObjectId::of(b"s");
    let def = ObjectId::of(b"d");
    let frag = ObjectId::of(b"f");
    let valid = format!(
        r#""$schema" = "{ASSE_SCHEMA_URL}"
snapshot = "{snap}"
definition = "{def}"

[decision]
kind = "citation-correctness"
provider = "jev"
model = "jev-1.14.0"
timestamp = "2026-12-07T00:00:00Z"

[[decision.evidence]]
id = "c1"
definition = "{def}"
fragment = "{frag}"
status = "assessed"
label = "supported"
probabilities = {{ supported = 0.9, partial = 0.05, insufficient = 0.03, contradicted = 0.02 }}
from = [{{ ref = "src.txt@{snap}", fragment = "{frag}" }}]
"#
    );
    assert!(AssessmentFile::parse(&valid).is_ok());

    // Unfixed `from` reference (missing `@sha256:...`) is rejected.
    let unfixed = valid.replace(&format!("src.txt@{snap}"), "src.txt");
    assert!(AssessmentFile::parse(&unfixed).is_err());

    // Wrong `$schema` is rejected.
    let bad_schema = valid.replace(ASSE_SCHEMA_URL, "https://example.com/other.json");
    assert!(AssessmentFile::parse(&bad_schema).is_err());

    // Unknown field is rejected.
    let extra = format!("extra = 1\n{valid}");
    assert!(AssessmentFile::parse(&extra).is_err());

    // `status = "refused"` with `label` set is rejected.
    let bad_refused = valid.replace("status = \"assessed\"", "status = \"refused\"");
    assert!(AssessmentFile::parse(&bad_refused).is_err());
}

#[test]
fn recorded_asse_enables_external_reexamination_after_edits_and_gc_without_polluting_ledger_history()
 {
    let fx = Fixture::new();
    fx.write(".evidence/config.toml", "[store]\nencryption = false\n");
    let old_notes = "# Manual\n\nUse the north door.\n";
    fx.write("manual/notes.md", old_notes);
    fx.write(
        "manual.evid",
        "\"$schema\" = 'https://evidence-cli.github.io/schemas/v1/evid.schema.json'\nid = 'manual'\nformat = 'directory'\nvisibility = 'public'\n",
    );
    let report_body =
        "# Header\n\nIntro without citation.\n\n## Directions\n\nUse the north door.\n";
    fx.write("report.md", report_body);
    fx.write(
        "report.md.evid",
        r#""$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "report"
visibility = "public"

[[evidence]]
id = "directions"
at = "heading:## Directions"
from = ["manual:notes.md#lines:3"]
"#,
    );

    // Pin initial versions and record the exact history length before `verify --record`.
    let before_log_len = {
        let mut p = fx.project();
        p.pin(&evidence::PinOptions {
            targets: vec!["manual".into(), "report".into()],
            ..Default::default()
        })
        .unwrap();
        p.version_log("report", None, false).unwrap().len()
    };

    let (endpoint, captured_requests) = mock_server(1, |_| {
        json!({
            "answers": {
                "q0": {
                    "type": "choice",
                    "choice": "supported",
                    "confidence": 0.95,
                    "probabilities": {
                        "supported": 0.96,
                        "partial": 0.02,
                        "insufficient": 0.01,
                        "contradicted": 0.01
                    }
                }
            }
        })
    });

    let assess = Assess {
        provider: Some(Provider::SystemOne),
        endpoint: Some(endpoint),
        model: Some("verifier-1".into()),
        ..Assess::default()
    };
    let report = assess
        .call(
            &fx.root,
            AssessRequest::Verify {
                targets: vec!["report".into()],
                record: true,
                output: None,
                no_coverage: false,
                no_decision: false,
                min_coverage: None,
                narrow_min: None,
                disallow_broad: false,
                questions_per_request: None,
            },
        )
        .unwrap();
    let AssessReport::Verify { passed, knowledge } = report else {
        panic!("expected Verify report");
    };
    assert!(passed);
    assert_eq!(knowledge.len(), 1);
    let original_requests = captured_requests.join().unwrap();
    assert_eq!(original_requests.len(), 1);

    let asse_path = fx.root.join("report.md.asse");
    assert!(asse_path.is_file());
    let asse_raw = std::fs::read_to_string(&asse_path).unwrap();
    validate_against_published_schema(&asse_raw);
    // `.asse` must NOT embed raw prose or endpoints.
    assert!(!asse_raw.contains("Use the north door."));
    assert!(!asse_raw.contains("127.0.0.1"));

    // Ledger history of `report` was NOT polluted with a fake `Define` commit!
    {
        let p = fx.project();
        assert_eq!(
            p.version_log("report", None, false).unwrap().len(),
            before_log_len
        );
    }

    // Overwrite both working tree files, re-pin `report` and `manual` to new content, and prune
    // unreferenced objects (`drop_history = true`).
    let unused = b"orphan draft\n";
    write_plain_snapshot(&fx.root, unused);
    fx.write("manual/notes.md", "# Manual\n\nUse the south door.\n");
    fx.write(
        "report.md",
        "# Header\n\n## Directions\n\nUse the south door.\n",
    );
    let mut project = fx.project();
    project
        .pin(&evidence::PinOptions {
            targets: vec!["manual".into(), "report".into()],
            ..Default::default()
        })
        .unwrap();
    let pruned = project.prune_store(true).unwrap();
    assert!(pruned.removed >= 1);
    assert!(!plain_snapshot(&fx.root, unused).exists());

    // External re-examination (追試): Using ONLY `report.md.asse` + the retained snapshots in
    // `project`, verify exact fragment hashes and reconstruct the exact Decision payload!
    let asse = AssessmentFile::read(&asse_path).unwrap().unwrap();
    let cov = asse.coverage.as_ref().unwrap();
    assert_eq!(cov.matched, 2);
    assert_eq!(cov.uncovered, 2);
    assert_eq!(cov.uncovered_lines, vec!["1-4"]);

    let inspect = project.inspect();
    let evaluated_subject = inspect
        .subject(
            "report",
            evidence::format::RefVersion::Revision(asse.snapshot),
        )
        .unwrap();
    let subject_text = evaluated_subject.text(None).unwrap();
    assert_eq!(subject_text, report_body);

    let dec = &asse.decision.as_slice()[0];
    assert_eq!(dec.provider, Provider::SystemOne);
    assert_eq!(dec.model, "verifier-1");
    let entry = &dec.evidence[0];
    let extracted_stmt = entry.at.as_ref().unwrap().extract(&subject_text).unwrap();
    assert_eq!(ObjectId::of(extracted_stmt.as_bytes()), entry.fragment);

    let ground = &entry.from[0];
    let cited_rev = ground.reference.revision().unwrap();
    let evaluated_cited = inspect
        .subject(
            ground.reference.target(),
            evidence::format::RefVersion::Revision(cited_rev),
        )
        .unwrap();
    let cited_file_text = evaluated_cited.text(ground.reference.path()).unwrap();
    let extracted_cite = ground
        .reference
        .selector()
        .unwrap()
        .extract(&cited_file_text)
        .unwrap();
    assert_eq!(ObjectId::of(extracted_cite.as_bytes()), ground.fragment);

    // The reconstructed `state` matches the original Decision API request byte-for-byte.
    assert_eq!(
        original_requests[0]["state"],
        json!({
            "claims": [extracted_stmt],
            "citations": [extracted_cite],
        })
    );
}

#[test]
fn asse_content_is_identical_across_encrypted_and_plaintext_stores() {
    let run_in_store = |encrypted: bool| -> String {
        let fx = Fixture::new();
        fx.write(
            ".evidence/config.toml",
            &format!("[store]\nencryption = {encrypted}\n"),
        );
        fx.write("src.txt", "alpha = 42\n");
        fx.write(
            "src.txt.evid",
            "\"$schema\" = 'https://evidence-cli.github.io/schemas/v1/evid.schema.json'\nid = 'src'\n",
        );
        fx.write("doc.md", "Alpha is 42.\n");
        fx.write(
            "doc.md.evid",
            r#""$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "doc"

[evidence]
id = "alpha"
from = "src#lines:1"
"#,
        );
        let (endpoint, worker) = mock_server(1, |_| {
            json!({
                "answers": {
                    "q0": {
                        "type": "choice",
                        "choice": "supported",
                        "probabilities": {
                            "supported": 0.9, "partial": 0.05, "insufficient": 0.03, "contradicted": 0.02
                        }
                    }
                }
            })
        });
        let assess = Assess {
            provider: Some(Provider::SystemOne),
            endpoint: Some(endpoint),
            model: Some("det-model".into()),
            allow_confidential: true,
            ..Assess::default()
        };
        assess
            .call(
                &fx.root,
                AssessRequest::Verify {
                    targets: vec!["doc".into()],
                    record: true,
                    output: None,
                    no_coverage: false,
                    no_decision: false,
                    min_coverage: None,
                    narrow_min: None,
                    disallow_broad: false,
                    questions_per_request: None,
                },
            )
            .unwrap();
        worker.join().unwrap();
        let mut parsed = AssessmentFile::read(&fx.root.join("doc.md.asse"))
            .unwrap()
            .unwrap();
        // Normalize self-reported wall-clock timestamp to compare pure content structure.
        parsed.decision.0[0].timestamp = "2026-12-07T00:00:00Z".parse().unwrap();
        parsed.to_toml().unwrap()
    };

    assert_eq!(run_in_store(true), run_in_store(false));
}

#[test]
fn verify_honors_config_and_meta_assess_policies() {
    let fx = Fixture::new();
    fx.write(
        ".evidence/config.toml",
        r#"[store]
encryption = false

[extensions.assess.coverage]
min = 80.0
allow_broad = false

[extensions.assess.decision]
allow_labels = ["supported"]
"#,
    );
    fx.write("primary.md", "Primary source with no citations.\n");
    fx.write(
        "primary.md.evid",
        r#""$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "primary"

[meta.assess]
coverage = false
decision = false
"#,
    );
    fx.write("derived.md", "Claim line.\nUncovered line.\n");
    fx.write(
        "derived.md.evid",
        r#""$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "derived"

[evidence]
id = "c1"
at = "lines:1"
from = "primary#lines:1"
"#,
    );
    let (endpoint, worker) = mock_server(1, |_| {
        json!({
            "answers": {
                "q0": {
                    "type": "choice",
                    "choice": "contradicted",
                    "probabilities": {
                        "supported": 0.05, "partial": 0.05, "insufficient": 0.1, "contradicted": 0.8
                    }
                }
            }
        })
    });
    let out_dir = tempfile::tempdir().unwrap();
    let assess = Assess {
        provider: Some(Provider::SystemOne),
        endpoint: Some(endpoint),
        model: Some("policy-model".into()),
        ..Assess::default()
    };
    let report = assess
        .call(
            &fx.root,
            AssessRequest::Verify {
                targets: vec![],
                record: false,
                output: Some(out_dir.path().to_path_buf()),
                no_coverage: false,
                no_decision: false,
                min_coverage: None,
                narrow_min: None,
                disallow_broad: false,
                questions_per_request: None,
            },
        )
        .unwrap();
    worker.join().unwrap();

    // `--record` was false so no in-project `.asse` files exist, while `--output` wrote both.
    assert!(!fx.root.join("primary.md.asse").exists());
    assert!(!fx.root.join("derived.md.asse").exists());
    assert!(out_dir.path().join("primary.md.asse").is_file());
    assert!(out_dir.path().join("derived.md.asse").is_file());

    let AssessReport::Verify { passed, knowledge } = report else {
        panic!("expected Verify report");
    };
    assert!(!passed);
    let primary = knowledge.iter().find(|p| p.id == "primary").unwrap();
    assert!(primary.passed);
    assert!(primary.report.coverage.is_none());
    assert!(primary.report.decision.is_empty());

    let derived = knowledge.iter().find(|p| p.id == "derived").unwrap();
    assert!(!derived.passed);
    assert_eq!(derived.reasons.len(), 2, "{:?}", derived.reasons);
    assert!(derived.reasons[0].contains("below minimum 80.0%"));
    assert!(derived.reasons[1].contains("disallowed label `contradicted`"));
}
