#![allow(clippy::unwrap_used)]

use super::*;

fn adapter(provider: Provider) -> Adapter {
    Adapter {
        connection: Connection {
            provider,
            endpoint: "http://127.0.0.1:1/decisions".into(),
            model: "assessment".into(),
        },
        agent: ureq::Agent::new_with_defaults(),
        auth: None,
    }
}

#[test]
fn provider_defaults_keep_native_connections_and_explicit_deployments_separate() {
    for (provider, endpoint, model) in [
        (
            Provider::Jev,
            Some("https://api.typesafe.ai/v1/systemone"),
            Some("jev-1.14.0"),
        ),
        (
            Provider::Openai,
            Some("https://api.openai.com/v1/decisions"),
            Some("gpt-6-luna"),
        ),
        (
            Provider::Gemini,
            Some("https://generativelanguage.googleapis.com/v1beta/decisions"),
            Some("gemini-decision-1"),
        ),
        (
            Provider::Ollama,
            Some("http://localhost:11434/v1/systemone"),
            Some("nimble"),
        ),
        (
            Provider::Vllm,
            Some("http://localhost:8000/v1/systemone"),
            None,
        ),
        (
            Provider::LlamaCpp,
            Some("http://localhost:8080/v1/systemone"),
            None,
        ),
        (Provider::Foundry, None, None),
        (Provider::AzureOpenai, None, None),
        (Provider::Cloudflare, None, None),
        (Provider::SystemOne, None, None),
    ] {
        assert_eq!(provider.endpoint(), endpoint, "{provider:?}");
        assert_eq!(provider.model(), model, "{provider:?}");
    }
}

#[test]
fn native_auth_headers_follow_the_provider_protocol() {
    const ENV: &str = "EVIDENCE_ASSESS_HEADER_CONTRACT_TOKEN";
    const TOKEN: &str = "credential-for-header-test";
    if !std::env::var(ENV).is_ok_and(|value| value == TOKEN) {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "adapter::tests::native_auth_headers_follow_the_provider_protocol",
                "--nocapture",
            ])
            .env(ENV, TOKEN)
            .output()
            .unwrap();
        let transcript = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && transcript.contains("test result: ok. 1 passed;"),
            "{transcript}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    for (provider, header, value) in [
        (
            Provider::Openai,
            "authorization",
            "Bearer credential-for-header-test",
        ),
        (Provider::Gemini, "x-goog-api-key", TOKEN),
        (Provider::AzureOpenai, "api-key", TOKEN),
        (
            Provider::SystemOne,
            "authorization",
            "Bearer credential-for-header-test",
        ),
    ] {
        let adapter = Adapter::connect(
            Connection {
                provider,
                endpoint: "http://127.0.0.1:1/decisions".into(),
                model: "assessment".into(),
            },
            Some(ENV),
            Duration::from_secs(1),
        )
        .unwrap();
        let (actual_header, actual_value) = adapter.auth.unwrap();
        assert_eq!(actual_header, header, "{provider:?}");
        assert_eq!(actual_value.to_str().unwrap(), value, "{provider:?}");
        assert!(actual_value.is_sensitive(), "{provider:?}");
    }
}

#[test]
fn only_https_configures_the_agent_with_system_roots() {
    let connect = |scheme| {
        Adapter::connect(
            Connection {
                provider: Provider::SystemOne,
                endpoint: format!("{scheme}://127.0.0.1:1/decisions"),
                model: "assessment".into(),
            },
            None,
            Duration::from_secs(1),
        )
    };
    let http = connect("http").unwrap();
    assert!(!matches!(
        http.agent.config().tls_config().root_certs(),
        RootCerts::Specific(_)
    ));

    match connect("https") {
        Ok(https) => {
            assert!(matches!(
                https.agent.config().tls_config().root_certs(),
                RootCerts::Specific(certs) if !certs.is_empty()
            ));
        }
        Err(error) => {
            assert!(
                error
                    .to_string()
                    .contains("could not load system TLS roots")
            );
        }
    }
}

#[test]
fn requests_keep_quoted_excerpts_and_encode_native_question_shapes() {
    let claims = ["The door is open.".into(), "The alarm is armed.".into()];
    let citations = ["The door was found locked.".into()];
    let state = json!({"claims": claims, "citations": citations});
    let labels = ["supported", "partial", "insufficient", "contradicted"];

    for provider in [
        Provider::SystemOne,
        Provider::Cloudflare,
        Provider::Openai,
        Provider::AzureOpenai,
        Provider::Gemini,
    ] {
        let request = adapter(provider).request(&citations, &claims);
        if provider == Provider::Cloudflare {
            assert!(request.get("model").is_none());
        } else {
            assert_eq!(request["model"], "assessment");
        }
        if matches!(
            provider,
            Provider::Openai | Provider::AzureOpenai | Provider::Gemini
        ) {
            let actual: Value = serde_json::from_str(request["input"].as_str().unwrap()).unwrap();
            assert_eq!(actual, state);
            assert!(request.get("state").is_none());
        } else {
            assert_eq!(request["state"], state);
            assert!(request.get("input").is_none());
        }
        let questions = &request["questions"];
        for (i, claim) in claims.iter().enumerate() {
            let name = format!("q{i}");
            let question = if matches!(provider, Provider::Openai | Provider::AzureOpenai) {
                let q = &questions[i];
                assert_eq!(questions.as_array().unwrap().len(), claims.len());
                assert_eq!(q["name"], name);
                let choices = q["choices"].as_array().unwrap();
                assert_eq!(
                    choices
                        .iter()
                        .map(|c| c["value"].as_str().unwrap())
                        .collect::<Vec<_>>(),
                    labels
                );
                q
            } else {
                assert_eq!(questions.as_object().unwrap().len(), claims.len());
                let q = &questions[&name];
                let criteria = q["criteria"].as_object().unwrap();
                assert_eq!(criteria.len(), labels.len());
                assert!(labels.iter().all(|label| criteria[*label].is_string()));
                q
            };
            assert_eq!(question["type"], "choice");
            let instructions = question["instructions"].as_str().unwrap();
            assert!(instructions.contains(&format!("claims[{i}]")));
            assert!(instructions.contains("using only the excerpts"));
            assert!(!instructions.contains(claim));
        }
    }
}

#[test]
fn parses_saved_answers_by_question_and_preserves_only_valid_confidence() {
    let distribution = json!({
        "supported": 0.75, "partial": 0.15, "insufficient": 0.05, "contradicted": 0.05
    });
    let array = distribution
        .as_object()
        .unwrap()
        .iter()
        .map(|(value, p)| json!({"value": value, "probability": p}))
        .collect::<Vec<_>>();
    for (provider, response, confidence) in [
        (
            Provider::Cloudflare,
            json!({"result":{"answers":{
                "q1":{"type":"choice","choice":"supported","probabilities":distribution,"confidence":0.8},
                "q2":{"type":"refusal"}
            }}}),
            Some(0.8),
        ),
        (
            Provider::Openai,
            json!({"answers":[
                {"name":"q2","type":"refusal"},
                {"name":"q1","type":"choice","choice":"supported","probabilities":array,"confidence":1.1}
            ]}),
            None,
        ),
    ] {
        let exchange: Exchange = serde_json::from_value(json!({
            "request": {},
            "response": response
        }))
        .unwrap();
        let adapter = adapter(provider);
        let mut value = json!({"label":"supported","probabilities":distribution});
        if let Some(confidence) = confidence {
            value["confidence"] = json!(confidence);
        }
        assert_eq!(
            adapter.outcome(&exchange, "q1"),
            AssessmentOutcome::Assessed { value }
        );
        assert_eq!(adapter.outcome(&exchange, "q2"), AssessmentOutcome::Refused);
        assert_eq!(
            adapter.outcome(&exchange, "q3"),
            AssessmentOutcome::Failed {
                error: "Decision API omitted the answer for q3".into()
            }
        );
    }
}

#[test]
fn rejects_unusable_answers_with_the_corresponding_reason() {
    let adapter = adapter(Provider::SystemOne);
    for (answer, error) in [
        (json!({"choice":"unknown"}), "an invalid choice"),
        (
            json!({"choice":"supported"}),
            "omitted the choice probabilities",
        ),
        (
            json!({"choice":"supported","probabilities":{
                "supported":0.05,"partial":0.2,"insufficient":0.5,"contradicted":0.25
            }}),
            "invalid choice probabilities",
        ),
        (
            json!({"choice":"supported","probabilities":{
                "supported":0.5,"partial":0.1,"insufficient":0.1,"contradicted":0.1
            }}),
            "invalid choice probabilities",
        ),
    ] {
        let exchange: Exchange = serde_json::from_value(json!({
            "request": {},
            "response": {"answers": {"q0": answer}}
        }))
        .unwrap();
        assert!(matches!(
            adapter.outcome(&exchange, "q0"),
            AssessmentOutcome::Failed { error: actual } if actual.contains(error) && actual.ends_with("q0")
        ));
    }
}

#[test]
fn decision_probabilities_preserve_rounding_and_reject_duplicate_or_incomplete_choices() {
    let rounded = json!({
        "supported": 0.41, "partial": 0.26, "insufficient": 0.16, "contradicted": 0.15
    });
    let exchange: Exchange = serde_json::from_value(json!({
        "request": {},
        "response": {"answers": {"q0": {"choice": "supported", "probabilities": rounded}}}
    }))
    .unwrap();
    assert_eq!(
        adapter(Provider::Gemini).outcome(&exchange, "q0"),
        AssessmentOutcome::Assessed {
            value: json!({"label": "supported", "probabilities": rounded})
        }
    );

    let mut answers = vec![
        json!({"value": "supported", "probability": 0.8}),
        json!({"value": "partial", "probability": 0.1}),
        json!({"value": "insufficient", "probability": 0.05}),
    ];
    let check = |probabilities: &[Value]| {
        let exchange: Exchange = serde_json::from_value(json!({
            "request": {},
            "response": {"answers": [{ "name": "q0", "choice": "supported", "probabilities": probabilities }]}
        })).unwrap();
        assert_eq!(
            adapter(Provider::AzureOpenai).outcome(&exchange, "q0"),
            AssessmentOutcome::Failed {
                error: "Decision API returned invalid choice probabilities for q0".into()
            }
        );
    };
    check(&answers);
    answers.push(json!({"value": "insufficient", "probability": 0.05}));
    check(&answers);
    answers[3] = json!({"value": "contradicted", "probability": -0.05});
    check(&answers);
}
