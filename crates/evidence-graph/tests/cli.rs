//! CLI specification tests for the `evidence-graph` extension.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;
use std::process::Command;

use assert_cmd::prelude::*;
use predicates::prelude::*;
use serde_json::{Value, json};
use tempfile::TempDir;

struct GraphFixture {
    dir: TempDir,
}

impl GraphFixture {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        evidence::Project::init(dir.path()).unwrap();
        Self { dir }
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.dir.path().join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, text).unwrap();
    }

    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_evidence-graph"));
        c.current_dir(self.dir.path()).args(args);
        c
    }

    fn json(&self, args: &[&str]) -> Value {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let output = self.cmd(&all).output().unwrap();
        assert!(
            output.status.success(),
            "evidence-graph {all:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    }
}

#[test]
fn graph_projects_evidence_and_shared_unresolved_references() {
    let p = GraphFixture::new();
    p.write("spec.md", "Peer signoff is required.\n");
    p.write(
        "spec.md.evid",
        r#""$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "spec"

[meta.wiki]
kind = "category"
"#,
    );
    p.write("review.md", "Reviewer approved.\nFollow-up requested.\n");
    p.write(
        "review.md.evid",
        r#""$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "review"

[[evidence]]
id = "first"
at = "lines:1"
from = ["spec#lines:1", "pending"]

[[evidence]]
id = "second"
at = "lines:2"
from = "pending"
"#,
    );

    let graph = &p.json(&[])["graph"];
    let nodes = graph["nodes"].as_array().unwrap();
    let pending: Vec<_> = nodes
        .iter()
        .filter(|node| node["id"] == "pending")
        .collect();
    assert_eq!(pending.len(), 1, "{nodes:?}");
    assert_eq!(pending[0]["labels"], json!(["Unresolved"]));
    assert_eq!(pending[0]["props"], json!({"id": "pending"}));
    let spec = nodes.iter().find(|node| node["id"] == "spec").unwrap();
    assert_eq!(spec["props"]["meta"], json!({"wiki": {"kind": "category"}}));
    let claim = nodes
        .iter()
        .find(|node| node["id"] == "review#claim:first")
        .unwrap();
    assert_eq!(claim["props"]["at"], json!("lines:1"));
    let edges = graph["edges"].as_array().unwrap();
    let citation = edges
        .iter()
        .find(|edge| edge["endpoints"] == json!(["review#claim:first", "spec"]))
        .unwrap();
    assert_eq!(citation["labels"], json!(["CITES"]));
    assert_eq!(citation["directionality"], "->");
    assert_eq!(citation["props"], json!({"ref": "spec", "at": "lines:1"}));
    let pending_from: Vec<_> = edges
        .iter()
        .filter(|edge| edge["endpoints"][1] == "pending")
        .map(|edge| edge["endpoints"][0].as_str().unwrap())
        .collect();
    assert_eq!(pending_from, ["review#claim:first", "review#claim:second"]);

    p.cmd(&[]).assert().success().stdout(concat!(
        "digraph evidence {\n",
        "  \"review\" [label=\"Evidence: review\"];\n",
        "  \"spec\" [label=\"Evidence: spec\"];\n",
        "  \"review#claim:first\" [label=\"Claim: review#claim:first\"];\n",
        "  \"pending\" [label=\"Unresolved: pending\"];\n",
        "  \"review#claim:second\" [label=\"Claim: review#claim:second\"];\n",
        "  \"review\" -> \"review#claim:first\" [label=\"HAS_CLAIM\"];\n",
        "  \"review#claim:first\" -> \"spec\" [label=\"CITES\"];\n",
        "  \"review#claim:first\" -> \"pending\" [label=\"CITES\"];\n",
        "  \"review\" -> \"review#claim:second\" [label=\"HAS_CLAIM\"];\n",
        "  \"review#claim:second\" -> \"pending\" [label=\"CITES\"];\n",
        "}\n",
    ));
}

#[test]
fn graph_projects_typed_values_and_keeps_columns_with_no_matches() {
    let p = GraphFixture::new();
    p.write("note.md", "# Note\n");
    p.write(
        "note.md.evid",
        "\"$schema\" = 'https://evidence-cli.github.io/schemas/v1/evid.schema.json'\nid = 'note'\n[evidence]\nid = 'citation'\nfrom = 'source'\n",
    );
    p.write("source.txt", "A recorded source.\n");
    p.write(
        "source.txt.evid",
        "\"$schema\" = 'https://evidence-cli.github.io/schemas/v1/evid.schema.json'\nid = 'source'\n",
    );

    let query = concat!(
        "MATCH (n:Evidence {id: 'note'}) ",
        "RETURN {yes: true, count: 7, fraction: 0.25, missing: NULL, ",
        "day: DATE('2024-02-29'), moment: LOCAL_DATETIME('2024-02-29T14:15:16')} AS values, n.id",
    );
    assert_eq!(
        p.json(&[query])["graph"],
        json!({
            "nodes": [], "edges": [],
            "result": {
                "columns": ["values", "col1"],
                "rows": [[{"yes": true, "count": 7, "fraction": 0.25,
                    "missing": null, "day": "2024-02-29", "moment": "2024-02-29T14:15:16"}, "note"]]
            }
        })
    );
    let empty = "MATCH (n:Evidence {id: 'note'}) WHERE false RETURN n AS node";
    assert_eq!(
        p.json(&[empty])["graph"],
        json!({
            "nodes": [], "edges": [], "result": {"columns": ["node"], "rows": []}
        })
    );

    p.cmd(&[empty])
        .assert()
        .success()
        .stdout("digraph evidence {\n}\n");
    p.cmd(&["MATCH (n:Evidence) WHERE false RETURN n.id AS id"])
        .assert()
        .success()
        .stdout("id\n");

    let node = "MATCH (n:Evidence {id: 'note'})";
    let raw = p.json(&[node]);
    let nodes = raw["graph"]["nodes"].as_array().unwrap();
    assert_eq!(nodes.len(), 1);
    assert_eq!(nodes[0]["id"], "note");
    assert_eq!(raw["graph"]["edges"], json!([]));

    let raw = p.json(&["MATCH (:Claim)-[:CITES]->(:Evidence)"]);
    let edges = raw["graph"]["edges"].as_array().unwrap();
    assert_eq!(edges.len(), 1);
    assert_eq!(
        edges[0]["endpoints"],
        json!(["note#claim:citation", "source"])
    );
    assert_eq!(edges[0]["labels"], json!(["CITES"]));

    p.cmd(&[&format!("{node} RETURN n AS node")])
        .assert()
        .success()
        .stdout("digraph evidence {\n  \"note\" [label=\"Evidence: note\"];\n}\n");
    p.cmd(&[&format!("{node} RETURN n.id AS id")])
        .assert()
        .success()
        .stdout("id\n\"note\"\n");
}

#[test]
fn graph_queries_productions_claims_and_rejects_mutations() {
    let p = GraphFixture::new();
    p.write(
        "raw.json.evid",
        "\"$schema\" = 'https://evidence-cli.github.io/schemas/v1/evid.schema.json'\nid = 'raw'\n",
    );
    p.write(
        "high.json.evid",
        "\"$schema\" = 'https://evidence-cli.github.io/schemas/v1/evid.schema.json'\nid = 'high'\n[evidence]\nby = 'transform'\nfrom = 'raw'\n[commands.transform]\nrun = ['true']\n",
    );
    p.write("report.md", "Findings.\n");
    p.write(
        "report.md.evid",
        "\"$schema\" = 'https://evidence-cli.github.io/schemas/v1/evid.schema.json'\nid = 'report'\n[evidence]\nid = 'findings'\nat = 'lines:1'\nfrom = 'high'\n",
    );

    let subgraph = p.json(&[
        "MATCH p = (:Evidence {id: 'high'})-[:HAS_COMMAND]->(:Command)-[:INPUT]->(:Evidence {id: 'raw'}) RETURN p",
    ]);
    assert_eq!(subgraph["graph"]["nodes"].as_array().unwrap().len(), 3);
    assert_eq!(subgraph["graph"]["edges"].as_array().unwrap().len(), 2);

    let query = "MATCH (:Evidence {id: 'report'})-[:HAS_CLAIM]->(c:Claim)-[:CITES]->(e:Evidence) WHERE e.id = 'high' RETURN c.id AS claim, e.id AS source";
    assert_eq!(
        p.json(&[query])["graph"]["result"],
        json!({"columns": ["claim", "source"], "rows": [["findings", "high"]]})
    );
    p.cmd(&[query])
        .assert()
        .success()
        .stdout("claim\tsource\n\"findings\"\t\"high\"\n");

    // Mutating GQL is rejected with exit code 2, and --json emits v1 error envelope on stderr.
    p.cmd(&["INSERT (:Evidence)"]).assert().code(2);
    let err_out = p.cmd(&["--json", "INSERT (:Evidence)"]).output().unwrap();
    assert_eq!(err_out.status.code(), Some(2));
    assert!(err_out.stdout.is_empty());
    let err_json: Value = serde_json::from_slice(&err_out.stderr).unwrap();
    assert_eq!(err_json["version"], 1);
    assert!(err_json["error"]["message"].is_string());
}

#[test]
fn graph_is_read_only_and_honors_directory_and_env_json() {
    let p = GraphFixture::new();
    let outside = TempDir::new().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_evidence-graph"))
        .current_dir(outside.path())
        .arg("-C")
        .arg(p.dir.path())
        .env("EVIDENCE_JSON", "true")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let envelope: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(envelope["version"], 1);
    assert_eq!(envelope["graph"]["nodes"], json!([]));
    assert_eq!(
        fs::read_dir(Path::new(p.dir.path()).join(".evidence"))
            .unwrap()
            .count(),
        0,
        "read-only graph must not write into .evidence/"
    );

    // Outside a project reports an error with exit code 2.
    Command::new(env!("CARGO_BIN_EXE_evidence-graph"))
        .current_dir(outside.path())
        .assert()
        .code(2)
        .stderr(predicate::str::contains("error:"));
}
