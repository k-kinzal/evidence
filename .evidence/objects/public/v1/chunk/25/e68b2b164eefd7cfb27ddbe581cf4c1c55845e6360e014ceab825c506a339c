//! `.asse` v1 schema validation, TOML round-trip, storage-independent identity, snapshot
//! retention without Ledger history pollution, and external re-examination (追試) proof.
#![cfg(test)]
#![cfg(unix)]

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

fn verify(targets: &[&str], record: bool, output: Option<&str>, decision: bool) -> AssessRequest {
    AssessRequest::Verify {
        targets: targets.iter().map(|s| (*s).to_owned()).collect(),
        record,
        output: output.map(PathBuf::from),
        no_coverage: false,
        no_decision: !decision,
        min_coverage: None,
        narrow_min: None,
        disallow_broad: false,
        questions_per_request: None,
    }
}

fn notes_template(fx: &Fixture, template_id: &str) {
    fx.write("items.json", r#"[{"key":"a"},{"key":"b"}]"#);
    fx.write(
        "items.json.evid",
        &format!(
            "\"$schema\" = '{}'\nid = 'items'\nvisibility = 'public'\n",
            evidence::format::EVID_SCHEMA_URL
        ),
    );
    fx.write(
        "notes.evid",
        &format!(
            r#""$schema" = "{}"
id = "note-${{/key}}"
subject = "docs/${{/key}}.txt"
visibility = "public"
[each]
{template_id}
from = "./items.json"
key = "/key"
"#,
            evidence::format::EVID_SCHEMA_URL
        ),
    );
    fx.write("docs/a.txt", "Alice\n");
    fx.write("docs/b.txt", "Bob\n");
}

#[test]
fn each_report_belongs_to_one_subject_even_when_definitions_share_a_template() {
    let fx = Fixture::new();
    notes_template(&fx, "id = 'notes'");
    let assess = Assess::default();
    fx.update(|_| {});
    let before = fx
        .project()
        .version_log("note-a", None, false)
        .unwrap()
        .len();
    for targets in [
        &["note-a", "note-b"][..],
        &["note-b", "note-a"],
        &["note-a"],
    ] {
        assess
            .call(&fx.root, verify(targets, true, Some("exports"), false))
            .unwrap();
        for key in ["a", "b"] {
            let target = format!("note-{key}");
            let subject = format!("docs/{key}.txt");
            let path = fx.root.join(format!("{subject}.asse"));
            let exported = fx.root.join(format!("exports/{subject}.asse"));
            let report = AssessmentFile::read(&path).unwrap().unwrap();
            assert_eq!(report.snapshot, ObjectId::of(fx.read(&subject).as_bytes()));
            assert_eq!(report.subject, None);
            let AssessReport::Report(Some(read)) = assess
                .call(&fx.root, AssessRequest::ReadReport { target })
                .unwrap()
            else {
                panic!("expected the report for {subject}");
            };
            assert_eq!(*read, report);
            let copy = AssessmentFile::read(&exported).unwrap().unwrap();
            assert_eq!(copy.snapshot, report.snapshot);
            assert_eq!(
                exported
                    .parent()
                    .unwrap()
                    .join(copy.subject.unwrap())
                    .canonicalize()
                    .unwrap(),
                fx.root.join(&subject)
            );
        }
        fx.write("items.json", r#"[{"key":"b"},{"key":"a"}]"#);
    }
    assert!(!fx.root.join("notes.asse").exists());
    assert_eq!(
        fx.project()
            .version_log("note-a", None, false)
            .unwrap()
            .len(),
        before
    );
}

#[test]
fn template_exports_survive_initial_adoption_and_leave_old_shared_files_alone() {
    let fx = Fixture::new();
    notes_template(&fx, "");
    let assess = Assess::default();
    let members = ["note-a", "note-b"];
    let original = fx.project().find("note-a").unwrap().id.clone();
    let error = assess
        .call(&fx.root, verify(&members, true, None, false))
        .unwrap_err();
    assert!(error.to_string().contains("before recording"), "{error}");
    assert!(!fx.root.join("docs/a.txt.asse").exists());
    assess
        .call(&fx.root, verify(&members, false, Some("exports"), false))
        .unwrap();
    fx.write("notes.asse", "previous shared report");
    fx.update(|_| {});
    assert_ne!(fx.project().find("note-a").unwrap().id, original);
    assert!(matches!(
        assess
            .call(
                &fx.root,
                AssessRequest::ReadReport {
                    target: "note-a".into()
                }
            )
            .unwrap(),
        AssessReport::Report(None)
    ));
    assess
        .call(&fx.root, verify(&members, true, Some("exports"), false))
        .unwrap();
    assert_eq!(
        std::fs::read_dir(fx.root.join("exports/docs"))
            .unwrap()
            .count(),
        2
    );
    assert_eq!(fx.read("notes.asse"), "previous shared report");
}

#[test]
fn conflicting_destinations_stop_the_whole_batch_before_writing() {
    let fx = Fixture::new();
    notes_template(&fx, "id = 'notes'");
    let assess = Assess::default();
    // A dedicated definition and a template member would both write docs/a.txt.asse.
    fx.write("docs/other.txt", "another subject");
    fx.write(
        "docs/a.txt.evid",
        &format!(
            "\"$schema\" = '{}'\nid = 'other'\nsubject = 'other.txt'\n",
            evidence::format::EVID_SCHEMA_URL
        ),
    );
    for request in [
        verify(&["note-b", "note-a"], true, Some("exports"), false),
        verify(&["other"], true, None, false),
        verify(&["note-b"], false, Some("docs/a.txt.asse"), false),
        verify(&["note-a", "other"], false, Some("exports"), false),
        AssessRequest::ReadReport {
            target: "note-a".into(),
        },
    ] {
        let err = assess.call(&fx.root, request).unwrap_err();
        assert!(
            err.to_string()
                .contains("conflicting assessment destination"),
            "{err}"
        );
    }
    assert!(!fx.root.join("exports").exists());
    assert!(!fx.root.join("docs/b.txt.asse").exists());
    assert!(!fx.root.join("docs/a.txt.asse").exists());
}

#[test]
fn exporting_cannot_replace_a_project_report_or_modify_a_directory_subject() {
    let fx = Fixture::new();
    notes_template(&fx, "id = 'notes'");
    let assess = Assess::default();
    assess
        .call(&fx.root, verify(&["note-a"], true, None, false))
        .unwrap();
    let old = fx.read("docs/a.txt.asse");
    fx.write("docs/a.txt", "new subject\n");
    fx.write("tree/file", "keep\n");
    fx.write(
        "tree.evid",
        &format!(
            "\"$schema\" = '{}'\nid = 'tree'\n",
            evidence::format::EVID_SCHEMA_URL
        ),
    );
    std::os::unix::fs::symlink(fx.root.join("docs"), fx.root.join("alias")).unwrap();
    for path in [
        "docs/a.txt.asse",
        "alias/a.txt.asse",
        "empty/../docs/a.txt.asse",
        "tree/nested/report.asse",
    ] {
        let result = assess.call(&fx.root, verify(&["note-a"], false, Some(path), false));
        assert!(result.is_err(), "{path} must be reserved");
    }
    assert!(!fx.root.join("empty").exists());
    assert!(!fx.root.join("tree/nested").exists());
    assert_eq!(fx.read("docs/a.txt.asse"), old);
    assess
        .call(
            &fx.root,
            verify(&["note-a"], false, Some("output/explicit.asse"), false),
        )
        .unwrap();
    let exported = AssessmentFile::parse(&fx.read("output/explicit.asse")).unwrap();
    assert_eq!(exported.subject.as_deref(), Some("../docs/a.txt"));
}

#[test]
fn existing_reports_must_identify_the_selected_subject() {
    let fx = Fixture::new();
    notes_template(&fx, "id = 'notes'");
    let assess = Assess::default();
    assess
        .call(&fx.root, verify(&["note-b"], true, None, false))
        .unwrap();
    let mut other = AssessmentFile::parse(&fx.read("docs/b.txt.asse")).unwrap();
    other.subject = Some("b.txt".into());
    let original = other.to_toml().unwrap();
    fx.write("docs/a.txt.asse", &original);
    for request in [
        verify(&["note-a"], true, None, false),
        AssessRequest::ReadReport {
            target: "note-a".into(),
        },
    ] {
        let err = assess.call(&fx.root, request).unwrap_err();
        assert!(err.to_string().contains("another subject"), "{err}");
    }
    assert_eq!(fx.read("docs/a.txt.asse"), original);
    fx.write("exports/docs/b.txt.asse", "unrelated text");
    assess
        .call(
            &fx.root,
            verify(&["note-a", "note-b"], false, Some("exports"), false),
        )
        .unwrap_err();
    assert_eq!(fx.read("exports/docs/b.txt.asse"), "unrelated text");
    assert!(!fx.root.join("exports/docs/a.txt.asse").exists());
}

#[test]
fn recording_preserves_the_evaluated_revision_or_leaves_the_previous_report_in_place() {
    for available in [false, true] {
        let fx = Fixture::new();
        let schema = evidence::format::EVID_SCHEMA_URL;
        fx.write(".evidence/config.toml", "[store]\nencryption = false\n");
        fx.write(
            "fact.txt.evid",
            &format!("\"$schema\" = '{schema}'\nid = 'fact'\nvisibility = 'public'\n"),
        );
        fx.write("note.txt.evid", &format!("\"$schema\" = '{schema}'\nid = 'note'\nvisibility = 'public'\n[evidence]\nid = 'statement'\nfrom = './fact.txt'\n"));
        fx.write("note.txt", "An earlier statement.\n");
        fx.write("fact.txt", "Earlier.\n");
        fx.update(|_| {});
        Assess::default()
            .call(&fx.root, verify(&["note"], true, None, false))
            .unwrap();
        let old = fx.read("note.txt.asse");
        fx.write("note.txt", "Seven.\n");
        let a = "The measurement was 7.\n";
        let path = fx.write("fact.txt", a);
        if available {
            fx.pin(&["fact"]);
        }
        let (endpoint, worker) = mock_server(1, move |request| {
            assert!(request.to_string().contains("The measurement was 7."));
            std::fs::write(&path, "The measurement was 6.\n").unwrap();
            json!({"answers": {"q0": {
                "type": "choice", "choice": "supported",
                "probabilities": {"supported": 0.97, "partial": 0.01, "insufficient": 0.01, "contradicted": 0.01}
            }}})
        });
        let assess = Assess {
            provider: Some(Provider::SystemOne),
            endpoint: Some(endpoint),
            model: Some("fixture".into()),
            ..Assess::default()
        };
        let result = assess.call(&fx.root, verify(&["note"], true, None, true));
        worker.join().unwrap();
        if available {
            result.unwrap();
            let file = AssessmentFile::parse(&fx.read("note.txt.asse")).unwrap();
            let citation = &file.decision.as_slice()[0].evidence[0].from[0];
            assert_eq!(
                citation.reference.revision(),
                Some(ObjectId::of(a.as_bytes()))
            );
            fx.pin(&["fact"]);
            fx.project().prune_store(true).unwrap();
            assert!(plain_snapshot(&fx.root, a.as_bytes()).exists());
        } else {
            assert!(result.is_err());
            assert_eq!(fx.read("note.txt.asse"), old);
            fx.project().prune_store(true).unwrap();
            assert!(plain_snapshot(&fx.root, b"An earlier statement.\n").exists());
        }
    }
}

#[test]
fn decision_resolves_the_whole_path_before_looking_for_a_claim() {
    let fx = Fixture::new();
    let schema = evidence::format::EVID_SCHEMA_URL;
    fx.write("source", "true\n");
    fx.write(
        "source.evid",
        &format!("\"$schema\" = '{schema}'\nid = 'source'\n"),
    );
    fx.write("foo#bar.txt", "a statement\n");
    fx.write("foo#bar.txt.evid", &format!(
        "\"$schema\" = '{schema}'\nid = 'note'\n[[evidence]]\nid = 'watch'\nfrom = [{{query = 'MATCH (e:Evidence) RETURN e'}}]\n[[evidence]]\nid = 'statement'\nfrom = ['source', 'source#lines:1', {{query = 'MATCH (e:Evidence) RETURN e'}}]\n"
    ));
    fx.pin(&["foo#bar.txt#statement"]);
    let (endpoint, worker) = mock_server(1, |request| {
        assert_eq!(request["state"]["claims"], json!(["a statement\n"]));
        assert_eq!(request["state"]["citations"].as_array().unwrap().len(), 2);
        json!({"answers":{"q0":{"type":"choice","choice":"supported",
            "probabilities":{"supported":1.0,"partial":0.0,"insufficient":0.0,"contradicted":0.0}}}})
    });
    let assess = Assess {
        provider: Some(Provider::SystemOne),
        endpoint: Some(endpoint),
        model: Some("fixture".into()),
        ..Assess::default()
    };
    let decision = |targets: &[&str]| AssessRequest::Decision {
        targets: targets.iter().map(|s| (*s).to_owned()).collect(),
        questions_per_request: None,
    };
    let report = assess
        .call(
            &fx.root,
            decision(&["foo#bar.txt#statement", "foo#bar.txt", "note"]),
        )
        .unwrap();
    worker.join().unwrap();
    let AssessReport::Decision { passed, results } = report else {
        panic!("expected decision")
    };
    assert!(passed);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].entry.key(), "statement");
    assert_eq!(results[0].entry.from.len(), 2);
    assess
        .call(&fx.root, verify(&["foo#bar.txt"], false, None, false))
        .unwrap();
    fx.write("watch.md", "watch\n");
    fx.write("watch.md.evid", &format!(
        "\"$schema\" = '{schema}'\nid = 'watch'\n[evidence]\nid = 'only'\nfrom = [{{query = 'MATCH (e:Evidence) RETURN e'}}]\n"
    ));
    for (target, message) in [
        ("source", "no claims"),
        ("watch", "no text"),
        ("watch#only", "no text"),
        ("note#watch", "no text"),
        ("foo#bar.txt#bad", "unknown claim"),
    ] {
        let error = assess.call(&fx.root, decision(&[target])).unwrap_err();
        assert!(error.to_string().contains(message), "{target} {error}");
    }
}

#[test]
fn neither_pinning_nor_decision_guesses_between_two_valid_claim_targets() {
    let fx = Fixture::new();
    let schema = evidence::format::EVID_SCHEMA_URL;
    for (path, definition) in [
        ("ground", "id = 'ground'"),
        (
            "note",
            "id = 'note'\n[evidence]\nat = 'heading:## Total#rest'\nfrom = 'ground'",
        ),
        (
            "note#heading:## Total",
            "id = 'alternate'\n[evidence]\nid = 'rest'\nfrom = 'ground'",
        ),
    ] {
        fx.write(path, "## Total#rest\n\nThree.\n");
        fx.write(
            &format!("{path}.evid"),
            &format!("\"$schema\" = '{schema}'\n{definition}\n"),
        );
    }
    let targets = vec!["note#heading:## Total#rest".to_owned()];
    let pin = fx.project().pin(&evidence::PinOptions {
        targets: targets.clone(),
        ..Default::default()
    });
    assert!(pin.unwrap_err().to_string().contains("ambiguous claim"));
    let request = AssessRequest::Decision {
        targets,
        questions_per_request: None,
    };
    let error = Assess::default().call(&fx.root, request).unwrap_err();
    assert!(error.to_string().contains("ambiguous claim"), "{error}");
    assert!(fx.project().get("note").unwrap().state().pins.is_empty());
    assert!(
        fx.project()
            .get("alternate")
            .unwrap()
            .state()
            .pins
            .is_empty()
    );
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
        unreliable: Vec::new(),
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
    // An explicitly selected threshold one representable step above the default must survive.
    multi.coverage.as_mut().unwrap().broad_share = 0.5_f64.next_up();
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

    // Reconsider the same answer without repeating the request or touching a pin.
    let mut policy = evidence_assess::policy::AssessPolicy::default();
    let bytes = derived.report.to_toml().unwrap();
    let before = fx.project().find("derived").unwrap().state();
    assert_eq!(policy.failures(&derived.report), Vec::<String>::new());
    policy.coverage.min = Some(80.0);
    assert_eq!(
        policy.failures(&derived.report),
        [derived.reasons[0].clone()]
    );
    policy.coverage.min = None;
    policy.decision.allow_labels = Some(vec![DecisionLabel::Supported]);
    assert_eq!(
        policy.failures(&derived.report),
        vec![derived.reasons[1].clone()]
    );
    assert_eq!(derived.report.to_toml().unwrap(), bytes);
    assert_eq!(before, fx.project().find("derived").unwrap().state());
}

#[test]
fn an_export_rechecks_the_destination_after_the_evaluator_answers() {
    let fx = Fixture::new();
    let schema = evidence::format::EVID_SCHEMA_URL;
    fx.write("source.txt", "Seven.\n");
    fx.write(
        "source.txt.evid",
        &format!("\"$schema\" = '{schema}'\nid = 'source'\nvisibility = 'public'\n"),
    );
    fx.write("note.txt", "Seven.\n");
    fx.write(
        "note.txt.evid",
        &format!("\"$schema\" = '{schema}'\nid = 'note'\nvisibility = 'public'\n[evidence]\nfrom = 'source'\n"),
    );
    let path = fx.root.join("export.asse");
    let (endpoint, worker) = mock_server(1, move |_| {
        std::fs::write(&path, "unrelated file").unwrap();
        json!({"answers": {"q0": {
            "type": "choice", "choice": "supported",
            "probabilities": {"supported": 0.97, "partial": 0.01, "insufficient": 0.01, "contradicted": 0.01}
        }}})
    });
    let assess = Assess {
        provider: Some(Provider::SystemOne),
        endpoint: Some(endpoint),
        model: Some("fixture".into()),
        ..Assess::default()
    };
    let result = assess.call(
        &fx.root,
        verify(&["note"], false, Some("export.asse"), true),
    );
    worker.join().unwrap();
    assert!(
        result.is_err(),
        "an unrelated file now occupies the export path"
    );
    assert_eq!(fx.read("export.asse"), "unrelated file");
}

#[test]
fn a_new_anonymous_owner_needs_adoption_before_evaluation_for_recording() {
    let fx = Fixture::new();
    let schema = evidence::format::EVID_SCHEMA_URL;
    fx.write("source", "source\n");
    fx.write(
        "source.evid",
        &format!("\"$schema\" = '{schema}'\nid = 'source'\n"),
    );
    fx.write("note.txt", "a statement\n");
    fx.write(
        "note.txt.evid",
        &format!("\"$schema\" = '{schema}'\n[evidence]\nfrom = 'source'\n"),
    );
    // The selected provider has no default endpoint. Recording should fail on the
    // missing owner before attempting to configure it, and should never auto-adopt.
    let assess = Assess {
        provider: Some(Provider::SystemOne),
        ..Assess::default()
    };
    let request = || verify(&["note.txt"], true, None, true);
    let err = assess.call(&fx.root, request()).unwrap_err();
    assert!(err.to_string().contains("before recording"), "{err}");
    assert!(!fx.root.join("note.txt.asse").exists());
    fx.update(|_| {});
    let err = assess.call(&fx.root, request()).unwrap_err();
    assert!(err.to_string().contains("--endpoint"), "{err}");
    let report = assess
        .call(&fx.root, verify(&["note.txt"], true, None, false))
        .unwrap();
    assert!(matches!(report, AssessReport::Verify { .. }));
    assert!(fx.root.join("note.txt.asse").exists());
}

#[test]
fn coverage_alone_retains_each_broad_source_at_the_evaluated_revision() {
    let fx = Fixture::new();
    let schema = evidence::format::EVID_SCHEMA_URL;
    fx.write(".evidence/config.toml", "[store]\nencryption = false\n");
    let text = "original\nsecond\n";
    fx.write("source.txt", text);
    // Before its first adoption this source has a temporary identifier.
    fx.write(
        "source.txt.evid",
        &format!("\"$schema\" = '{schema}'\nvisibility = 'public'\n"),
    );
    fx.write("note.txt", "The finding.\n");
    fx.write(
        "note.txt.evid",
        &format!(
            r#""$schema" = "{schema}"
id = "note"
visibility = "public"
[meta.assess.coverage]
broad_min_lines = 2
[evidence]
from = "./source.txt"
"#
        ),
    );
    Assess::default()
        .call(&fx.root, verify(&["note"], true, None, false))
        .unwrap();
    let report = AssessmentFile::parse(&fx.read("note.txt.asse")).unwrap();
    assert!(report.decision.is_empty());
    let broad = report.coverage.unwrap().broad;
    assert_eq!(broad.len(), 1);
    let cited = broad[0].from.as_ref().unwrap();
    assert_eq!(cited.target(), "./source.txt");
    assert_eq!(cited.revision(), Some(ObjectId::of(text.as_bytes())));
    fx.write("source.txt", "new\n");
    fx.project().prune_store(true).unwrap();
    assert_eq!(
        std::fs::read_to_string(plain_snapshot(&fx.root, text.as_bytes())).unwrap(),
        text
    );
}

#[test]
fn a_recorded_measurement_outlives_the_pin_and_selection_that_explained_it() {
    let fx = Fixture::new();
    let schema = evidence::format::EVID_SCHEMA_URL;
    let write = |id: &str, claims: &str| {
        fx.write(&format!("{id}.md"), "One line.\n");
        fx.write(
            &format!("{id}.md.evid"),
            &format!("\"$schema\" = '{schema}'\nid = '{id}'\n{claims}"),
        );
    };
    write("source", "");
    write(
        "note",
        r#"[evidence]
id = "watch"
from = ["source", { query = "MATCH (c:Claim)-[:CITES]->(:Evidence {id: 'source'}) RETURN c" }]
"#,
    );
    let assess = Assess::default();
    let measure = |record| {
        let AssessReport::Verify { mut knowledge, .. } = assess
            .call(&fx.root, verify(&["note"], record, None, false))
            .unwrap()
        else {
            panic!("expected verification")
        };
        knowledge.pop().unwrap().report
    };
    let unpinned = measure(false);
    assert_eq!(unpinned.coverage.as_ref().unwrap().stale, 1);
    fx.pin(&["note#watch"]);
    let recorded = measure(true);
    assert_eq!(recorded.coverage.as_ref().unwrap().matched, 1);

    // A new claim changes only the watched set. The saved answer still describes the old graph.
    write("other", "[evidence]\nfrom = 'source'\n");
    let changed = measure(false);
    assert_eq!(changed.coverage.as_ref().unwrap().suspect, 1);
    for report in [unpinned, changed] {
        assert_eq!(report.snapshot, recorded.snapshot);
        assert_eq!(report.definition, recorded.definition);
        assert_eq!(report.coverage.unwrap().total(), 1);
    }
    let state = || {
        let project = fx.project();
        let note = project.get("note").unwrap();
        (
            note.state().pins.clone(),
            project.status(note).currency,
            project.version_log("note", None, false).unwrap()[0].version,
        )
    };
    let before = state();
    assert_eq!(before.1, evidence::Currency::Suspect);
    let request = AssessRequest::ReadReport {
        target: "note".into(),
    };
    let AssessReport::Report(Some(saved)) = assess.call(&fx.root, request).unwrap() else {
        panic!("expected a recorded assessment")
    };
    assert_eq!(*saved, recorded);
    assert_eq!(state(), before);
}

#[test]
fn a_template_prefix_cannot_hide_a_valid_claim_on_a_path_containing_a_hash() {
    let fx = Fixture::new();
    notes_template(&fx, "id = 'notes'");
    fx.write("notes#part", "This is a separate subject.\n");
    fx.write(
        "notes#part.evid",
        &format!(
            "\"$schema\" = '{}'\nid = 'part'\n[evidence]\nid = 'statement'\nfrom = 'note-a'\n",
            evidence::format::EVID_SCHEMA_URL
        ),
    );
    let target = "notes#part#statement";
    fx.pin(&[target]);
    let project = fx.project();
    assert!(
        project
            .get("part")
            .unwrap()
            .state()
            .pins
            .contains_key("statement")
    );
    let member = project.find("note-a").unwrap();
    assert_ne!(member.id, "note-a");
    let (endpoint, worker) = mock_server(1, |request| {
        assert_eq!(
            request["state"]["claims"],
            json!(["This is a separate subject.\n"])
        );
        assert_eq!(request["state"]["citations"], json!(["Alice\n"]));
        json!({"answers":{"q0":{"type":"choice","choice":"supported",
            "probabilities":{"supported":1.0,"partial":0.0,"insufficient":0.0,"contradicted":0.0}}}})
    });
    let assess = Assess {
        provider: Some(Provider::SystemOne),
        endpoint: Some(endpoint),
        model: Some("fixture".into()),
        ..Assess::default()
    };
    let request = AssessRequest::Decision {
        targets: vec![target.into()],
        questions_per_request: None,
    };
    let AssessReport::Decision { results, .. } = assess.call(&fx.root, request).unwrap() else {
        panic!("expected decision")
    };
    worker.join().unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].evidence_id, "part");
    assert_eq!(results[0].entry.key(), "statement");
}

#[test]
fn pin_can_confirm_a_common_claim_while_decision_requires_one_member_for_a_claim() {
    let fx = Fixture::new();
    notes_template(&fx, "id = 'notes'");
    let template = fx.read("notes.evid");
    fx.write(
        "notes.evid",
        &format!("{template}\n[evidence]\nid = 'check'\nfrom = 'items'\n"),
    );
    fx.pin(&["notes#check"]);
    let project = fx.project();
    for alias in ["note-a", "note-b"] {
        assert!(
            project
                .find(alias)
                .unwrap()
                .state()
                .pins
                .contains_key("check")
        );
    }
    let request = AssessRequest::Decision {
        targets: vec!["notes#check".into()],
        questions_per_request: None,
    };
    let error = Assess::default().call(&fx.root, request).unwrap_err();
    assert!(error.to_string().contains("matches 2 subjects"), "{error}");
}

#[test]
fn verify_records_unreliable_entries_and_fails_only_where_the_policy_forbids_them() {
    let fx = Fixture::new();
    let schema = evidence::format::EVID_SCHEMA_URL;
    fx.write("vendors.json", "{\"price\":120,\"risk\":\"high\"}\n");
    fx.write(
        "vendors.json.evid",
        &format!("\"$schema\" = '{schema}'\nid = 'vendors'\n[[evidence]]\nid = 'risk'\nat = 'json:/risk'\nunreliable = 'the buyer estimated it'\n"),
    );
    fx.write("report.md", "High risk.\nCosts 120.\n");
    let report = |assess: &str| {
        format!(
            "\"$schema\" = '{schema}'\nid = 'report'\n[[evidence]]\nid = 'risk'\nat = 'lines:1'\nfrom = 'vendors#json:/risk'\n[[evidence]]\nid = 'price'\nat = 'lines:2'\nfrom = 'vendors#json:/price'\n{assess}"
        )
    };
    fx.write("report.md.evid", &report(""));
    let run = |targets: &[&str]| {
        let result = Assess::default()
            .call(&fx.root, verify(targets, false, None, false))
            .unwrap();
        let AssessReport::Verify { passed, knowledge } = result else {
            panic!("expected Verify report");
        };
        (passed, knowledge)
    };

    // By default the observation is recorded and nothing fails. The reason is not copied.
    let (passed, knowledge) = run(&["report"]);
    assert!(passed);
    let file = &knowledge[0].report;
    assert_eq!(file.unreliable, ["risk"]);
    let text = file.to_toml().unwrap();
    assert!(!text.contains("the buyer"), "{text}");
    assert_eq!(&AssessmentFile::parse(&text).unwrap(), file);

    fx.write(
        ".evidence/config.toml",
        "[extensions.assess]\nallow_unreliable = false\n",
    );
    let (passed, knowledge) = run(&["report"]);
    assert!(!passed);
    assert_eq!(
        knowledge[0].reasons,
        ["entry `risk` rests on unreliable evidence"]
    );
    fx.write(
        "report.md.evid",
        &report("[meta.assess]\nallow_unreliable = true\n"),
    );
    assert!(run(&["report"]).0);
    assert!(!run(&["vendors"]).0);
}
