#![cfg(unix)]
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use evidence::{PinOptions, Project};
use serde_json::Value;
use tempfile::TempDir;

struct Fixture {
    dir: TempDir,
    state: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        Self { dir, state }
    }

    fn project(&self, name: &str) -> PathBuf {
        Project::initialize(&self.dir.path().join(name)).unwrap()
    }

    fn daemon(&self, seconds: &str) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_reconciled"));
        command
            .args(["--interval", seconds, "--state-dir"])
            .arg(&self.state)
            .env("EVIDENCE_TEST_RECONCILE_POLL_MS", "25");
        command
    }

    fn control(&self, subcommand: &str, path: Option<&Path>) -> Value {
        let mut command = Command::new(env!("CARGO_BIN_EXE_evidence-reconcile"));
        command
            .arg("--state-dir")
            .arg(&self.state)
            .args(["--json", subcommand]);
        if let Some(path) = path {
            command.arg(path);
        }
        let output = command.output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    }

    fn status(&self, path: &Path) -> Value {
        self.control("status", Some(path))
    }
}

struct Daemon(Child);

impl Daemon {
    fn spawn(command: &mut Command) -> Self {
        Self(command.stdout(Stdio::null()).spawn().unwrap())
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[track_caller]
fn wait_for(mut predicate: impl FnMut() -> bool) {
    let start = Instant::now();
    while !predicate() {
        assert!(
            start.elapsed() < Duration::from_secs(120),
            "condition did not become true"
        );
        thread::sleep(Duration::from_millis(15));
    }
}

#[test]
fn periodic_passes_capture_acquisitions_and_regenerate_in_dependency_order() {
    let fixture = Fixture::new();
    let root = fixture.project("knowledge");
    let failing = fixture.project("failing");
    let upstream = fixture.dir.path().join("upstream.txt");
    fs::write(&upstream, "first\n").unwrap();
    fs::write(
        root.join("source.txt.evid"),
        r#"
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "source"
[evidence]
by = "fetch"
[commands.fetch]
run = ["cat", "../upstream.txt"]
stdout = true
[commands.fetch.refresh]
interval = "1s"
"#,
    )
    .unwrap();
    fs::write(
        root.join("derived.txt.evid"),
        r#"
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "derived"
[evidence]
by = "generate"
from = "source"
[commands.generate]
run = ["tr", "[:lower:]", "[:upper:]"]
stdin = "{input.source}"
stdout = true
"#,
    )
    .unwrap();
    fs::write(root.join("review.txt"), "First result accepted.\n").unwrap();
    fs::write(
        root.join("review.txt.evid"),
        r#"
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "review"
[evidence]
id = "result"
at = "lines:1"
from = "derived"
"#,
    )
    .unwrap();
    fs::write(
        failing.join("failed.txt.evid"),
        r#"
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "failed"
[evidence]
by = "fail"
[commands.fail]
run = ["false"]
stdout = true
"#,
    )
    .unwrap();
    let nested = root.join("nested");
    fs::create_dir(&nested).unwrap();
    assert_eq!(
        fixture.control("register", Some(&nested))["path"],
        root.to_str().unwrap()
    );
    fixture.control("register", Some(&failing));

    let daemon = Daemon::spawn(&mut fixture.daemon("1"));
    wait_for(|| fixture.status(&root)["last"]["runs"].is_number());
    assert_eq!(
        fs::read_to_string(root.join("derived.txt")).unwrap(),
        "FIRST\n"
    );
    wait_for(|| fixture.status(&failing)["last"]["outcome"] == "failed");
    // Pin the written claim between passes, using exactly the version the controller adopted.
    drop(daemon);
    let previous_pass = fixture.status(&root)["last"]["finished_at"].clone();
    let mut project = Project::open(&root).unwrap();
    let review = project
        .pin(&PinOptions {
            targets: vec!["review".into()],
            ..PinOptions::default()
        })
        .unwrap();
    assert!(review.recorded, "{review:?}");
    assert_eq!(
        project.status(project.pair("review").unwrap()).claims[0].health,
        evidence::ClaimHealth::Matched
    );

    fs::write(upstream, "second\n").unwrap();
    let _daemon = Daemon::spawn(&mut fixture.daemon("1"));
    wait_for(|| {
        let status = fixture.status(&root);
        let pass = &status["last"];
        pass["finished_at"] != previous_pass
            && pass["findings"].as_array().is_some_and(|findings| {
                findings
                    .iter()
                    .any(|finding| finding["id"] == "review" && finding["claims"][0] == "result")
            })
    });
    assert_eq!(
        fs::read_to_string(root.join("derived.txt")).unwrap(),
        "SECOND\n"
    );
    assert_eq!(
        fs::read_to_string(root.join("review.txt")).unwrap(),
        "First result accepted.\n"
    );
    let project = Project::open(&root).unwrap();
    let source = project
        .status(project.pair("source").unwrap())
        .snapshot
        .unwrap();
    let state = project.pair("derived").unwrap().file.state();
    assert_eq!(
        state
            .runs
            .get("generate")
            .and_then(|run| run.inputs.get("source"))
            .map(|input| input.snapshot.to_string()),
        Some(source)
    );
}

#[test]
fn controls_a_single_daemon_with_a_persistent_registry() {
    let fixture = Fixture::new();
    let root = fixture.project("project");
    let unrelated = fixture.project("unrelated");
    let bare = evidence::distributed::initialize_bare(&fixture.dir.path().join("bare")).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_evidence-reconcile"))
        .arg("--state-dir")
        .arg(&fixture.state)
        .arg("register")
        .arg(bare)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("bare peer"));

    fixture.control("register", Some(&root));
    assert_eq!(fixture.control("list", None)["running"], false);
    let daemon = Daemon::spawn(&mut fixture.daemon("300"));
    wait_for(|| fixture.status(&root)["last"]["outcome"] == "current");
    assert_eq!(
        fixture.control("list", None)["projects"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let duplicate = fixture.daemon("300").output().unwrap();
    assert!(!duplicate.status.success());
    assert!(String::from_utf8_lossy(&duplicate.stderr).contains("already running"));

    fs::write(
        root.join("fresh.txt.evid"),
        r#"
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "fresh"
[evidence]
by = "generate"
[commands.generate]
run = ["printf", "made"]
stdout = true
"#,
    )
    .unwrap();
    fs::copy(
        root.join("fresh.txt.evid"),
        unrelated.join("fresh.txt.evid"),
    )
    .unwrap();
    fixture.control("trigger", Some(&root));
    wait_for(|| fixture.status(&root)["last"]["runs"] == 1);
    assert_eq!(fs::read_to_string(root.join("fresh.txt")).unwrap(), "made");
    assert!(!unrelated.join("fresh.txt").exists());

    drop(daemon);
    assert_eq!(fixture.control("list", None)["running"], false);
    assert_eq!(fixture.status(&root)["last"]["runs"], 1);
    fs::remove_file(root.join("fresh.txt")).unwrap();
    let _daemon = Daemon::spawn(&mut fixture.daemon("300"));
    wait_for(|| root.join("fresh.txt").exists());
    fixture.control("unregister", Some(&root));
    assert_eq!(
        fixture.control("list", None)["projects"],
        serde_json::json!([])
    );
}

#[test]
fn peer_fetch_requires_sync_registration() {
    let fixture = Fixture::new();
    let author = fixture.project("author");
    let root = fixture.project("replica");
    fs::write(author.join("public.txt"), "published\n").unwrap();
    fs::write(
        author.join("public.txt.evid"),
        r#"
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "public"
visibility = "public"
"#,
    )
    .unwrap();
    Project::open(&author)
        .unwrap()
        .pin(&PinOptions {
            targets: vec!["public".into()],
            ..PinOptions::default()
        })
        .unwrap();
    fs::write(
        root.join(".evidence/config.toml"),
        "[remote.origin]\nurl = \"../author\"\n",
    )
    .unwrap();

    fixture.control("register", Some(&root));
    let _daemon = Daemon::spawn(&mut fixture.daemon("300"));
    wait_for(|| fixture.status(&root)["last"]["outcome"] == "current");
    assert!(!root.join("public.txt").exists());

    let output = Command::new(env!("CARGO_BIN_EXE_evidence-reconcile"))
        .arg("--state-dir")
        .arg(&fixture.state)
        .args(["register", "--sync"])
        .arg(&root)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    wait_for(|| {
        fixture.status(&root)["last"]["fetched"]
            .as_u64()
            .is_some_and(|n| n > 0)
    });
    assert_eq!(
        fs::read_to_string(root.join("public.txt")).unwrap(),
        "published\n"
    );
}

#[test]
fn passes_report_definition_issues_and_rejected_production_results() {
    let fixture = Fixture::new();
    let root = fixture.project("catalog");
    fs::write(root.join("notes.md"), "# Draft\n").unwrap();
    fs::write(
        root.join("notes.md.evid"),
        r#""$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "notes"
[evidence]
id = "c"
from = "missing"
"#,
    )
    .unwrap();
    fixture.control("register", Some(&root));
    let _daemon = Daemon::spawn(&mut fixture.daemon("60"));
    wait_for(|| fixture.status(&root)["last"]["outcome"] == "needs-attention");
    let status = fixture.status(&root);
    assert!(status["last"]["definition_errors"].as_u64().unwrap() >= 1);
    assert_eq!(
        fs::read_to_string(root.join("notes.md")).unwrap(),
        "# Draft\n"
    );

    fs::write(
        root.join("notes.md.evid"),
        "\"$schema\" = \"https://evidence-cli.github.io/schemas/v1/evid.schema.json\"\nid = \"notes\"\n",
    )
    .unwrap();
    fixture.control("trigger", Some(&root));
    wait_for(|| fixture.status(&root)["last"]["outcome"] == "current");

    fs::write(root.join("incoming.txt"), "{not json").unwrap();
    fs::write(
        root.join("data.json.evid"),
        r#""$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "data"
[evidence]
by = "fetch"
[commands.fetch]
run = ["cat", "incoming.txt"]
stdout = true
"#,
    )
    .unwrap();
    fixture.control("trigger", Some(&root));
    wait_for(|| fixture.status(&root)["last"]["outcome"] == "failed");
    let status = fixture.status(&root);
    let finding = &status["last"]["findings"][0];
    assert_eq!(finding["id"], "data");
    assert!(
        finding["reasons"][0]
            .as_str()
            .unwrap()
            .contains("invalid JSON")
    );
    assert!(!root.join("data.json").exists());
}
