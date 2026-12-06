#![allow(clippy::expect_used, clippy::unwrap_used)]

use evidence_assess::Assessments;
use std::path::Path;
use std::process::{Command, Output};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use evidence::Project;
use evidence_assess::AssessmentOutcome;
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

#[test]
fn rejects_incomplete_provider_configuration_without_recording_an_assessment() {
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
            .args(["citation-correctness", "foo"])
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
fn rejects_missing_and_malformed_credentials_without_recording_an_assessment() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = workspace(dir.path());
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
                "citation-correctness",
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
    }
    project.reload().unwrap();
    assert!(
        Assessments::new(&project)
            .file(project.pair("foo").unwrap())
            .unwrap()
            .is_none()
    );
}

#[test]
fn rejects_unknown_or_empty_claim_selections_without_recording_an_assessment() {
    let dir = tempfile::tempdir().unwrap();
    workspace(dir.path());
    for (target, error) in [
        ("foo#missing", "unknown claim foo#missing"),
        ("log", "the selected evidence has no claims"),
    ] {
        let output = assess(dir.path(), "http://127.0.0.1:1/decision")
            .args([
                "--provider",
                "system-one",
                "--model",
                "evaluation",
                "citation-correctness",
                target,
            ])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{target}");
        assert!(output.stdout.is_empty(), "{target}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains(error), "{stderr}");
        assert!(!dir.path().join("foo.asse").exists());
        assert!(!dir.path().join("log.md.asse").exists());
    }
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
fn a_real_connection_failure_preserves_each_request_for_replay() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = workspace(dir.path());
    let unavailable = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = unavailable.local_addr().unwrap();
    drop(unavailable);
    let endpoint = format!("http://{addr}/decision");
    let output = assess(dir.path(), &endpoint)
        .args([
            "citation-correctness",
            "--provider",
            "system-one",
            "--model",
            "evaluation",
            "--api-key-env",
            "ASSESS_TEST_KEY",
            "--questions-per-request",
            "1",
            "foo",
            "bar",
        ])
        .output()
        .unwrap();
    let original = output_value(&output, 1);
    let original_id = original["id"].as_str().unwrap();
    let results = original["results"].as_array().unwrap();
    assert_eq!(results.len(), 4);
    for (index, result) in results.iter().enumerate() {
        assert_eq!(result["status"], "failed");
        assert_eq!(result["request"], index);
        assert_eq!(result["question"], "q0");
        assert!(
            result["error"]
                .as_str()
                .unwrap()
                .to_ascii_lowercase()
                .contains("refused"),
            "{result}"
        );
    }
    project.reload().unwrap();
    let pair = project.find("foo").unwrap();
    let listed = assess_cli(dir.path())
        .args(["--json", "show", "foo"])
        .output()
        .unwrap();
    assert!(listed.status.success(), "{listed:?}");
    let listed: serde_json::Value = serde_json::from_slice(&listed.stdout).unwrap();
    assert_eq!(listed["runs"][0]["id"], original_id);
    let shown = assess_cli(dir.path())
        .args(["show", "foo", original_id])
        .output()
        .unwrap();
    assert!(shown.status.success(), "{shown:?}");
    let shown: serde_json::Value = serde_json::from_slice(&shown.stdout).unwrap();
    assert_eq!(shown["results"], original["results"]);

    let archive = Assessments::new(&project)
        .archive(pair, original_id.parse().unwrap())
        .unwrap();
    let requests = archive.exchange["requests"].as_array().unwrap();
    assert_eq!(requests.len(), 4);
    for request in requests {
        assert_eq!(request["request"]["model"], "evaluation");
        assert_eq!(
            request["request"]["questions"].as_object().unwrap().len(),
            1
        );
        assert_eq!(
            request["request"]["state"]["claims"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(request["response"], Value::Null);
        assert_eq!(request["http_status"], Value::Null);
        assert!(!request.to_string().contains("fixture-key"));
    }
    assert_eq!(archive.method.model.as_deref(), Some("evaluation"));

    std::fs::write(dir.path().join("log.md"), "Different source\n").unwrap();
    project.prune_store(true).unwrap();
    let pair = project.find("foo").unwrap();
    for (options, message) in [
        (
            ["--endpoint", &endpoint, "--model", "different"].as_slice(),
            "--model must match the recorded run",
        ),
        (
            &["--endpoint", &endpoint, "--provider", "ollama"],
            "--provider must match the recorded run",
        ),
        (
            &["--endpoint", "http://127.0.0.1:1/other"],
            "set --endpoint to the original endpoint",
        ),
        (&[], "set --endpoint to the original endpoint"),
    ] {
        let bad = assess_cli(dir.path())
            .args(options)
            .args(["replay", "foo", original_id])
            .output()
            .unwrap();
        assert_eq!(bad.status.code(), Some(2), "{options:?}");
        assert!(bad.stdout.is_empty(), "{options:?}");
        let stderr = String::from_utf8(bad.stderr).unwrap();
        assert!(stderr.contains(message), "{stderr}");
    }
    assert_eq!(
        Assessments::new(&project)
            .file(pair)
            .unwrap()
            .unwrap()
            .runs
            .len(),
        1
    );

    let resent = assess_cli(dir.path())
        .args([
            "--endpoint",
            &endpoint,
            "--timeout",
            "5",
            "--api-key-env",
            "ASSESS_TEST_KEY",
            "replay",
            "foo",
            original_id,
        ])
        .output()
        .unwrap();
    assert_eq!(resent.status.code(), Some(1));
    let printed = String::from_utf8(resent.stdout).unwrap();
    let mut lines = printed.lines();
    let replay_id = lines.next().unwrap().strip_prefix("Assessment ").unwrap();
    assert_ne!(replay_id, original_id);
    for result in &archive.results {
        let line = lines.next().unwrap();
        let prefix = format!(
            "{}#{}  failed (",
            result.target.statement.evidence, result.target.claim
        );
        assert!(
            line.starts_with(&prefix) && line.contains("refused"),
            "{line}"
        );
    }
    assert!(lines.next().is_none(), "{printed}");
    let replayed_archive = Assessments::new(&project)
        .archive(pair, replay_id.parse().unwrap())
        .unwrap();
    assert_eq!(replayed_archive.exchange["replay_of"], original_id);
    assert_eq!(
        replayed_archive.exchange["requests"],
        archive.exchange["requests"]
    );
    assert_eq!(replayed_archive.results, archive.results);
}

#[test]
fn https_uses_system_trust_before_reporting_a_refused_local_connection() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = workspace(dir.path());
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("https://{}/decision", listener.local_addr().unwrap());
    drop(listener);
    let mut command = assess(dir.path(), &endpoint);
    for name in ["SSL_CERT_FILE", "SSL_CERT_DIR"] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    let output = command
        .args([
            "citation-correctness",
            "--provider",
            "system-one",
            "--model",
            "evaluation",
            "--api-key-env",
            "ASSESS_TEST_KEY",
            "foo",
        ])
        .output()
        .unwrap();
    project.reload().unwrap();
    let pair = project.find("foo").unwrap();
    if output.status.code() == Some(2) {
        assert!(output.stdout.is_empty());
        assert!(
            String::from_utf8(output.stderr)
                .unwrap()
                .contains("could not load system TLS roots")
        );
        assert!(Assessments::new(&project).file(pair).unwrap().is_none());
        return;
    }

    let result = output_value(&output, 1);
    let evaluations = result["results"].as_array().unwrap();
    assert_eq!(evaluations.len(), 2);
    for evaluation in evaluations {
        assert_eq!(evaluation["status"], "failed");
        assert!(
            evaluation["error"]
                .as_str()
                .unwrap()
                .to_ascii_lowercase()
                .contains("refused")
        );
    }
    let id = result["id"].as_str().unwrap().parse().unwrap();
    let archive = Assessments::new(&project).archive(pair, id).unwrap();
    let requests = archive.exchange["requests"].as_array().unwrap();
    assert_eq!(requests.len(), 2);
    for request in requests {
        assert_eq!(request["request"]["model"], "evaluation");
        assert_eq!(
            request["request"]["questions"].as_object().unwrap().len(),
            1
        );
        assert!(request.get("http_status").is_none());
        assert!(request.get("response").is_none());
    }
}

#[test]
fn batches_across_evidence_and_replays_the_original_inputs_after_pruning() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = workspace(dir.path());
    let (endpoint, worker) = server(4, |_, input| {
        let mut answers = serde_json::Map::new();
        for name in input["questions"].as_object().unwrap().keys() {
            answers.insert(name.clone(), insufficient());
        }
        json!({ "id": "decision-xyz", "model": "fixed-test-model", "answers": answers })
    });
    let output = assess(dir.path(), &endpoint)
        .args([
            "citation-correctness",
            "--provider",
            "system-one",
            "--model",
            "test-model",
            "foo",
            "bar.md.evid",
        ])
        .output()
        .unwrap();
    let first = output_value(&output, 0);
    let id = first["id"].as_str().unwrap();
    assert_eq!(first["results"].as_array().unwrap().len(), 4);

    project.reload().unwrap();
    let foo = project.find("foo").unwrap();
    let bar = project.find("bar").unwrap();
    let foo_record = Assessments::new(&project).file(foo).unwrap().unwrap();
    let bar_record = Assessments::new(&project).file(bar).unwrap().unwrap();
    assert_eq!(foo_record.runs[0].id.to_string(), id);
    assert_eq!(bar_record.runs[0].id.to_string(), id);
    assert_eq!(foo_record.runs[0].results.len(), 2);
    assert_eq!(bar_record.runs[0].results.len(), 2);
    assert!(!dir.path().join("foo.asse").exists());
    assert!(!dir.path().join("bar.md.asse").exists());
    let old = Assessments::new(&project)
        .archive(foo, id.parse().unwrap())
        .unwrap();
    assert_eq!(old.exchange["requests"][0]["request_id"], "request-123");
    assert_eq!(
        old.exchange["requests"][0]["response_model"],
        "fixed-test-model"
    );

    std::fs::write(dir.path().join("log.md"), "new source\n").unwrap();
    std::fs::write(dir.path().join("foo.md"), "new subject\n").unwrap();
    project.prune_store(true).unwrap();
    let replay = assess(dir.path(), &endpoint)
        .args(["replay", "foo", id])
        .output()
        .unwrap();
    let next = output_value(&replay, 0);
    assert_ne!(next["id"], id);
    project.reload().unwrap();
    let foo = project.find("foo").unwrap();
    let bar = project.find("bar").unwrap();
    assert_eq!(
        Assessments::new(&project)
            .file(foo)
            .unwrap()
            .unwrap()
            .runs
            .len(),
        2
    );
    assert_eq!(
        Assessments::new(&project)
            .file(bar)
            .unwrap()
            .unwrap()
            .runs
            .len(),
        2
    );

    let requests = worker.join().unwrap();
    let request_order = |range: std::ops::Range<usize>| {
        let mut sorted = requests[range].to_vec();
        sorted.sort_by_key(|request| request["state"].to_string());
        sorted
    };
    let original = request_order(0..2);
    assert_eq!(original, request_order(2..4));
    let shared = original
        .iter()
        .find(|request| request["questions"].as_object().unwrap().len() == 3)
        .unwrap();
    assert_eq!(
        shared["state"]["citations"][0].as_str().unwrap().trim(),
        "13:42 復旧作業を開始した。"
    );
    let claims = shared["state"]["claims"].as_array().unwrap();
    let claims: Vec<_> = claims
        .iter()
        .map(|claim| claim.as_str().unwrap().trim())
        .collect();
    assert_eq!(
        claims,
        [
            "13:42 に復旧したと報告された。",
            "13:42 に復旧したと報告された。",
            "13:42 に復旧した。",
        ]
    );
    for index in 0..claims.len() {
        let question = &shared["questions"][format!("q{index}")];
        let instructions = question["instructions"].as_str().unwrap();
        assert!(instructions.contains(&format!("`claims[{index}]`")));
        assert!(instructions.contains("`citations`"));
        assert!(!instructions.contains("13:42"));
        assert!(
            question["criteria"]["contradicted"]
                .as_str()
                .unwrap()
                .contains("same subject and conditions")
        );
        assert!(
            question["criteria"]["supported"]
                .as_str()
                .unwrap()
                .contains("No material part is contradicted.")
        );
    }
    assert!(!shared.to_string().contains("13:50"));
}

#[test]
fn openai_matches_answers_by_name_and_records_refusals() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = workspace(dir.path());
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
        assert!(
            input["questions"][1]["instructions"]
                .as_str()
                .unwrap()
                .contains("`claims[1]`")
        );
        assert_eq!(input["questions"][0]["choices"][0]["value"], "supported");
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
            "citation-correctness",
            "--provider",
            "openai",
            "--api-key-env",
            "ASSESS_TEST_KEY",
            "bar",
        ])
        .output()
        .unwrap();
    let result = output_value(&output, 1);
    worker.join().unwrap();
    assert_eq!(
        result["results"][0]["value"]["probabilities"]["partial"],
        0.85
    );
    project.reload().unwrap();
    let record = Assessments::new(&project)
        .file(project.find("bar").unwrap())
        .unwrap()
        .unwrap();
    assert!(matches!(
        record.runs[0].results[1].outcome,
        AssessmentOutcome::Refused
    ));
}

#[test]
fn gemini_and_workers_ai_send_their_native_request_shapes() {
    let dir = tempfile::tempdir().unwrap();
    workspace(dir.path());
    for provider in ["gemini", "cloudflare"] {
        let (endpoint, worker) = server(1, move |request, input| {
            let (expected_auth, state) = if provider == "gemini" {
                assert_eq!(input["model"], "gemini-decision-1");
                assert!(input.get("state").is_none());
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
            assert_eq!(
                state["claims"][0].as_str().unwrap().trim(),
                "13:42 に復旧した。"
            );
            assert!(request.headers().iter().any(|header| {
                header.field.equiv(expected_auth.0) && header.value == expected_auth.1
            }));
            assert!(input["questions"]["q0"]["criteria"]["supported"].is_string());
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
                "citation-correctness",
                "--provider",
                provider,
                "--api-key-env",
                "ASSESS_TEST_KEY",
                "foo#start",
            ])
            .output()
            .unwrap();
        assert_eq!(
            output_value(&output, 0)["results"][0]["value"]["label"],
            "insufficient"
        );
        worker.join().unwrap();
    }
}

#[test]
fn records_missing_or_invalid_distributions_as_failures_and_keeps_the_response() {
    let dir = tempfile::tempdir().unwrap();
    workspace(dir.path());
    let (endpoint, worker) = server(1, |_, _| {
        json!({
            "answers": {
                "q0": {"type": "choice", "choice": "supported"},
                "q1": {"type": "choice", "choice": "supported",
                       "probabilities": {"supported": 0.8, "partial": 0.6, "insufficient": 0.0, "contradicted": 0.0}}
            }
        })
    });
    let output = assess(dir.path(), &endpoint)
        .args([
            "citation-correctness",
            "--provider",
            "system-one",
            "--model",
            "test-model",
            "bar",
        ])
        .output()
        .unwrap();
    let run = output_value(&output, 1);
    worker.join().unwrap();
    for (index, expected) in ["omitted", "invalid"].into_iter().enumerate() {
        let result = &run["results"][index];
        assert_eq!(result["status"], "failed");
        assert!(result["error"].as_str().unwrap().contains(expected));
    }
    let project = Project::open(dir.path()).unwrap();
    let archive = Assessments::new(&project)
        .archive(
            project.find("bar").unwrap(),
            run["id"].as_str().unwrap().parse().unwrap(),
        )
        .unwrap();
    assert_eq!(
        archive.exchange["requests"][0]["response"]["answers"]["q1"]["probabilities"]["supported"],
        0.8
    );
}

#[test]
fn refuses_to_send_confidential_excerpts_to_non_loopback_without_allow_confidential() {
    let dir = tempfile::tempdir().unwrap();
    workspace(dir.path());
    // Default storage is confidential (encrypted); sending to a non-loopback endpoint must fail
    // with exit code 2 before any network request is attempted.
    let remote = "http://192.0.2.1/v1/decisions";
    let output = assess(dir.path(), remote)
        .args([
            "citation-correctness",
            "--provider",
            "system-one",
            "--model",
            "test-model",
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
