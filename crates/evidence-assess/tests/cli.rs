#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::Path;
use std::process::{Command, Output};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use evidence::Project;
use evidence_assess::{AssessmentFile, DecisionLabel, DecisionStatus, asse_schema};
use serde_json::{Value, json};
use tiny_http::{Header, Method, Response, Server};

const SOURCE: &str = "13:42 復旧作業を開始した。\n13:50 復旧した。\n";

fn insufficient() -> Value {
    json!({
        "type": "choice", "choice": "insufficient",
        "probabilities": {"supported": 0.01, "partial": 0.01, "insufficient": 0.97, "contradicted": 0.01}
    })
}

fn workspace(root: &Path) -> Project {
    let project = Project::init(root).unwrap();
    std::fs::write(root.join("log.md"), SOURCE).unwrap();
    std::fs::write(
        root.join("log.md.evid"),
        "\"$schema\" = 'https://evidence-cli.github.io/schemas/v1/evid.schema.json'\nid = 'log'\n",
    )
    .unwrap();
    std::fs::write(
        root.join("foo.md"),
        "13:42 に復旧した。\n13:50 に復旧した。\n",
    )
    .unwrap();
    std::fs::write(root.join("bar.md"), "13:42 に復旧したと報告された。\n").unwrap();
    std::fs::write(
        root.join("foo.evid"),
        r#"
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "foo"
subject = "foo.md"

[[evidence]]
id = "start"
at = "lines:1"
from = "log#lines:1"

[[evidence]]
id = "end"
at = "lines:2"
from = "log#lines:2"
"#,
    )
    .unwrap();
    std::fs::write(
        root.join("bar.md.evid"),
        r#"
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "bar"

[[evidence]]
id = "start"
at = "lines:1"
from = "log#lines:1"

[[evidence]]
id = "other"
at = "lines:1"
from = "log#lines:1"
"#,
    )
    .unwrap();
    project
}

fn assess_cli(root: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_evidence-assess"));
    command
        .current_dir(root)
        .env_clear()
        .env("ASSESS_TEST_KEY", "fixture-key");
    for var in [
        "LLVM_PROFILE_FILE",
        "EVIDENCE_TEST_FAST_IO",
        "EVIDENCE_TEST_FAST_KDF",
    ] {
        if let Some(value) = std::env::var_os(var) {
            command.env(var, value);
        }
    }
    command
}

fn assess(root: &Path, endpoint: &str) -> Command {
    let mut command = assess_cli(root);
    command.args(["--endpoint", endpoint, "--timeout", "5", "--json"]);
    command
}

fn server(
    calls: usize,
    respond: impl Fn(&tiny_http::Request, &Value) -> Value + Send + 'static,
) -> (String, JoinHandle<Vec<Value>>) {
    let server = Server::http("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}/decision", server.server_addr());
    let worker = thread::spawn(move || {
        (0..calls)
            .map(|_| {
                let mut request = server
                    .recv_timeout(Duration::from_secs(10))
                    .unwrap()
                    .expect("request");
                assert_eq!(request.method(), &Method::Post);
                let input = serde_json::from_reader(request.as_reader()).unwrap();
                let body = respond(&request, &input);
                request
                    .respond(
                        Response::from_string(body.to_string())
                            .with_header(
                                Header::from_bytes("Content-Type", "application/json").unwrap(),
                            )
                            .with_header(
                                Header::from_bytes("x-request-id", "request-123").unwrap(),
                            ),
                    )
                    .unwrap();
                input
            })
            .collect()
    });
    (endpoint, worker)
}

fn output_value(output: &Output, exit_code: i32) -> Value {
    assert_eq!(
        output.status.code(),
        Some(exit_code),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn rejects_incomplete_provider_configuration_without_writing_asse() {
    let dir = tempfile::tempdir().unwrap();
    workspace(dir.path());
    for (options, error) in [
        (
            ["--provider", "system-one"].as_slice(),
            "this provider requires --endpoint",
        ),
        (
            &[
                "--provider",
                "system-one",
                "--endpoint",
                "http://localhost/decision",
            ],
            "this provider requires --model",
        ),
        (
            &[
                "--provider",
                "system-one",
                "--model",
                "evaluation",
                "--endpoint",
                "ftp://localhost/decision",
            ],
            "endpoint must be an HTTP(S) URL",
        ),
        (
            &[
                "--provider",
                "system-one",
                "--model",
                "evaluation",
                "--endpoint",
                "file:///decision",
            ],
            "invalid Decision API endpoint",
        ),
        (
            &[
                "--provider",
                "cloudflare",
                "--model",
                "first",
                "--endpoint",
                "http://localhost/run/second",
            ],
            "--model does not match the Workers AI endpoint",
        ),
        (
            &[
                "--provider",
                "cloudflare",
                "--endpoint",
                "http://localhost/run/",
            ],
            "the Workers AI endpoint must include /run/<model>",
        ),
        (
            &[
                "--provider",
                "system-one",
                "--model",
                "evaluation",
                "--endpoint",
                "http://127.0.0.1:1/decision?trace=1",
            ],
            "the endpoint must be an HTTP(S) URL without credentials or query parameters",
        ),
        (
            &[
                "--provider",
                "openai",
                "--endpoint",
                "http://localhost/decision",
            ],
            "set OPENAI_API_KEY to the API credential",
        ),
    ] {
        let output = assess_cli(dir.path())
            .args(options)
            .args(["verify", "--record", "foo"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{options:?}");
        assert!(output.stdout.is_empty(), "{options:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains(error), "{stderr}");
        assert!(!dir.path().join("foo.asse").exists());
    }
}

#[test]
fn rejects_missing_and_malformed_credentials_without_writing_asse() {
    let dir = tempfile::tempdir().unwrap();
    workspace(dir.path());
    for (provider, env, token, error) in [
        (
            "jev",
            "TYPESAFE_API_KEY",
            None,
            "set TYPESAFE_API_KEY to the API credential",
        ),
        (
            "gemini",
            "GEMINI_API_KEY",
            Some("  "),
            "GEMINI_API_KEY is empty",
        ),
        (
            "azure-openai",
            "AZURE_API_KEY",
            Some("first\nsecond"),
            "AZURE_API_KEY is not a valid HTTP header value",
        ),
        (
            "cloudflare",
            "CLOUDFLARE_API_TOKEN",
            None,
            "set CLOUDFLARE_API_TOKEN to the API credential",
        ),
    ] {
        let mut command = assess(dir.path(), "http://127.0.0.1:1/run/evaluation");
        if let Some(token) = token {
            command.env(env, token);
        }
        let output = command
            .args([
                "--provider",
                provider,
                "--model",
                "evaluation",
                "decision",
                "foo",
            ])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{provider}: {output:?}");
        assert!(output.stdout.is_empty(), "{provider}: {output:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains(error), "{stderr}");
        assert!(
            !stderr.contains("first") && !stderr.contains("second"),
            "{stderr}"
        );
        assert!(!dir.path().join("foo.asse").exists());
    }
}

#[test]
fn rejects_unknown_or_empty_selections_and_entry_fragments_on_verify() {
    let dir = tempfile::tempdir().unwrap();
    workspace(dir.path());
    for (subcmd, target, error) in [
        ("decision", "foo#missing", "unknown claim foo#missing"),
        ("decision", "log", "the selected evidence has no claims"),
        (
            "verify",
            "foo#start",
            "verify operates on whole subjects; use `evidence assess decision foo#start`",
        ),
    ] {
        let output = assess(dir.path(), "http://127.0.0.1:1/decision")
            .args([
                "--provider",
                "system-one",
                "--model",
                "evaluation",
                subcmd,
                target,
            ])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{subcmd} {target}");
        assert!(output.stdout.is_empty(), "{subcmd} {target}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains(error), "{stderr}");
        assert!(!dir.path().join("foo.asse").exists());
        assert!(!dir.path().join("log.md.asse").exists());
    }
}

#[test]
fn connection_or_distribution_errors_exit_with_status_two_and_never_write_asse() {
    let dir = tempfile::tempdir().unwrap();
    workspace(dir.path());
    let unavailable = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = unavailable.local_addr().unwrap();
    drop(unavailable);
    let dead_endpoint = format!("http://{addr}/decision");
    let refused_conn = assess_cli(dir.path())
        .args([
            "--endpoint",
            &dead_endpoint,
            "--provider",
            "system-one",
            "--model",
            "evaluation",
            "verify",
            "--record",
            "foo",
        ])
        .output()
        .unwrap();
    assert_eq!(refused_conn.status.code(), Some(2));
    assert!(!dir.path().join("foo.asse").exists());

    let (bad_endpoint, worker) = server(1, |_, _| {
        json!({
            "answers": {
                "q0": {"type": "choice", "choice": "supported",
                       "probabilities": {"supported": 0.8, "partial": 0.6, "insufficient": 0.0, "contradicted": 0.0}},
                "q1": {"type": "choice", "choice": "supported"}
            }
        })
    });
    let invalid_dist = assess(dir.path(), &bad_endpoint)
        .args([
            "--provider",
            "system-one",
            "--model",
            "test-model",
            "verify",
            "--record",
            "bar",
        ])
        .output()
        .unwrap();
    worker.join().unwrap();
    assert_eq!(invalid_dist.status.code(), Some(2));
    assert!(!dir.path().join("bar.md.asse").exists());
}

#[test]
fn verify_records_self_contained_per_subject_asse_files_and_decision_stays_stateless() {
    let dir = tempfile::tempdir().unwrap();
    workspace(dir.path());

    // 1. `decision` spot-check evaluates without writing `.asse`.
    let (dec_endpoint, dec_worker) =
        server(1, |_, _| json!({ "answers": { "q0": insufficient() } }));
    let dec_out = assess(dir.path(), &dec_endpoint)
        .args([
            "--provider",
            "system-one",
            "--model",
            "spot-model",
            "decision",
            "foo#start",
        ])
        .output()
        .unwrap();
    let dec_json = output_value(&dec_out, 0);
    dec_worker.join().unwrap();
    assert_eq!(dec_json["results"].as_array().unwrap().len(), 1);
    assert_eq!(dec_json["results"][0]["label"], "insufficient");
    assert!(!dir.path().join("foo.asse").exists());

    // 2. `verify` WITHOUT `--record` checks coverage + decision without writing `.asse`.
    let (dry_endpoint, dry_worker) = server(1, |_, input| {
        let mut answers = serde_json::Map::new();
        for name in input["questions"].as_object().unwrap().keys() {
            answers.insert(name.clone(), insufficient());
        }
        json!({ "answers": answers })
    });
    let dry_out = assess(dir.path(), &dry_endpoint)
        .args([
            "--provider",
            "system-one",
            "--model",
            "spot-model",
            "verify",
            "bar",
        ])
        .output()
        .unwrap();
    let dry_json = output_value(&dry_out, 0);
    dry_worker.join().unwrap();
    assert_eq!(dry_json["passed"], true);
    assert!(!dir.path().join("bar.md.asse").exists());

    // 3. `verify --record` batches within `bar` (2 entries sharing `log#lines:1` -> 1 request),
    //    sends 2 separate requests for `foo` (`log#lines:1` and `log#lines:2`), NEVER mixes
    //    `foo` and `bar` in a single HTTP request, and writes valid `.asse` files!
    let (rec_endpoint, rec_worker) = server(3, |_, input| {
        let mut answers = serde_json::Map::new();
        for name in input["questions"].as_object().unwrap().keys() {
            answers.insert(name.clone(), insufficient());
        }
        json!({ "answers": answers })
    });
    let out_file = dir.path().join("exported/foo-copy.asse");
    let rec_out = assess(dir.path(), &rec_endpoint)
        .args([
            "--provider",
            "system-one",
            "--model",
            "test-model",
            "verify",
            "--record",
            "foo",
            "bar.md.evid",
        ])
        .output()
        .unwrap();
    let rec_json = output_value(&rec_out, 0);
    let requests = rec_worker.join().unwrap();
    assert_eq!(requests.len(), 3);
    assert_eq!(rec_json["knowledge"].as_array().unwrap().len(), 2);

    // Every generated `.asse` file validates against `schemas/asse.schema.json`.
    let validator = jsonschema::validator_for(&asse_schema()).unwrap();
    for path in [dir.path().join("foo.asse"), dir.path().join("bar.md.asse")] {
        let raw = std::fs::read_to_string(&path).unwrap();
        let instance = serde_json::to_value(toml::from_str::<toml::Value>(&raw).unwrap()).unwrap();
        assert!(validator.is_valid(&instance), "{raw}");
    }

    let foo_asse = AssessmentFile::read(&dir.path().join("foo.asse"))
        .unwrap()
        .unwrap();
    assert_eq!(foo_asse.subject.as_deref(), Some("foo.md"));
    assert_eq!(foo_asse.decision.as_slice()[0].evidence.len(), 2);
    assert_eq!(
        foo_asse.decision.as_slice()[0].evidence[0].label,
        Some(DecisionLabel::Insufficient)
    );

    let bar_asse = AssessmentFile::read(&dir.path().join("bar.md.asse"))
        .unwrap()
        .unwrap();
    assert!(bar_asse.subject.is_none());
    assert_eq!(bar_asse.decision.as_slice()[0].evidence.len(), 2);

    // Also verify `--output <FILE>` for a single subject with `--no-decision`.
    let cov_only = assess_cli(dir.path())
        .args([
            "verify",
            "--no-decision",
            "--output",
            out_file.to_str().unwrap(),
            "foo",
        ])
        .output()
        .unwrap();
    assert_eq!(cov_only.status.code(), Some(0));
    let exported = AssessmentFile::read(&out_file).unwrap().unwrap();
    assert!(exported.coverage.is_some());
    assert!(exported.decision.is_empty());
}

#[test]
fn openai_gemini_and_workers_ai_send_native_shapes_and_record_refusals() {
    let dir = tempfile::tempdir().unwrap();
    workspace(dir.path());
    let (endpoint, worker) = server(1, |request, input| {
        assert!(
            request
                .headers()
                .iter()
                .any(|header| header.field.equiv("authorization")
                    && header.value == "Bearer fixture-key")
        );
        let state: Value = serde_json::from_str(input["input"].as_str().unwrap()).unwrap();
        assert!(
            state["citations"][0]
                .as_str()
                .unwrap()
                .contains("13:42 復旧作業")
        );
        assert_eq!(state["claims"].as_array().unwrap().len(), 2);
        json!({ "answers": [
            { "name": "q1", "type": "refusal" },
            { "name": "q0", "type": "choice", "choice": "partial", "confidence": 0.8,
              "probabilities": [
                  {"value": "supported", "probability": 0.05},
                  {"value": "partial", "probability": 0.85},
                  {"value": "insufficient", "probability": 0.06},
                  {"value": "contradicted", "probability": 0.04}
              ] }
        ] })
    });
    let output = assess(dir.path(), &endpoint)
        .args([
            "--provider",
            "openai",
            "--api-key-env",
            "ASSESS_TEST_KEY",
            "verify",
            "--record",
            "bar",
        ])
        .output()
        .unwrap();
    // Exits with status 1 because `q1` was refused, AFTER writing `bar.md.asse`!
    let result = output_value(&output, 1);
    worker.join().unwrap();
    assert_eq!(result["passed"], false);
    let bar_asse = AssessmentFile::read(&dir.path().join("bar.md.asse"))
        .unwrap()
        .unwrap();
    assert_eq!(
        bar_asse.decision.as_slice()[0].evidence[0].status,
        DecisionStatus::Assessed
    );
    assert_eq!(
        bar_asse.decision.as_slice()[0].evidence[0].confidence,
        Some(0.8)
    );
    assert_eq!(
        bar_asse.decision.as_slice()[0].evidence[1].status,
        DecisionStatus::Refused
    );

    for provider in ["gemini", "cloudflare"] {
        let (endpoint, worker) = server(1, move |request, input| {
            let (expected_auth, state) = if provider == "gemini" {
                assert_eq!(input["model"], "gemini-decision-1");
                let state = serde_json::from_str(input["input"].as_str().unwrap()).unwrap();
                (("x-goog-api-key", "fixture-key"), state)
            } else {
                assert!(input.get("model").is_none());
                (
                    ("authorization", "Bearer fixture-key"),
                    input["state"].clone(),
                )
            };
            assert!(state["citations"][0].as_str().unwrap().contains("復旧作業"));
            assert!(request.headers().iter().any(|header| {
                header.field.equiv(expected_auth.0) && header.value == expected_auth.1
            }));
            let answer = json!({"answers": {"q0": insufficient()}});
            if provider == "cloudflare" {
                json!({"success": true, "result": answer})
            } else {
                answer
            }
        });
        let endpoint = if provider == "cloudflare" {
            format!("{endpoint}/run/@cf/cloudflare/clef")
        } else {
            endpoint
        };
        let output = assess(dir.path(), &endpoint)
            .args([
                "--provider",
                provider,
                "--api-key-env",
                "ASSESS_TEST_KEY",
                "decision",
                "foo#start",
            ])
            .output()
            .unwrap();
        assert_eq!(
            output_value(&output, 0)["results"][0]["label"],
            "insufficient"
        );
        worker.join().unwrap();
    }
}

#[test]
fn refuses_to_send_confidential_excerpts_to_non_loopback_without_allow_confidential() {
    let dir = tempfile::tempdir().unwrap();
    workspace(dir.path());
    let remote = "http://192.0.2.1/v1/decisions";
    let output = assess(dir.path(), remote)
        .args([
            "--provider",
            "system-one",
            "--model",
            "test-model",
            "verify",
            "--record",
            "foo",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains("confidential excerpts") && stderr.contains("--allow-confidential"),
        "{stderr}"
    );
    assert!(!dir.path().join("foo.asse").exists());
}
