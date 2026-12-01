//! End-to-end tests of the `evidence` binary on temporary projects. Evidence files run
//! ordinary programs (`cp`, `jq`), as in real projects.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use assert_cmd::Command;
use assert_fs::TempDir;
use assert_fs::prelude::*;
use predicates::prelude::*;
use serde_json::Value;

struct Project {
    dir: TempDir,
    config: TempDir,
}

impl Project {
    fn new() -> Self {
        let p = Self {
            dir: TempDir::new().unwrap(),
            config: TempDir::new().unwrap(),
        };
        p.cmd(&["init"]).assert().success();
        p
    }

    /// `evidence` in the project, isolated from the user's global configuration.
    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::cargo_bin("evidence").unwrap();
        c.current_dir(self.dir.path())
            .env("EVIDENCE_CONFIG_DIR", self.config.path())
            .env_remove("XDG_CONFIG_HOME")
            .env("NO_COLOR", "1")
            .args(args);
        c
    }

    fn json(&self, args: &[&str]) -> Value {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let out = self.cmd(&all).output().unwrap();
        serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stdout)))
    }

    fn stdout(&self, args: &[&str]) -> String {
        let out = self.cmd(args).output().unwrap();
        String::from_utf8(out.stdout).unwrap()
    }

    fn write(&self, rel: &str, text: &str) {
        self.dir.child(rel).write_str(text).unwrap();
    }

    fn open(&self) -> evidence_client::core::Project {
        evidence_client::core::Project::open(self.dir.path()).unwrap()
    }

    fn pin(&self, targets: &[&str]) {
        let report = self
            .open()
            .pin(&evidence_client::core::PinOptions {
                targets: targets.iter().map(|target| (*target).to_owned()).collect(),
                ..evidence_client::core::PinOptions::default()
            })
            .unwrap();
        assert!(report.recorded, "{report:?}");
    }

    fn source(&self, path: &str, id: &str, origin: &str, interval: Option<&str>) {
        let interval = interval.map_or_else(String::new, |value| format!("interval = {value:?}\n"));
        let command = serde_json::json!(["cp", origin, "{output}"]);
        self.write(&format!("{path}.evid"), &format!(
            "version = 2\nid = {id:?}\n[[productions]]\nname = \"fetch\"\nacquisition = true\nwrites = [\"subject\"]\n{interval}run = {command}\n"
        ));
    }

    fn pipeline(&self) {
        self.write(
            "upstream.json",
            r#"[{"id":"CVE-1","severity":"high"},{"id":"CVE-2","severity":"low"}]"#,
        );
        self.source("raw.json", "raw", "upstream.json", Some("6h"));
        self.write(
            "high.json.evid",
            r#"version = 2
id = "high"
[[productions]]
name = "transform"
writes = ["subject"]
inputs = ["raw"]
stdout = true
run = ["jq", '[.[] | select(.severity == "high")]', "{input.raw}"]
"#,
        );
        self.write(
            "report.md",
            "# Report\n\n## Findings\n\nCVE-1 is high.\n\nUnbacked.\n",
        );
        self.write(
            "report.md.evid",
            "version = 2\nid = \"report\"\n\n[[claims]]\nid = \"findings\"\nselect = { heading = \"## Findings\" }\nevidence = [\"high\"]\n",
        );
    }
}

#[test]
fn extensions_receive_the_selected_directory_arguments_and_exit_status() {
    use std::os::unix::fs::{PermissionsExt as _, symlink};

    let project = Project::new();
    project.write("docs/first file.txt", "selected contents\n");
    project.write("docs/other.txt", "different contents\n");
    project.write("first file.txt", "wrong directory\n");
    let path = project.dir.path().join("extensions");
    std::fs::create_dir(&path).unwrap();
    symlink("/bin/cat", path.join("evidence-read")).unwrap();
    symlink("/usr/bin/cmp", path.join("evidence-compare")).unwrap();
    symlink("/bin/cat", path.join("evidence-contains space")).unwrap();
    symlink("/bin/cat", path.join("evidence-contains\\backslash")).unwrap();
    std::fs::create_dir(path.join("evidence-directory")).unwrap();
    std::fs::write(path.join("evidence-disabled"), "not executable").unwrap();
    std::fs::set_permissions(
        path.join("evidence-disabled"),
        std::fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    project
        .cmd(&["--list-cmds"])
        .env("PATH", &path)
        .assert()
        .success()
        .stdout(predicate::str::contains("\ncompare\n"))
        .stdout(predicate::str::contains("\nread\n"))
        .stdout(predicate::str::contains("\ndisabled\n").not())
        .stdout(predicate::str::contains("\ndirectory\n").not())
        .stdout(predicate::str::contains("contains space").not())
        .stdout(predicate::str::contains("contains\\backslash").not());
    project
        .cmd(&["--list-cmds=builtins"])
        .env("PATH", &path)
        .assert()
        .success()
        .stdout(predicate::str::contains("\nupdate\n"))
        .stdout(predicate::str::contains("\ncompare\n").not());
    project
        .cmd(&["config", "--list-cmds"])
        .env("PATH", &path)
        .assert()
        .success()
        .stdout("get\nlist\npath\nset\n");
    project
        .cmd(&["-C", "docs", "read", "first file.txt"])
        .env("PATH", &path)
        .assert()
        .success()
        .stdout("selected contents\n");
    project
        .cmd(&["-C", "docs", "compare", "-s", "first file.txt", "other.txt"])
        .env("PATH", &path)
        .assert()
        .code(1)
        .stdout("");
    project
        .cmd(&["missing-extension"])
        .env("PATH", &path)
        .assert()
        .code(2)
        .stderr(predicate::str::contains("cannot run extension"));
    project
        .cmd(&["bad/name"])
        .env("PATH", &path)
        .assert()
        .code(2)
        .stderr(predicate::str::contains("invalid extension name: bad/name"));
    project
        .cmd(&["config", "set", "--completion-helper"])
        .assert()
        .success()
        .stdout(predicate::str::contains("--local"));
}

/// Replaces snapshot ids and timestamps so output can be snapshot-tested.
fn redact(text: &str) -> String {
    let mut out = String::new();
    for word in text.split_inclusive(|c: char| c.is_whitespace() || c == '"') {
        if let Some(rest) = word.strip_prefix("sha256:") {
            let tail: String = rest.chars().skip_while(char::is_ascii_hexdigit).collect();
            out.push_str("sha256:[id]");
            out.push_str(&tail);
        } else {
            out.push_str(word);
        }
    }
    out
}

#[test]
fn help_lists_builtin_commands() {
    let p = Project::new();
    let text = p.stdout(&["--help"]);
    let commands: Vec<_> = text
        .split_once("Commands:\n")
        .unwrap()
        .1
        .lines()
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    assert_eq!(
        commands,
        [
            "init", "clone", "push", "branch", "switch", "merge", "resolve", "revert", "log",
            "diff", "gc", "update", "status", "graph", "config"
        ]
    );
    p.cmd(&["update", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("--pin"));
}

#[test]
fn init_and_read_only_commands_need_only_the_project_marker() {
    let p = Project::new();
    p.cmd(&["status"])
        .assert()
        .success()
        .stdout("Everything is up to date.\n");
    p.cmd(&["graph"]).assert().success();
    p.cmd(&["update", "--dry-run"]).assert().success();
    assert_eq!(
        std::fs::read_dir(p.dir.path().join(".evidence"))
            .unwrap()
            .count(),
        0
    );
}

#[test]
fn status_combines_unhealthy_pairs_and_definition_diagnostics() {
    let p = Project::new();
    p.write(
        "invalid-version.md.evid",
        "version = 3\nid = \"invalid-version\"\n",
    );
    p.write("broken.md.evid", "version = 2\nid = [\n");
    p.write("healthy.md", "content\n");
    p.write("healthy.md.evid", "version = 2\nid = \"healthy\"\n");
    p.write("missing.md.evid", "version = 2\nid = \"missing\"\n");
    p.write(".evidence/config.toml", "[store]\nencryption = \"wrong\"\n");
    let status = p.json(&["status"]);
    assert_eq!(status["version"], 1);
    assert_eq!(status["status"]["pairs"].as_array().unwrap().len(), 1);
    assert_eq!(status["status"]["pairs"][0]["id"], "missing");
    let diagnostics = status["status"]["diagnostics"].as_array().unwrap();
    for path in [
        "invalid-version.md.evid",
        "broken.md.evid",
        "missing.md.evid",
        ".evidence/config.toml",
    ] {
        assert!(
            diagnostics.iter().any(|d| d["file"] == path),
            "{path}: {diagnostics:?}"
        );
    }
    let text = p.stdout(&["--color", "always", "status"]);
    assert!(
        text.contains("\x1b[31mmissing \x1b[0m missing  missing.md"),
        "{text}"
    );
    assert!(text.contains("\x1b[31merror\x1b[0m["), "{text}");
    assert!(text.contains(" broken.md.evid:"), "{text}");
    assert!(text.contains(".evidence/config.toml"), "{text}");
    let plain = p.stdout(&["--color", "never", "status"]);
    assert!(!plain.contains('\x1b'));
    assert!(plain.contains("missing  missing  missing.md"), "{plain}");
}

#[test]
fn update_reports_invalid_definitions_without_stopping_valid_productions() {
    let p = Project::new();
    p.write("broken/subject.txt", "original\n");
    p.write(
        "broken/subject.txt.evid",
        r#"version = 2
id = "broken"
[[productions]]
name = "build"
run = ["cat", "{wrong}"]
stdout = true
writes = ["subject"]
"#,
    );

    p.cmd(&["update", "--offline"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains(
            "error[placeholder] broken/subject.txt.evid",
        ))
        .stdout(predicate::str::contains("Everything is up to date.").not());
    for target in ["broken/subject.txt.evid", "broken/subject.txt", "broken"] {
        let output = p
            .cmd(&["--json", "update", "--offline", "--dry-run", target])
            .assert()
            .code(1);
        let report: Value = serde_json::from_slice(&output.get_output().stdout).unwrap();
        assert_eq!(report["update"]["diagnostics"][0]["code"], "placeholder");
        assert_eq!(report["update"]["runs"], serde_json::json!([]));
    }

    p.write(
        "valid.txt.evid",
        r#"version = 2
id = "valid"
[[productions]]
name = "build"
run = ["printf", "generated"]
stdout = true
writes = ["subject"]
"#,
    );
    p.cmd(&["update", "--offline", "--dry-run", "valid"])
        .assert()
        .success()
        .stdout(predicate::str::contains("would run valid/build"));
    let output = p.cmd(&["--json", "update", "--offline"]).assert().code(1);
    let report: Value = serde_json::from_slice(&output.get_output().stdout).unwrap();
    let update = &report["update"];
    assert_eq!(update["diagnostics"][0]["severity"], "error");
    assert_eq!(update["diagnostics"][0]["file"], "broken/subject.txt.evid");
    assert_eq!(update["runs"].as_array().unwrap().len(), 1);
    assert_eq!(update["runs"][0]["id"], "valid");
    assert_eq!(update["runs"][0]["status"], "changed");
    p.dir.child("broken/subject.txt").assert("original\n");
    p.dir.child("valid.txt").assert("generated");
}

#[test]
fn production_timeout_stops_descendants_and_keeps_the_adopted_subject() {
    let p = Project::new();
    for id in ["waiting", "exited"] {
        p.write(
            &format!("{id}.txt.evid"),
            &format!(
                "version = 2\nid = {id:?}\n[[productions]]\nname = \"build\"\nrun = [\"printf\", \"accepted\"]\nstdout = true\nwrites = [\"subject\"]\n"
            ),
        );
    }
    p.cmd(&["update", "--offline"]).assert().success();
    for (id, tail) in [("waiting", "wait"), ("exited", "exit 0")] {
        p.write(
            &format!("{id}.txt.evid"),
            &format!(
                r#"version = 2
id = {id:?}
[[productions]]
name = "build"
run = ["sh", "-c", "printf replacement; (touch {id}-started; sleep 2; touch {id}-finished) & {tail}"]
stdout = true
writes = ["subject"]
timeout = "500ms"
"#,
            ),
        );
    }

    let output = p
        .cmd(&["--json", "update", "--offline", "--jobs", "2"])
        .assert()
        .code(1);
    let report: Value = serde_json::from_slice(&output.get_output().stdout).unwrap();
    let runs = report["update"]["runs"].as_array().unwrap();
    assert_eq!(runs.len(), 2);
    for run in runs {
        assert_eq!(run["status"], "failed");
        assert!(
            run["message"]
                .as_str()
                .unwrap()
                .contains("did not finish within")
        );
        assert!(run.get("content").is_none());
    }
    std::thread::sleep(std::time::Duration::from_secs(2));
    for id in ["waiting", "exited"] {
        p.dir
            .child(format!("{id}-started"))
            .assert(predicate::path::exists());
        p.dir
            .child(format!("{id}-finished"))
            .assert(predicate::path::missing());
        p.dir.child(format!("{id}.txt")).assert("accepted");
    }
}

#[test]
fn outside_a_project_is_a_usage_error() {
    let dir = TempDir::new().unwrap();
    Command::cargo_bin("evidence")
        .unwrap()
        .current_dir(dir.path())
        .arg("status")
        .assert()
        .code(2)
        .stderr(predicate::str::contains("evidence init"));
}

#[test]
fn update_status_and_impact() {
    let p = Project::new();
    p.pipeline();

    let dry = p.json(&["update", "--dry-run"]);
    let ids: Vec<_> = dry["update"]["runs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["raw", "high"]);
    assert!(
        !p.dir.child("raw.json").exists(),
        "dry-run must not run anything"
    );
    p.cmd(&["update", "--dry-run"])
        .assert()
        .success()
        .stdout(predicate::str::contains("would run raw/fetch"))
        .stdout(predicate::str::contains("would run high/transform"));
    assert!(!p.dir.child("raw.json").exists());

    let out = p.stdout(&["update"]);
    insta::assert_snapshot!("update_first_run", redact(&out));

    let status = p.json(&["status"]);
    assert_eq!(status["status"]["pairs"][0]["id"], "report");
    assert_eq!(status["status"]["pairs"][0]["health"], "stale");

    p.pin(&["report"]);
    p.cmd(&["status"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "local-only  raw  the acquisition has no reconstruction command\n",
        ));

    let subgraph = p.json(&["graph",
        "MATCH p = (:Evidence {id: 'high'})-[:HAS_PRODUCTION]->(:Production)-[:INPUT]->(:Evidence {id: 'raw'}) RETURN p"
    ]);
    assert_eq!(subgraph["graph"]["nodes"].as_array().unwrap().len(), 3);
    assert_eq!(subgraph["graph"]["edges"].as_array().unwrap().len(), 2);
    let query = "MATCH (:Evidence {id: 'report'})-[:HAS_CLAIM]->(c:Claim)-[:CITES]->(e:Evidence) WHERE e.id = 'high' RETURN c.id AS claim, e.id AS source";
    assert_eq!(
        p.json(&["graph", query])["graph"]["result"],
        serde_json::json!({"columns": ["claim", "source"], "rows": [["findings", "high"]]})
    );
    p.cmd(&["graph", query])
        .assert()
        .success()
        .stdout("claim\tsource\n\"findings\"\t\"high\"\n");
    let raw = p.json(&["graph", "MATCH (:Claim)-[:CITES]->(:Evidence)"]);
    assert_eq!(raw["graph"]["nodes"].as_array().unwrap().len(), 2);
    assert_eq!(raw["graph"]["edges"].as_array().unwrap().len(), 1);
    p.cmd(&["graph", "INSERT (:Evidence)"]).assert().code(2);

    p.write(
        "upstream.json",
        r#"[{"id":"CVE-1","severity":"high","fixed":true}]"#,
    );
    let report = p.json(&["update", "raw.json"]);
    assert_eq!(report["update"]["affected"], serde_json::json!(["report"]));
    let status = p.json(&["status"]);
    assert_eq!(status["status"]["pairs"].as_array().unwrap().len(), 1);
    assert_eq!(status["status"]["pairs"][0]["health"], "stale");
}

#[test]
fn verbosity_and_the_log_filter_keep_update_messages_on_stderr() {
    let p = Project::new();
    p.write("upstream.txt", "recorded payload\n");
    p.source("notes.txt", "notes", "upstream.txt", None);

    p.cmd(&["update", "--dry-run"])
        .env_remove("EVIDENCE_LOG")
        .assert()
        .success()
        .stderr("")
        .stdout(predicate::str::contains("would run notes/fetch"));
    p.cmd(&["-v", "update", "--dry-run"])
        .env_remove("EVIDENCE_LOG")
        .assert()
        .success()
        .stderr(predicate::str::contains("planned"))
        .stdout(predicate::str::contains("would run notes/fetch"));
    assert!(!p.dir.child("notes.txt").exists());

    p.cmd(&["-v", "update"])
        .env_remove("EVIDENCE_LOG")
        .assert()
        .success()
        .stderr(predicate::str::contains("running"));
    assert_eq!(read(&p, "notes.txt"), "recorded payload\n");

    for (flags, filter, debug, trace) in [
        ("-v", None, false, false),
        ("-vv", None, true, false),
        ("-vvv", None, true, true),
        ("-vv", Some("warn"), false, false),
        ("-v", Some("debug"), true, false),
    ] {
        let mut command = p.cmd(&[flags, "--json", "update", "--dry-run"]);
        match filter {
            Some(value) => command.env("EVIDENCE_LOG", value),
            None => command.env_remove("EVIDENCE_LOG"),
        };
        let output = command.assert().success();
        let log = String::from_utf8_lossy(&output.get_output().stderr);
        assert_eq!(
            log.lines().any(|line| line.starts_with("TRACE ")),
            trace,
            "{flags} {filter:?}: {log}"
        );
        if debug {
            assert!(log.contains("up to date"), "{flags} {filter:?}: {log}");
        } else {
            assert!(log.is_empty(), "{flags} {filter:?}: {log}");
        }
        let json: Value = serde_json::from_slice(&output.get_output().stdout).unwrap();
        assert_eq!(json["update"]["dry_run"], true);
        assert_eq!(json["update"]["runs"], serde_json::json!([]));
    }
}

#[test]
fn graph_projects_evidence_and_shared_unresolved_references() {
    let p = Project::new();
    p.write("spec.md", "Peer signoff is required.\n");
    p.write(
        "spec.md.evid",
        r#"version = 2
id = "spec"

[[extensions.assess.requirements]]
id = "signoff"
select = { lines = "1" }
note = "Peer signoff"

[extensions.wiki]
kind = "category"
"#,
    );
    p.write("review.md", "Reviewer approved.\nFollow-up requested.\n");
    p.write(
        "review.md.evid",
        r#"version = 2
id = "review"

[[claims]]
id = "first"
select = { lines = "1" }
evidence = [{ ref = "spec", select = { lines = "1" }, extensions = { assess = { satisfies = "signoff" } } }, "pending"]
extensions = { assess = { broad = "A namespaced explanation." } }

[[claims]]
id = "second"
select = { lines = "2" }
evidence = ["pending"]
"#,
    );
    let graph = &p.json(&["graph"])["graph"];
    let nodes = graph["nodes"].as_array().unwrap();
    let pending: Vec<_> = nodes
        .iter()
        .filter(|node| node["id"] == "pending")
        .collect();
    assert_eq!(pending.len(), 1, "{nodes:?}");
    assert_eq!(pending[0]["labels"], serde_json::json!(["Unresolved"]));
    assert_eq!(pending[0]["props"], serde_json::json!({"id": "pending"}));
    assert!(
        nodes
            .iter()
            .all(|node| node["id"] != "spec#requirement:signoff")
    );
    let spec = nodes.iter().find(|node| node["id"] == "spec").unwrap();
    for key in ["requirements", "extensions", "wiki"] {
        assert!(spec["props"].get(key).is_none(), "{spec:?}");
    }
    let claim = nodes
        .iter()
        .find(|node| node["id"] == "review#claim:first")
        .unwrap();
    for key in ["broad", "extensions"] {
        assert!(claim["props"].get(key).is_none(), "{claim:?}");
    }
    let edges = graph["edges"].as_array().unwrap();
    let citation = edges
        .iter()
        .find(|edge| edge["endpoints"] == serde_json::json!(["review#claim:first", "spec"]))
        .unwrap();
    assert_eq!(citation["labels"], serde_json::json!(["CITES"]));
    assert_eq!(citation["directionality"], "->");
    assert_eq!(
        citation["props"],
        serde_json::json!({
            "ref": "spec", "select": {"lines": "1"}
        })
    );
    let pending_from: Vec<_> = edges
        .iter()
        .filter(|edge| edge["endpoints"][1] == "pending")
        .map(|edge| edge["endpoints"][0].as_str().unwrap())
        .collect();
    assert_eq!(pending_from, ["review#claim:first", "review#claim:second"]);

    p.cmd(&["graph"]).assert().success().stdout(concat!(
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
    let p = Project::new();
    p.write("note.md", "# Note\n");
    p.write(
        "note.md.evid",
        "version = 2\nid = 'note'\n[[claims]]\nid = 'citation'\nselect = { whole = true }\nevidence = ['source']\n",
    );
    p.write("source.txt", "A recorded source.\n");
    p.write("source.txt.evid", "version = 2\nid = 'source'\n");
    let query = concat!(
        "MATCH (n:Evidence {id: 'note'}) ",
        "RETURN {yes: true, count: 7, fraction: 0.25, missing: NULL, ",
        "day: DATE('2024-02-29'), moment: LOCAL_DATETIME('2024-02-29T14:15:16')} AS values, n.id",
    );
    assert_eq!(
        p.json(&["graph", query])["graph"],
        serde_json::json!({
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
        p.json(&["graph", empty])["graph"],
        serde_json::json!({
            "nodes": [], "edges": [], "result": {"columns": ["node"], "rows": []}
        })
    );

    let node = "MATCH (n:Evidence {id: 'note'})";
    let raw = p.json(&["graph", node]);
    let nodes = raw["graph"]["nodes"].as_array().unwrap();
    assert_eq!(nodes.len(), 1);
    assert_eq!(nodes[0]["id"], "note");
    assert_eq!(raw["graph"]["edges"], serde_json::json!([]));

    let raw = p.json(&["graph", "MATCH (:Claim)-[:CITES]->(:Evidence)"]);
    let edges = raw["graph"]["edges"].as_array().unwrap();
    assert_eq!(edges.len(), 1);
    assert_eq!(
        edges[0]["endpoints"],
        serde_json::json!(["note#claim:citation", "source"])
    );
    assert_eq!(edges[0]["labels"], serde_json::json!(["CITES"]));

    p.cmd(&["graph", &format!("{node} RETURN n AS node")])
        .assert()
        .success()
        .stdout("digraph evidence {\n  \"note\" [label=\"Evidence: note\"];\n}\n");
    p.cmd(&["graph", &format!("{node} RETURN n.id AS id")])
        .assert()
        .success()
        .stdout("id\n\"note\"\n");
}

#[test]
fn failed_runs_exit_non_zero_and_keep_the_last_good_subject() {
    let p = Project::new();
    p.pipeline();
    p.cmd(&["update"]).assert().success();
    p.write("upstream.json", "not json");
    p.cmd(&["update", "--force"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("failed"));
    assert!(
        std::fs::read_to_string(p.dir.child("high.json").path())
            .unwrap()
            .contains("CVE-1")
    );
    // --force selects `high` too; it re-runs on the last good input and is unchanged.
    let project = p.open();
    assert_eq!(project.history("high").unwrap()[1].status, "unchanged");
    assert_eq!(project.history("raw").unwrap()[1].status, "failed");
}

#[test]
fn config_layers_show_their_origin() {
    let p = Project::new();
    p.cmd(&["config", "set", "execution.jobs", "3"])
        .assert()
        .success();
    p.cmd(&["config", "set", "--local", "user.name", "tester"])
        .assert()
        .success();
    p.cmd(&["config", "set", "--global", "execution.jobs", "9"])
        .assert()
        .success();
    assert_eq!(
        p.stdout(&["config", "get", "execution.jobs"]),
        "3\n",
        "project overrides global"
    );
    let list = p.stdout(&["config", "list", "--show-origin"]);
    assert!(list.contains("user.name = \"tester\"  # local"), "{list}");
    let out = p
        .cmd(&["config", "get", "execution.jobs"])
        .env("EVIDENCE_EXECUTION__JOBS", "5")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "5\n",
        "environment overrides files"
    );
    let config = read(&p, ".evidence/config.toml");
    p.cmd(&["config", "set", "execution.jobs", "\"many\""])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("invalid type"));
    assert_eq!(read(&p, ".evidence/config.toml"), config);

    p.cmd(&["config", "set", "execution.jobs.limit", "2"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("`jobs` is not a table"));
    assert_eq!(read(&p, ".evidence/config.toml"), config);
}

#[test]
fn configuration_paths_and_values_reflect_the_selected_directory_and_layer() {
    let p = Project::new();
    let outside = TempDir::new().unwrap();
    let root = p.dir.path().canonicalize().unwrap();
    p.cmd(&["config", "set", "execution.jobs", "2"])
        .current_dir(outside.path())
        .assert()
        .code(2)
        .stderr(predicate::str::contains("not inside an evidence project"));
    p.cmd(&["config", "set", "--global", "execution.jobs", "7"])
        .current_dir(outside.path())
        .assert()
        .success()
        .stdout(format!(
            "Set execution.jobs in {}\n",
            p.config.path().join("config.toml").display()
        ));
    p.cmd(&["config", "get", "execution.jobs"])
        .current_dir(outside.path())
        .assert()
        .success()
        .stdout("7\n");
    p.cmd(&["config", "get", "unknown.value"])
        .assert()
        .code(1)
        .stdout("");
    p.cmd(&["-C", "missing-directory", "status"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "cannot use directory missing-directory",
        ));
    p.cmd(&[
        "-C",
        root.to_str().unwrap(),
        "config",
        "set",
        "execution.jobs",
        "3",
    ])
    .current_dir(outside.path())
    .assert()
    .success();
    let changed = p.json(&["config", "set", "execution.jobs", "3"]);
    assert_eq!(changed["config"]["key"], "execution.jobs");
    assert_eq!(p.json(&["config", "get", "execution.jobs"])["value"], 3);
    let project_config = root.join(".evidence/config.toml");
    let origin = format!("project ({})", project_config.display());
    assert!(
        p.json(&["config", "list"])["config"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["key"] == "execution.jobs"
                && entry["value"] == 3
                && entry["origin"] == origin)
    );
    p.cmd(&["config", "list"])
        .assert()
        .success()
        .stdout(predicate::str::contains("execution.jobs = 3\n"));
    let paths = p.json(&["config", "path"]);
    let paths = paths["files"].as_array().unwrap();
    for (layer, path, exists) in [
        ("global", p.config.path().join("config.toml"), true),
        ("project", project_config, true),
        ("local", root.join(".evidence/config.local.toml"), false),
    ] {
        assert!(
            paths.iter().any(|entry| entry["layer"] == layer
                && entry["path"] == path.to_str().unwrap()
                && entry["exists"] == exists),
            "{paths:?}"
        );
    }
    p.cmd(&["config", "path"])
        .assert()
        .success()
        .stdout(predicate::str::contains("(not present)"));
}

/// A list source with `[members]`: one update creates and fetches the members.
#[test]
fn members_of_a_list() {
    let p = Project::new();
    p.write("upstream/list.json", r#"[{"id":"a"},{"id":"b"}]"#);
    p.write("upstream/a.txt", "A\n");
    p.write("upstream/b.txt", "B\n");
    p.write(
        "pages.json.evid",
        r#"version = 2
id = "pages"
[[productions]]
name = "fetch"
writes = ["subject"]
run = ["cp", "upstream/list.json", "{output}"]
[members]
key = "/id"
id = "page-{member.id}"
subject = "pages/{member.id}.txt"
[[members.template.productions]]
name = "fetch"
writes = ["subject"]
run = ["cp", "{root}/upstream/{member.id}.txt", "{output}"]
"#,
    );
    p.cmd(&["update"])
        .assert()
        .success()
        .stdout(predicates::str::contains(
            "added   member a of pages  pages/a.txt.evid",
        ));
    p.write(
        "upstream/list.json",
        r#"[{"id":"a"},{"id":"b"},{"id":"c"}]"#,
    );
    p.write("upstream/c.txt", "C\n");
    let report = p.json(&["update", "pages"]);
    assert_eq!(report["update"]["members"][0]["action"], "added");
    let graph = p.json(&[
        "graph",
        "MATCH (m:Evidence)-[r:MEMBER_OF]->(p:Evidence) WHERE r.key = 'c' RETURN m.id, p.id",
    ]);
    assert_eq!(
        graph["graph"]["result"]["rows"],
        serde_json::json!([["page-c", "pages"]])
    );
}

fn copy_adopted_records(source: &std::path::Path, destination: &std::path::Path) {
    let target = destination.join(".evidence/distributed");
    std::fs::create_dir_all(&target).unwrap();
    for name in ["records", "heads", "branches"] {
        let dir = source.join(".evidence/distributed").join(name);
        if dir.exists() {
            let copied = std::process::Command::new("cp")
                .arg("-R")
                .arg(dir)
                .arg(&target)
                .status()
                .unwrap();
            assert!(copied.success());
        }
    }
}

fn adoption_document(root: &std::path::Path) -> String {
    let ledger = evidence_ledger::Ledger::<evidence_client::core::distributed::Record>::at(
        root.join(".evidence/distributed"),
    );
    let mut entries = serde_json::Map::new();
    for (id, hash) in ledger.accepted_heads("main").unwrap() {
        let record = serde_json::to_value(ledger.record(hash).unwrap().unwrap()).unwrap();
        if let Some(value) = record.get("adoption") {
            entries.insert(id, value.clone());
        }
    }
    serde_json::json!({"evidence": entries}).to_string()
}

fn read(p: &Project, rel: &str) -> String {
    std::fs::read_to_string(p.dir.path().join(rel)).unwrap()
}

/// Interrupted adoptions are recovered on the next update.
#[test]
fn interrupted_adoptions_recover() {
    for (point, adopted) in [
        ("before-commit", false),
        ("after-first", true),
        ("before-cleanup", true),
    ] {
        let p = Project::new();
        p.pipeline();
        p.cmd(&["update"]).assert().success();
        let old_subject = read(&p, "raw.json");
        let old_head = p.json(&["log", "raw"])["log"][0]["version"].clone();
        p.write("upstream.json", r#"[{"id":"CVE-5","severity":"high"}]"#);
        p.cmd(&["update", "--isolated", "raw"])
            .env("EVIDENCE_TEST_CRASH_AT", point)
            .assert()
            .code(86);
        if point != "before-commit" {
            assert_eq!(p.json(&["status"])["status"]["pending_adoptions"], 1);
        }
        p.cmd(&["update"]).assert().success();
        assert_eq!(
            p.json(&["status"])["status"]["pending_adoptions"],
            0,
            "{point}: recovery leaves no pending adoptions"
        );
        let log = p.json(&["log", "raw"]);
        let newest = &log["log"][0];
        if adopted {
            assert_eq!(newest["record"]["kind"], "run", "{point}");
            assert_ne!(newest["version"], old_head, "{point}");
        } else {
            assert_eq!(newest["version"], old_head, "{point}");
        }
        let project = p.open();
        let raw = project.status(project.find("raw").unwrap());
        if adopted {
            assert!(read(&p, "raw.json").contains("CVE-5"), "{point}");
        } else {
            assert_eq!(read(&p, "raw.json"), old_subject, "{point}");
        }
        assert_ne!(
            raw.health,
            evidence_client::core::Health::Modified,
            "{point}: subject and state agree"
        );
        assert!(
            !p.dir.path().join(".evidence/journal").exists()
                || std::fs::read_dir(p.dir.path().join(".evidence/journal"))
                    .unwrap()
                    .next()
                    .is_none(),
            "{point}: the journal is cleaned up"
        );
    }
}

#[test]
fn normal_update_encrypts_objects_and_metadata_and_recovers_accepted_file() {
    use evidence_client::core::format::ObjectId;

    let p = Project::new();
    let independent = TempDir::new().unwrap();
    let origin = independent.path().join("fixed.txt");
    let source = b"fixture with unpredictability 0f7db5a8e3c90df0ad2ea3afff64f7b2\n";
    std::fs::write(&origin, source).unwrap();
    p.source("raw.txt", "raw", origin.to_str().unwrap(), None);
    p.write(
        "write.sh",
        "printf '%s\\n' '# Accepted' '' 'Approved private article.' > \"$1\"\nprintf 'ran' >> producer-ran\n",
    );
    p.write(
        "article.md.evid",
        r#"version = 2
id = "article"
[storage]
grant = "high_entropy_inputs"
[[productions]]
name = "derive"
writes = ["subject"]
inputs = ["raw"]
run = ["sh", "write.sh", "{output}"]
"#,
    );
    p.cmd(&["update"]).assert().success();
    let article = std::fs::read(p.dir.path().join("article.md")).unwrap();
    let snapshot = ObjectId::of(&article);
    let plain_hash = ObjectId::of(source).to_hex();
    let evidence = std::fs::read_to_string(p.dir.path().join("article.md.evid")).unwrap();
    let lock_text = adoption_document(p.dir.path());
    let lock: Value = serde_json::from_str(&lock_text).unwrap();
    assert_eq!(lock["evidence"]["article"]["replay"]["version"], 1);
    assert!(!evidence.contains("[state"));
    assert!(!lock_text.contains(&plain_hash));
    assert!(!lock_text.contains(&snapshot.to_hex()));
    assert!(!evidence.contains(&plain_hash));
    assert!(!evidence.contains(&snapshot.to_hex()));
    assert!(
        !p.dir
            .path()
            .join(".evidence/objects/blob")
            .join(&plain_hash[..2])
            .join(&plain_hash[2..])
            .exists()
    );
    let rows =
        evidence_ledger::index::Index::at(p.dir.path().join(".evidence/private/worktree.sqlite"))
            .entries("history/article")
            .unwrap();
    let history = std::str::from_utf8(&rows[0].1).unwrap();
    assert!(history.starts_with("sealed-v1:"));
    assert!(!history.contains(&snapshot.to_hex()));
    assert!(
        matches!(p.open().object(&snapshot.to_string()).unwrap(), evidence_client::core::Object::File(bytes) if bytes == article)
    );
    assert!(p.open().verify_store().unwrap().corrupt.is_empty());

    // Simulate a fresh checkout with its normal definitions and the shared ciphertext only.
    let restored = Project::new();
    copy_adopted_records(p.dir.path(), restored.dir.path());
    for file in ["raw.txt.evid", "article.md.evid", "write.sh"] {
        std::fs::copy(p.dir.path().join(file), restored.dir.path().join(file)).unwrap();
    }
    for kind in ["manifest", "chunk"] {
        let location = format!(".evidence/objects/replay/v1/{kind}");
        let objects = p.dir.path().join(&location);
        for prefix in std::fs::read_dir(objects).unwrap() {
            let prefix = prefix.unwrap();
            let out = restored.dir.path().join(&location).join(prefix.file_name());
            std::fs::create_dir_all(&out).unwrap();
            for object in std::fs::read_dir(prefix.path()).unwrap() {
                let object = object.unwrap();
                let ciphertext = std::fs::read(object.path()).unwrap();
                let id = ObjectId::of(&ciphertext).to_hex();
                let mut actual_name = prefix.file_name().into_string().unwrap();
                actual_name.push_str(&object.file_name().into_string().unwrap());
                assert_eq!(actual_name, id);
                assert!(
                    !ciphertext
                        .windows(24)
                        .any(|bytes| bytes == b"Approved private article")
                );
                std::fs::write(out.join(object.file_name()), ciphertext).unwrap();
            }
        }
    }
    std::fs::write(&origin, b"wrong fixed version\n").unwrap();
    restored
        .cmd(&["update"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("exact input versions"));
    assert!(!restored.dir.path().join("article.md").exists());
    assert!(!restored.dir.path().join("producer-ran").exists());
    std::fs::write(&origin, source).unwrap();
    restored.cmd(&["update", "raw"]).assert().success();
    assert_eq!(
        std::fs::read(restored.dir.path().join("article.md")).unwrap(),
        article
    );
    assert!(!restored.dir.path().join("producer-ran").exists());
    assert_eq!(
        std::fs::read_to_string(restored.dir.path().join("article.md.evid")).unwrap(),
        evidence
    );
    assert!(
        matches!(restored.open().object(&snapshot.to_string()).unwrap(), evidence_client::core::Object::File(bytes) if bytes == article)
    );

    p.write(
        ".evidence/config.local.toml",
        "[store]\nencryption = false\n",
    );
    assert!(
        matches!(p.open().object(&snapshot.to_string()).unwrap(), evidence_client::core::Object::File(bytes) if bytes == article)
    );
    let new = b"plain opt-out fixture\n";
    std::fs::write(&origin, new).unwrap();
    p.cmd(&["update", "raw", "--isolated"]).assert().success();
    let hash = ObjectId::of(new).to_hex();
    assert_eq!(
        std::fs::read(
            p.dir
                .path()
                .join(".evidence/objects/blob")
                .join(&hash[..2])
                .join(&hash[2..])
        )
        .unwrap(),
        new,
    );
}

fn run_git(dir: &std::path::Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.compression=0",
            "-c",
            "pack.window=0",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn commit_and_clone(p: &Project, paths: &[&str]) -> Project {
    let repo = p.dir.path();
    run_git(repo, &["init", "-q"]);
    let mut args = vec!["add", ".evidence"];
    args.extend_from_slice(paths);
    run_git(repo, &args);
    run_git(
        repo,
        &[
            "-c",
            "user.name=Evidence",
            "-c",
            "user.email=evidence@example.invalid",
            "commit",
            "-qm",
            "Snapshots",
        ],
    );
    let clone = Project {
        dir: TempDir::new().unwrap(),
        config: TempDir::new().unwrap(),
    };
    run_git(
        repo,
        &[
            "clone",
            "--no-local",
            "-q",
            repo.to_str().unwrap(),
            clone.dir.path().to_str().unwrap(),
        ],
    );
    clone
}

#[test]
fn git_clone_restores_a_large_public_directory_without_regenerating_it() {
    let p = Project::new();
    p.write("produce.sh", "mkdir -p \"$1/sub\"\ndd if=/dev/zero of=\"$1/sub/data.bin\" bs=1048576 count=130\nprintf 'accepted\\n' >> \"$1/sub/data.bin\"\nprintf ran >> producer-ran\n");
    p.write("local-marker", "private-run-metadata");
    p.write(
        "archive.evid",
        r#"version = 2
id = "archive"

[storage]
encryption = false

[[productions]]
name = "generate"
writes = ["subject"]
run = ["sh", "produce.sh", "{output}"]
locator = { note = ["cat", "local-marker"] }
"#,
    );
    p.cmd(&["update"]).assert().success();
    let source = p.dir.path().join("archive/sub/data.bin");
    let expected = evidence_ledger::objects::hash_path(&source).unwrap();
    let original_evid = std::fs::read_to_string(p.dir.path().join("archive.evid")).unwrap();
    let lock: Value = serde_json::from_str(&adoption_document(p.dir.path())).unwrap();
    assert_eq!(lock["evidence"]["archive"]["plain"]["directory"], true);
    assert!(!original_evid.contains("[state"));
    assert!(!original_evid.contains("private-run-metadata"));

    let clone = commit_and_clone(&p, &["archive.evid", "produce.sh"]);
    let tracked = run_git(clone.dir.path(), &["ls-tree", "-rl", "HEAD"]);
    assert!(tracked.contains(".evidence/objects/plain/v1/chunk/"));
    for forbidden in [
        ".evidence/private/",
        ".evidence/objects/blob/",
        ".evidence/objects/tree/",
        ".evidence/history/",
        "archive/sub/data.bin",
    ] {
        assert!(!tracked.contains(forbidden), "{tracked}");
    }
    assert!(tracked.lines().all(|line| {
        line.split_whitespace()
            .nth(3)
            .unwrap()
            .parse::<usize>()
            .unwrap()
            <= evidence_ledger::objects::CHUNK_SIZE
    }));
    assert!(clone.open().verify_store().unwrap().corrupt.is_empty());
    clone.cmd(&["update"]).assert().success();
    clone.cmd(&["update"]).assert().success();
    assert!(!clone.dir.path().join("producer-ran").exists());
    let restored = clone.dir.path().join("archive/sub/data.bin");
    assert_eq!(
        evidence_ledger::objects::hash_path(&restored).unwrap(),
        expected
    );
    assert_eq!(
        std::fs::read_to_string(clone.dir.path().join("archive.evid")).unwrap(),
        original_evid
    );

    std::fs::remove_file(&restored).unwrap();
    let chunk = tracked
        .lines()
        .find_map(|line| {
            let (_, path) = line.split_once('\t')?;
            path.starts_with(".evidence/objects/plain/v1/chunk/")
                .then_some(path)
        })
        .unwrap();
    std::fs::remove_file(clone.dir.path().join(chunk)).unwrap();
    assert!(!clone.open().verify_store().unwrap().corrupt.is_empty());
    let fresh = Project {
        dir: TempDir::new().unwrap(),
        config: TempDir::new().unwrap(),
    };
    run_git(
        p.dir.path(),
        &[
            "clone",
            "--no-local",
            "-q",
            p.dir.path().to_str().unwrap(),
            fresh.dir.path().to_str().unwrap(),
        ],
    );
    std::fs::remove_file(fresh.dir.path().join(chunk)).unwrap();
    fresh.cmd(&["update"]).assert().failure();
    assert!(!fresh.dir.path().join("archive").exists());
    assert!(!fresh.dir.path().join("producer-ran").exists());
}

#[test]
fn large_replay_stream_survives_a_git_clone_without_sharing_its_key() {
    use std::io::Write as _;
    let p = Project::new();
    let origin = TempDir::new().unwrap();
    let source = origin.path().join("raw.bin");
    let mut file = std::fs::File::create(&source).unwrap();
    file.set_len(130 * 1024 * 1024).unwrap();
    file.write_all(b"a private large-file marker").unwrap();
    drop(file);
    p.source("raw.bin", "raw", source.to_str().unwrap(), None);
    p.write(
        "derived.bin.evid",
        r#"version = 2
id = "derived"
[storage]
grant = "high_entropy_inputs"

[[productions]]
name = "make"
writes = ["subject"]
inputs = ["raw"]
run = ["cp", "{input.raw}", "{output}"]
"#,
    );
    p.cmd(&["update"]).assert().success();
    let clone = commit_and_clone(&p, &["raw.bin.evid", "derived.bin.evid"]);
    let tracked = run_git(clone.dir.path(), &["ls-tree", "-rl", "HEAD"]);
    let chunks: Vec<_> = tracked
        .lines()
        .filter(|line| line.contains(".evidence/objects/replay/v1/chunk/"))
        .collect();
    assert!(chunks.len() > 32, "{tracked}");
    assert!(chunks.iter().all(|line| {
        line.split_whitespace()
            .nth(3)
            .unwrap()
            .parse::<usize>()
            .unwrap()
            <= evidence_ledger::objects::CHUNK_SIZE
    }));
    for forbidden in [
        ".evidence/private/",
        ".evidence/objects/sealed/",
        ".evidence/objects/plain/",
        ".evidence/history/",
    ] {
        assert!(!tracked.contains(forbidden), "{tracked}");
    }
    clone.cmd(&["update", "raw"]).assert().success();
    assert_eq!(
        evidence_ledger::objects::hash_path(&clone.dir.path().join("derived.bin")).unwrap(),
        evidence_ledger::objects::hash_path(&source).unwrap()
    );
}

#[test]
fn replay_restores_a_directory_from_directory_and_file_inputs() {
    let p = Project::new();
    p.write("raw/nested/data.txt", "private data\n");
    p.write("raw.evid", "version = 2\nid = \"raw\"\n");
    p.write("label.txt", "private label\n");
    p.write("label.txt.evid", "version = 2\nid = \"label\"\n");
    p.write(
        "bundle.evid",
        r#"version = 2
id = "bundle"
format = "directory"
[storage]
grant = "high_entropy_inputs"

[[productions]]
name = "bundle"
writes = ["subject"]
inputs = ["raw", "label"]
run = ["sh", "bundle.sh", "{input.raw}", "{input.label}", "{output}"]
"#,
    );
    p.write(
        "bundle.sh",
        "mkdir -p \"$3\" && cp -R \"$1/nested\" \"$3/nested\" && cp \"$2\" \"$3/label.txt\"\n",
    );
    p.cmd(&["update"]).assert().success();
    let lock: Value = serde_json::from_str(&adoption_document(p.dir.path())).unwrap();
    assert_eq!(lock["evidence"]["bundle"]["replay"]["version"], 1);

    let clone = commit_and_clone(&p, &["raw.evid", "label.txt.evid", "bundle.evid"]);
    clone.write("raw/nested/data.txt", "private data\n");
    clone.write("label.txt", "private label\n");
    clone.cmd(&["update"]).assert().success();
    assert_eq!(read(&clone, "bundle/nested/data.txt"), "private data\n");
    assert_eq!(read(&clone, "bundle/label.txt"), "private label\n");
}

#[test]
fn a_restored_list_synchronizes_and_updates_its_members_in_one_run() {
    let author = Project::new();
    author.write("upstream.json", r#"[{"id":"a"}]"#);
    author.write(
        "list.json.evid",
        r#"version = 2
id = "list"
[storage]
encryption = false
[[productions]]
name = "copy"
writes = ["subject"]
run = ["cp", "upstream.json", "{output}"]
[members]
key = "/id"
id = "page-{member.id}"
subject = "pages/{member.id}.txt"
[members.template.storage]
encryption = false
[[members.template.productions]]
name = "write"
writes = ["subject"]
run = ["printf", "%s", "{member.id}"]
stdout = true
"#,
    );
    author.cmd(&["update"]).assert().success();
    let cloned = commit_and_clone(&author, &["list.json.evid"]);
    assert!(!cloned.dir.path().join("pages/a.txt.evid").exists());
    let report = cloned.json(&["update"]);
    let restored = report["update"]["restored"].as_array().unwrap();
    assert!(restored.contains(&serde_json::json!("list")), "{report}");
    assert_eq!(read(&cloned, "pages/a.txt"), "a");
}

#[test]
fn git_does_not_convert_line_endings_in_published_chunks() {
    let p = Project::new();
    let body = "first line\r\nsecond line\n";
    p.write("notes.txt", body);
    p.write(
        "notes.txt.evid",
        "version = 2\nid = \"notes\"\n[storage]\nencryption = false\n",
    );
    p.pin(&["notes"]);
    run_git(p.dir.path(), &["init", "-q"]);
    run_git(p.dir.path(), &["config", "core.autocrlf", "true"]);
    let clone = commit_and_clone(&p, &["notes.txt.evid"]);
    run_git(clone.dir.path(), &["config", "core.autocrlf", "true"]);
    run_git(clone.dir.path(), &["checkout-index", "--all", "--force"]);
    clone.cmd(&["update"]).assert().success();
    assert_eq!(
        std::fs::read(clone.dir.path().join("notes.txt")).unwrap(),
        body.as_bytes()
    );
    assert!(clone.open().verify_store().unwrap().corrupt.is_empty());
}

#[test]
fn git_shares_pins_without_rewriting_definitions_or_exposing_private_fragments() {
    let p = Project::new();
    let upstream = TempDir::new().unwrap();
    let raw = upstream.path().join("private.txt");
    std::fs::write(&raw, "private prerequisite 3eadf11868\n").unwrap();
    p.source("raw.txt", "raw", raw.to_str().unwrap(), None);
    let public_definition = r#"version = 2
id = "public"
[storage]
encryption = false

[[claims]]
id = "summary"
select = {lines = "1"}
evidence = ["public"]
"#;
    let private_definition = r#"version = 2
id = "private"
[storage]
grant = "high_entropy_inputs"

[[claims]]
id = "summary"
select = {lines = "1"}
evidence = ["raw"]
"#;
    let anchor = "a sensitive summary that must stay encrypted";
    let public_text = "an approved public summary\n";
    p.write("public.txt.evid", public_definition);
    p.write("private.txt.evid", private_definition);
    p.write("public.txt", public_text);
    p.write("private.txt", &format!("{anchor}\n"));
    p.cmd(&["update", "raw"]).assert().success();
    let read_lock = || adoption_document(p.dir.path());
    let before = read_lock();
    p.cmd(&["update", "--pin", "public", "--dry-run"])
        .assert()
        .success()
        .stdout("Would pin public  1 claim(s)\n");
    let plan = p.json(&["update", "--pin", "public", "--dry-run"]);
    assert_eq!(plan["pin"]["dry_run"], true);
    assert_eq!(plan["pin"]["recorded"], false);
    assert_eq!(plan["pin"]["pairs"][0]["id"], "public");
    let snapshot = evidence_ledger::objects::ObjectId::of(public_text.as_bytes()).to_string();
    let fragment =
        evidence_ledger::objects::ObjectId::of(public_text.trim_end_matches('\n').as_bytes())
            .to_string();
    assert_eq!(
        plan["pin"]["pairs"][0]["pinned"],
        serde_json::json!([{
            "claim": "summary",
            "subject": snapshot,
            "fragment": fragment,
            "evidence": [{"key": "public", "snapshot": snapshot}]
        }])
    );
    assert_eq!(read_lock(), before);
    assert!(
        p.open()
            .pair("public")
            .unwrap()
            .file
            .state()
            .pins
            .is_empty()
    );
    p.pin(&["public", "private"]);

    let lock = read_lock();
    let document: Value = serde_json::from_str(&lock).unwrap();
    assert_eq!(document["evidence"]["public"]["pins"]["storage"], "plain");
    assert!(document["evidence"]["public"]["pins"]["claims"]["summary"]["anchor"].is_null());
    assert_eq!(
        document["evidence"]["private"]["pins"]["storage"],
        "encrypted"
    );
    assert!(document["evidence"]["private"]["pins"]["claims"].is_null());
    assert!(!lock.contains(anchor));
    assert!(!lock.contains(&evidence_ledger::objects::ObjectId::of(anchor.as_bytes()).to_hex()));
    for (id, expected) in [
        ("public", public_definition),
        ("private", private_definition),
    ] {
        assert_eq!(
            std::fs::read_to_string(p.dir.path().join(format!("{id}.txt.evid"))).unwrap(),
            expected
        );
    }

    let clone = commit_and_clone(&p, &["raw.txt.evid", "public.txt.evid", "private.txt.evid"]);
    assert!(clone.open().verify_store().unwrap().corrupt.is_empty());
    let loaded = evidence_client::core::Project::open(clone.dir.path()).unwrap();
    assert!(loaded.pair("private").unwrap().file.state().pins_locked);

    clone.cmd(&["update", "raw"]).assert().success();
    let loaded = evidence_client::core::Project::open(clone.dir.path()).unwrap();
    for id in ["public", "private"] {
        let status = loaded.status(loaded.pair(id).unwrap());
        assert_eq!(
            status.claims[0].health,
            evidence_client::core::ClaimHealth::Matched,
            "{status:?}"
        );
    }
    assert_eq!(adoption_document(clone.dir.path()), lock);
    clone.open().remove("public", true, false).unwrap();
    let updated: Value = serde_json::from_str(&adoption_document(clone.dir.path())).unwrap();
    assert!(updated["evidence"]["public"].is_null());
    assert_eq!(
        updated["evidence"]["private"],
        document["evidence"]["private"]
    );
}
