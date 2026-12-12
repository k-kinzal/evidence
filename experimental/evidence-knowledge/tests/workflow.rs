#![cfg(unix)]
#![allow(clippy::unwrap_used)]

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use evidence::Extension as _;
use evidence::format::EVID_SCHEMA_URL;
use evidence_knowledge::{Knowledge, Read, Request};
use evidence_reconcile::{Reconcile, ReconcileCycle, ReconcileState, Request as Control, Response};
use serde_json::{Value, json};
use tempfile::TempDir;

const GRAPH: &str = "experimental-graph";
const SOURCE: &str = "Graph facts are grounded in versioned source records.";

struct Fixture {
    tmp: TempDir,
    root: PathBuf,
    state: PathBuf,
}

impl Fixture {
    fn new(provider: &str, encrypted: bool) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = evidence::Project::initialize(&tmp.path().join("work")).unwrap();
        let bin = tmp.path().join("bin");
        fs::create_dir(&bin).unwrap();
        let state = tmp.path().join("state");
        if !encrypted {
            fs::write(
                root.join(".evidence/config.toml"),
                "[store]\nencryption = false\n",
            )
            .unwrap();
        }
        for (id, name) in [("ontology", "ontology.json"), ("source", "notes.txt")] {
            fs::write(
                root.join(format!("{name}.evid")),
                format!("\"$schema\" = \"{EVID_SCHEMA_URL}\"\nid = \"{id}\"\n"),
            )
            .unwrap();
        }
        fs::write(root.join("ontology.json"), r#"{
            "version":1, "label":"Fixture", "classes":{"concept":{"label":"Concept","description":"Test vocabulary"}},
            "predicates":{"relates":{"label":"relates","description":"Connects concepts","domain":["concept"],"range":["concept"]}}
        }"#).unwrap();
        fs::write(root.join("notes.txt"), SOURCE).unwrap();
        fs::write(
            root.join("graph.schema.json"),
            include_str!("../schemas/graph.schema.json"),
        )
        .unwrap();
        let executable = serde_json::to_string(env!("CARGO_BIN_EXE_evidence-knowledge")).unwrap();
        fs::write(root.join("graph.json.evid"), format!(r#"
"$schema" = "{EVID_SCHEMA_URL}"
id = "{GRAPH}"
schema = "graph.schema.json"

[evidence]
by = "extract"
from = {{ ontology = "ontology", source = "source#lines:1" }}

[commands.extract]
run = [{executable}, "generate", "--context", "{{context}}", "--provider", "{provider}", "--model", "fixture-model"]
timeout = "10s"

[commands.extract.env]
PATH = "{}:{{env.PATH}}"
FIXTURE_ROOT = "{}"

[commands.extract.verify]
run = [{executable}, "verify", "{{output}}"]
"#, bin.display(), tmp.path().display())).unwrap();
        let provider_body = if provider == "codex" {
            r#"
while [ "$#" -gt 0 ]; do
    if [ "$1" = "--output-last-message" ]; then
        cp "$FIXTURE_ROOT/reply" "$2"
        exit
    fi
    shift
done
exit 2
"#
        } else {
            r#"
printf '{"is_error":false,"structured_output":'
cat "$FIXTURE_ROOT/reply"
printf '}'
"#
        };
        let script = bin.join(provider);
        fs::write(
            &script,
            format!("#!/bin/sh\ncat > \"$FIXTURE_ROOT/prompt\"\n{provider_body}"),
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
        Self { tmp, root, state }
    }

    fn reply(&self, quote: &str, object: &str) {
        let entity = |id: &str, label: &str| {
            json!({
                "id": id, "class": "concept", "label": label, "definition": quote,
                "aliases": [format!("alias {id}")], "decision": null,
                "sources": [{"input":"source","quote":quote}]
            })
        };
        let reply = json!({
            "entities": [entity("graph", "Graph"), entity("source", "Source")],
            "statements":[{"id":"grounds","subject":"graph","predicate":"relates","object":object,
                "note":null, "valid_from":"2026-11-01", "valid_until":"2026-12-01",
                "sources":[{"input":"source","quote":quote}]}]
        });
        fs::write(self.tmp.path().join("reply"), reply.to_string()).unwrap();
    }

    fn reconcile(&self) -> Daemon {
        self.control(Control::Register {
            path: self.root.clone(),
            sync: false,
        });
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "reconcile_subprocess"])
            .env("KNOWLEDGE_TEST_CONTROLLER", &self.state)
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        Daemon(child)
    }

    fn control(&self, request: Control) -> Response {
        Reconcile::new(&self.state)
            .unwrap()
            .call(&self.root, request)
            .unwrap()
    }

    fn pass(&self) -> ReconcileCycle {
        let start = Instant::now();
        loop {
            if let Response::Project(status) = self.control(Control::Status(self.root.clone()))
                && !status.queued
                && !status.running
                && let Some(pass) = status.last
            {
                return pass;
            }
            assert!(
                start.elapsed() < Duration::from_secs(15),
                "reconciliation did not finish"
            );
            thread::sleep(Duration::from_millis(30));
        }
    }

    fn read(&self, read: Read) -> Value {
        Knowledge
            .call(
                &self.root,
                Request {
                    graph: GRAPH.into(),
                    local: false,
                    read,
                },
            )
            .unwrap()
    }

    fn context(&self, topic: &str, day: &str) -> Value {
        self.read(Read::Context {
            topic: topic.into(),
            as_of: day.parse().unwrap(),
            depth: 1,
            limit: 10,
        })
    }

    fn update(&self) -> evidence::UpdateReport {
        evidence::Project::open(&self.root)
            .unwrap()
            .update(&evidence::UpdateOptions::default())
            .unwrap()
    }

    fn prompt(&self) -> String {
        fs::read_to_string(self.tmp.path().join("prompt")).unwrap()
    }
}

struct Daemon(Child);
impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn reconcile_subprocess() {
    if let Some(dir) = std::env::var_os("KNOWLEDGE_TEST_CONTROLLER") {
        Reconcile::new(Path::new(&dir))
            .unwrap()
            .serve(Duration::from_secs(600))
            .unwrap();
    }
}

#[test]
fn reconcile_regenerates_and_keeps_the_previous_graph_on_rejection() {
    let fixture = Fixture::new("codex", false);
    fs::write(
        fixture.root.join("notes.txt"),
        format!("{SOURCE}\nOutside the selected range.\n"),
    )
    .unwrap();
    fixture.reply(SOURCE, "source");
    let _daemon = fixture.reconcile();
    let created = fixture.pass();
    assert!(
        matches!(created.state, ReconcileState::Current),
        "{created:?}"
    );
    assert_eq!(created.runs, 1);
    assert!(fixture.prompt().contains(SOURCE));
    assert!(!fixture.prompt().contains("Outside the selected range"));

    let queried = fixture.context("alias graph", "2026-11-30");
    assert_eq!(queried["result"]["seeds"], json!(["graph"]));
    assert_eq!(queried["result"]["statements"][0]["id"], "grounds");
    let trace = &queried["result"]["statements"][0]["evidence"][0];
    assert_eq!(trace["state"], "matched");
    assert_eq!(trace["sources"][0]["excerpt"]["text"], SOURCE);
    assert!(trace["sources"][0]["pinned_snapshot"].is_string());
    assert_eq!(
        fixture.context("Graph", "2026-12-01")["result"]["statements"],
        json!([])
    );

    let changed = "Updated graph facts are grounded in a new source snapshot.";
    fixture.reply(changed, "source");
    fs::write(fixture.root.join("notes.txt"), changed).unwrap();
    fixture.control(Control::Trigger(fixture.root.clone()));
    let regenerated = fixture.pass();
    assert!(
        matches!(regenerated.state, ReconcileState::Current),
        "{regenerated:?}"
    );
    assert_eq!(regenerated.runs, 1);
    let new_graph = fixture.context("graph", "2026-11-30");
    assert_ne!(queried["snapshot"], new_graph["snapshot"]);
    let history = fixture.read(Read::History { limit: 10 });
    assert!(history["result"]["versions"].as_array().unwrap().len() >= 2);

    let bad = "The next source version cannot be adopted.";
    fixture.reply(bad, "invented-entity");
    fs::write(fixture.root.join("notes.txt"), bad).unwrap();
    fixture.control(Control::Trigger(fixture.root.clone()));
    let rejected = fixture.pass();
    assert!(
        matches!(rejected.state, ReconcileState::Failed),
        "{rejected:?}"
    );
    let preserved = fixture.context("graph", "2026-11-30");
    assert_eq!(preserved["snapshot"], new_graph["snapshot"]);
    assert_eq!(preserved["currency"], "failed");
    assert_eq!(
        preserved["result"]["statements"][0]["evidence"][0]["state"],
        "broken"
    );
    assert_eq!(
        preserved["result"]["statements"][0]["evidence"][0]["sources"][0]["excerpt"]["text"],
        changed
    );
}

#[test]
fn claude_structured_output_and_fabricated_quotes() {
    let fixture = Fixture::new("claude", false);
    fixture.reply("This is not in the captured source.", "source");
    let bad = fixture.update();
    assert!(bad.has_failures(), "{bad:?}");
    assert!(!fixture.root.join("graph.json").exists());
    fixture.reply(SOURCE, "source");
    assert!(fixture.update().runs.is_empty());
    let good = evidence::Project::open(&fixture.root)
        .unwrap()
        .update(&evidence::UpdateOptions {
            targets: vec![GRAPH.into()],
            ..Default::default()
        })
        .unwrap();
    assert!(!good.has_failures(), "{good:?}");
    assert_eq!(fixture.read(Read::Check)["result"]["entities"], 2);
}

#[test]
fn refuses_nonpublic_inputs_before_starting_the_provider() {
    let fixture = Fixture::new("claude", true);
    fixture.reply(SOURCE, "source");
    let failed = fixture.update();
    assert!(failed.has_failures(), "{failed:?}");
    assert!(!fixture.tmp.path().join("prompt").exists());
    assert!(!fixture.root.join("graph.json").exists());
}

#[test]
fn confidential_graphs_require_explicit_local_access() {
    let fixture = Fixture::new("claude", true);
    let ontology: Value =
        serde_json::from_str(&fs::read_to_string(fixture.root.join("ontology.json")).unwrap())
            .unwrap();
    fs::write(
        fixture.root.join("graph.json"),
        json!({"version": 1, "ontology": ontology, "entities": {}, "statements": {}}).to_string(),
    )
    .unwrap();
    fs::write(
        fixture.root.join("graph.json.evid"),
        format!(
            r#"
"$schema" = "{EVID_SCHEMA_URL}"
id = "{GRAPH}"

[[evidence]]
id = "ontology"
at = "json:/ontology"
from = ["ontology"]
"#
        ),
    )
    .unwrap();
    let request = |local| Request {
        graph: GRAPH.into(),
        local,
        read: Read::Ontology,
    };
    assert!(Knowledge.call(&fixture.root, request(false)).is_err());
    let result = Knowledge.call(&fixture.root, request(true)).unwrap();
    assert_eq!(result["access"], "local");
    assert_eq!(result["result"]["ontology"], ontology);
}

#[test]
fn schemas_match_the_public_commands() {
    for (kind, stored) in [
        ("graph", include_str!("../schemas/graph.schema.json")),
        ("ontology", include_str!("../schemas/ontology.schema.json")),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_evidence-knowledge"))
            .args(["schema", kind])
            .output()
            .unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout, stored.as_bytes());
    }
}
