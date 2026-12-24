//! End-to-end tests of the `evidence` binary on temporary projects. Evidence files run
//! ordinary programs (`cp`, `jq`), as in real projects.
#![cfg(test)]
#![cfg(unix)]

use assert_cmd::Command;
use assert_fs::TempDir;
use assert_fs::prelude::*;
use predicates::prelude::*;
use serde_json::Value;

const SCHEMA: &str = "https://evidence-cli.github.io/schemas/v1/evid.schema.json";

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
        let bin_dir = std::path::Path::new(env!("CARGO_BIN_EXE_evidence"))
            .parent()
            .unwrap();
        let path = match std::env::var_os("PATH") {
            Some(existing) => {
                let mut paths = vec![bin_dir.to_path_buf()];
                paths.extend(std::env::split_paths(&existing));
                std::env::join_paths(paths).unwrap()
            }
            None => bin_dir.as_os_str().to_os_string(),
        };
        c.current_dir(self.dir.path())
            .env("PATH", path)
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

    fn client(&self) -> evidence_client::Client {
        evidence_client::Client::new(self.dir.path())
    }

    fn pin(&self, targets: &[&str]) {
        let report = self
            .client()
            .pin(
                &evidence_client::PinOptions {
                    targets: targets.iter().map(|target| (*target).to_owned()).collect(),
                    ..evidence_client::PinOptions::default()
                },
                true,
            )
            .unwrap();
        assert!(report.recorded, "{report:?}");
    }

    fn source(&self, path: &str, id: &str, origin: &str, interval: Option<&str>) {
        let refresh = interval.map_or_else(String::new, |value| {
            format!("\n[commands.fetch.refresh]\ninterval = {value:?}\n")
        });
        let command = serde_json::json!(["cp", origin, "{output}"]);
        self.write(&format!("{path}.evid"), &format!(
            "\"$schema\" = {SCHEMA:?}\nid = {id:?}\n\n[evidence]\nby = \"fetch\"\n\n[commands.fetch]\nrun = {command}\n\n[commands.fetch.reproduce]\nlocate = {{}}\n{refresh}"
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
            &format!(
                "\"$schema\" = {SCHEMA:?}\nid = \"high\"\n\n[evidence]\nfrom = \"raw\"\nby = \"transform\"\n\n[commands.transform]\nstdout = true\nrun = [\"jq\", '[.[] | select(.severity == \"high\")]', \"{{input.raw}}\"]\n"
            ),
        );
        self.write(
            "report.md",
            "# Report\n\n## Findings\n\nCVE-1 is high.\n\nUnbacked.\n",
        );
        self.write(
            "report.md.evid",
            &format!(
                "\"$schema\" = {SCHEMA:?}\nid = \"report\"\n\n[evidence]\nid = \"findings\"\nat = \"heading:## Findings\"\nfrom = \"high\"\n"
            ),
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
    // A multicall coreutils binary such as cat may dispatch on its symlink name.
    symlink("/usr/bin/awk", path.join("evidence-read")).unwrap();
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
        .cmd(&["-C", "docs", "read", "1", "first file.txt"])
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

    // Pre-command options (--json, --color, -vv) are forwarded via EVIDENCE_* env vars.
    let probe = path.join("evidence-probe");
    std::fs::write(
        &probe,
        "#!/bin/sh\nprintf 'json=%s color=%s verbose=%s\n' \"$EVIDENCE_JSON\" \"$EVIDENCE_COLOR\" \"$EVIDENCE_VERBOSE\"\n",
    )
    .unwrap();
    let mut perms = std::fs::metadata(&probe).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&probe, perms).unwrap();
    project
        .cmd(&["--json", "--color", "never", "-vv", "probe"])
        .env("PATH", &path)
        .assert()
        .success()
        .stdout("json=true color=never verbose=2\n");

    // --json error envelope is emitted as valid v1 JSON on stderr with empty stdout.
    let err = project
        .cmd(&["--json", "missing-extension"])
        .env("PATH", &path)
        .output()
        .unwrap();
    assert_eq!(err.status.code(), Some(2));
    assert_eq!(err.stdout, b"");
    let envelope: Value = serde_json::from_slice(&err.stderr).unwrap();
    assert_eq!(envelope["version"], 1);
    assert!(
        envelope["error"]["message"]
            .as_str()
            .unwrap()
            .contains("cannot run extension")
    );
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
            "init",
            "clone",
            "push",
            "branch",
            "switch",
            "merge",
            "resolve",
            "revert",
            "log",
            "diff",
            "gc",
            "update",
            "reproduce",
            "status",
            "config"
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
    p.cmd(&["update", "--dry-run"]).assert().success();
    assert_eq!(
        std::fs::read_dir(p.dir.path().join(".evidence"))
            .unwrap()
            .count(),
        0
    );
}

#[test]
fn an_empty_update_does_not_certify_unchecked_claims() {
    let p = Project::new();
    p.write("source.txt", "first\n");
    p.write(
        "source.txt.evid",
        &format!("\"$schema\" = {SCHEMA:?}\nid = 'source'\n"),
    );
    p.write("note.txt", "Claim.\n");
    p.write(
        "note.txt.evid",
        &format!(
            "\"$schema\" = {SCHEMA:?}\nid = 'note'\n[evidence]\nid = 'claim'\nfrom = 'source'\n"
        ),
    );
    for step in 0..2 {
        if step == 1 {
            p.pin(&["note"]);
            p.write("source.txt", "second\n");
        }
        p.cmd(&["update", "--offline", "--dry-run"])
            .assert()
            .success()
            .stdout("No commands would run.\n");
        p.cmd(&["update", "--offline"])
            .assert()
            .success()
            .stdout("No commands were run.\n");
        let status = p.stdout(&["status"]);
        assert!(
            status.contains("stale") && status.contains("#claim "),
            "{status}"
        );
        let saved = p.json(&["status"]);
        let reason = saved["status"]["knowledge"][0]["claims"][0]["reasons"][0]["message"]
            .as_str()
            .unwrap();
        assert_eq!(status.matches(reason).count(), 1, "{status}");
        assert_eq!(
            saved["status"]["knowledge"][0]["reasons"][0]["code"],
            "claim-stale"
        );
    }
}

#[test]
fn changes_to_a_rendered_definitions_origin_are_visible_in_the_diff() {
    let p = Project::new();
    p.write("items.json", r#"[{"key":"a"},{"key":"b"}]"#);
    p.write(
        "items.json.evid",
        &format!("\"$schema\" = {SCHEMA:?}\nid = 'items'\nvisibility = 'public'\n"),
    );
    p.write(
        "notes.evid",
        &format!(
            r#""$schema" = {SCHEMA:?}
id = "note-${{/key}}"
subject = "${{/key}}.txt"
visibility = "public"
[each]
id = "notes"
from = "./items.json"
key = "/key"
"#
        ),
    );
    p.write("a.txt", "A\n");
    p.write("b.txt", "B\n");
    p.cmd(&["update", "--offline"]).assert().success();
    p.write("items.json", r#"[{"key":"a"},{"key":"c"}]"#);
    for args in [
        vec!["diff", "note-a"],
        vec!["diff", "note-a", "--stat"],
        vec!["diff", "note-a", "--definition"],
    ] {
        p.cmd(&args)
            .assert()
            .success()
            .stdout(predicate::str::contains("derivation\n").count(1));
    }
    p.cmd(&["diff", "note-a", "--subject"])
        .assert()
        .success()
        .stdout(predicate::str::contains("derivation").not());
}

#[test]
fn status_combines_unhealthy_knowledge_and_definition_diagnostics() {
    let p = Project::new();
    p.write(
        "invalid-version.md.evid",
        "\"$schema\" = \"https://evidence-cli.github.io/schemas/v99/evid.schema.json\"\nid = \"invalid-version\"\n",
    );
    p.write(
        "broken.md.evid",
        &format!("\"$schema\" = {SCHEMA:?}\nid = [\n"),
    );
    p.write("healthy.md", "content\n");
    p.write(
        "healthy.md.evid",
        &format!("\"$schema\" = {SCHEMA:?}\nid = \"healthy\"\n"),
    );
    p.write(
        "missing.md.evid",
        &format!("\"$schema\" = {SCHEMA:?}\nid = \"missing\"\n"),
    );
    p.write(".evidence/config.toml", "[store]\nencryption = \"wrong\"\n");
    let status = p.json(&["status"]);
    assert_eq!(status["version"], 1);
    assert_eq!(status["status"]["knowledge"].as_array().unwrap().len(), 1);
    assert_eq!(status["status"]["knowledge"][0]["id"], "missing");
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
        &format!(
            "\"$schema\" = {SCHEMA:?}\nid = \"broken\"\n\n[evidence]\nby = \"build\"\n\n[commands.build]\nrun = [\"cat\", \"{{wrong}}\"]\nstdout = true\n"
        ),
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
        &format!(
            "\"$schema\" = {SCHEMA:?}\nid = \"valid\"\n\n[evidence]\nby = \"build\"\n\n[commands.build]\nrun = [\"printf\", \"generated\"]\nstdout = true\n"
        ),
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
                "\"$schema\" = {SCHEMA:?}\nid = {id:?}\n\n[evidence]\nby = \"build\"\n\n[commands.build]\nrun = [\"printf\", \"accepted\"]\nstdout = true\n"
            ),
        );
    }
    p.cmd(&["update", "--offline"]).assert().success();
    for (id, tail) in [("waiting", "wait"), ("exited", "exit 0")] {
        p.write(
            &format!("{id}.txt.evid"),
            &format!(
                "\"$schema\" = {SCHEMA:?}\nid = {id:?}\n\n[evidence]\nby = \"build\"\n\n[commands.build]\nrun = [\"sh\", \"-c\", \"printf replacement; (: > {id}-started; sleep 1.5; : > {id}-finished) & {tail}\"]\nstdout = true\ntimeout = \"1s\"\n",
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
    std::thread::sleep(std::time::Duration::from_millis(1600));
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
    assert_eq!(status["status"]["knowledge"][0]["id"], "report");
    assert_eq!(status["status"]["knowledge"][0]["currency"], "stale");

    p.pin(&["report"]);
    p.cmd(&["status"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "local-only  raw  the command has no `reproduce.run` command\n",
        ));

    p.write(
        "upstream.json",
        r#"[{"id":"CVE-1","severity":"high","fixed":true}]"#,
    );
    let report = p.json(&["update", "raw.json"]);
    assert_eq!(report["update"]["affected"], serde_json::json!(["report"]));
    let status = p.json(&["status"]);
    assert_eq!(status["status"]["knowledge"].as_array().unwrap().len(), 1);
    assert_eq!(status["status"]["knowledge"][0]["currency"], "stale");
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
    let client = p.client();
    assert_eq!(
        client.knowledge_status("high").unwrap().currency,
        evidence_client::Currency::Ok
    );
    assert_eq!(
        client.knowledge_status("raw").unwrap().currency,
        evidence_client::Currency::Failed
    );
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

const CHUNK_SIZE: usize = 4 * 1024 * 1024;

fn file_digest(path: &std::path::Path) -> evidence_client::ObjectId {
    evidence_client::ObjectId::of(&std::fs::read(path).unwrap())
}

fn adoption_document(root: &std::path::Path) -> String {
    let mut entries = serde_json::Map::new();
    let line_hex = evidence_client::ObjectId::of(b"main").to_hex();
    let heads_dir = root.join(".evidence/distributed/heads").join(line_hex);
    if heads_dir.is_dir() {
        for bucket in std::fs::read_dir(&heads_dir).unwrap() {
            let bucket = bucket.unwrap();
            if !bucket.file_type().unwrap().is_dir() {
                continue;
            }
            for entry in std::fs::read_dir(bucket.path()).unwrap() {
                let entry = entry.unwrap();
                let (id, hash): (String, evidence_client::ObjectId) =
                    serde_json::from_slice(&std::fs::read(entry.path()).unwrap()).unwrap();
                let hex = hash.to_hex();
                let record_path = root
                    .join(".evidence/distributed/records")
                    .join(&hex[..2])
                    .join(&hex[2..]);
                let record: Value =
                    serde_json::from_slice(&std::fs::read(&record_path).unwrap()).unwrap();
                if let Some(value) = record.get("adoption") {
                    entries.insert(id, value.clone());
                }
            }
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
        let raw = p.client().knowledge_status("raw").unwrap();
        if adopted {
            assert!(read(&p, "raw.json").contains("CVE-5"), "{point}");
        } else {
            assert_eq!(read(&p, "raw.json"), old_subject, "{point}");
        }
        assert_ne!(
            raw.currency,
            evidence_client::Currency::Modified,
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
    use evidence_client::ObjectId;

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
        &format!(
            "\"$schema\" = {SCHEMA:?}\nid = \"article\"\n\n[evidence]\nfrom = \"raw\"\nby = \"derive\"\n\n[commands.derive]\nrun = [\"sh\", \"write.sh\", \"{{output}}\"]\n"
        ),
    );
    p.cmd(&["update"]).assert().success();
    let article = std::fs::read(p.dir.path().join("article.md")).unwrap();
    let snapshot = ObjectId::of(&article);
    let plain_hash = ObjectId::of(source).to_hex();
    let evidence = std::fs::read_to_string(p.dir.path().join("article.md.evid")).unwrap();
    let lock_text = adoption_document(p.dir.path());
    let lock: Value = serde_json::from_str(&lock_text).unwrap();
    assert_eq!(
        lock["evidence"]["article"]["content"]["kind"],
        "confidential"
    );
    assert!(lock["evidence"]["article"]["content"]["inputs_wrap"].is_string());
    assert!(lock["evidence"]["article"]["content"]["project_key_wrap"].is_string());
    assert_eq!(
        lock["evidence"]["article"]["content"]["inputs"],
        serde_json::json!(["raw"])
    );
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
    // Verify SQLite state index does not expose plaintext article content on disk.
    let db_bytes = std::fs::read(p.dir.path().join(".evidence/private/worktree.sqlite")).unwrap();
    assert_ne!(db_bytes, b"");
    assert!(
        !db_bytes
            .windows(24)
            .any(|w| w == b"Approved private article")
    );
    assert!(
        matches!(p.client().object(&snapshot.to_string()).unwrap(), evidence_client::Object::File(bytes) if bytes == article)
    );
    assert_eq!(
        p.client().verify_store().unwrap().corrupt,
        Vec::<String>::new()
    );

    // Simulate a fresh checkout with its normal definitions and the shared ciphertext only.
    let restored = Project::new();
    copy_adopted_records(p.dir.path(), restored.dir.path());
    for file in ["raw.txt.evid", "article.md.evid", "write.sh"] {
        std::fs::copy(p.dir.path().join(file), restored.dir.path().join(file)).unwrap();
    }
    for kind in ["manifest", "chunk"] {
        let location = format!(".evidence/objects/confidential/v1/{kind}");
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
        matches!(restored.client().object(&snapshot.to_string()).unwrap(), evidence_client::Object::File(bytes) if bytes == article)
    );

    p.write(
        ".evidence/config.local.toml",
        "[store]\nencryption = false\n",
    );
    assert!(
        matches!(p.client().object(&snapshot.to_string()).unwrap(), evidence_client::Object::File(bytes) if bytes == article)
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
    // Configure server-side repo too so `git-upload-pack` during `clone --no-local`
    // skips zlib compression and delta search on incompressible ciphertext chunks.
    run_git(repo, &["config", "core.compression", "0"]);
    run_git(repo, &["config", "pack.window", "0"]);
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

fn verify_git_clone_restores_chunked_public_directory(mib: usize) {
    let p = Project::new();
    p.write(
        "produce.sh",
        &format!(
            "mkdir -p \"$1/sub\"\ndd if=/dev/zero of=\"$1/sub/data.bin\" bs=1048576 count={mib}\nprintf 'accepted\\n' >> \"$1/sub/data.bin\"\nprintf ran >> producer-ran\n"
        ),
    );
    p.write(
        "archive.evid",
        &format!(
            "\"$schema\" = {SCHEMA:?}\nid = \"archive\"\nvisibility = \"public\"\n\n[evidence]\nby = \"generate\"\n\n[commands.generate]\nrun = [\"sh\", \"produce.sh\", \"{{output}}\"]\n"
        ),
    );
    p.cmd(&["update"]).assert().success();
    let source = p.dir.path().join("archive/sub/data.bin");
    let expected = file_digest(&source);
    let original_evid = std::fs::read_to_string(p.dir.path().join("archive.evid")).unwrap();
    let lock: Value = serde_json::from_str(&adoption_document(p.dir.path())).unwrap();
    assert_eq!(
        lock["evidence"]["archive"]["content"]["snapshot"]["directory"],
        true
    );
    assert!(!original_evid.contains("[state"));

    let clone = commit_and_clone(&p, &["archive.evid", "produce.sh"]);
    let tracked = run_git(clone.dir.path(), &["ls-tree", "-rl", "HEAD"]);
    assert!(tracked.contains(".evidence/objects/public/v1/chunk/"));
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
            <= CHUNK_SIZE
    }));
    assert_eq!(
        clone.client().verify_store().unwrap().corrupt,
        Vec::<String>::new()
    );
    clone.cmd(&["update"]).assert().success();
    clone.cmd(&["update"]).assert().success();
    assert!(!clone.dir.path().join("producer-ran").exists());
    let restored = clone.dir.path().join("archive/sub/data.bin");
    assert_eq!(file_digest(&restored), expected);
    assert_eq!(
        std::fs::read_to_string(clone.dir.path().join("archive.evid")).unwrap(),
        original_evid
    );

    std::fs::remove_file(&restored).unwrap();
    let chunk = tracked
        .lines()
        .find_map(|line| {
            let (_, path) = line.split_once('\t')?;
            path.starts_with(".evidence/objects/public/v1/chunk/")
                .then_some(path)
        })
        .unwrap();
    std::fs::remove_file(clone.dir.path().join(chunk)).unwrap();
    assert_ne!(
        clone.client().verify_store().unwrap().corrupt,
        Vec::<String>::new()
    );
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
fn git_clone_restores_a_large_public_directory_without_regenerating_it() {
    // 9 MiB spans 3 chunks (> 4 MiB CHUNK_SIZE) for fast multi-chunk verification.
    verify_git_clone_restores_chunked_public_directory(9);
}

#[test]
#[ignore = "130 MiB GitHub-limit scale test; run in nightly/scale suite"]
fn git_clone_restores_a_130_mib_public_directory_without_regenerating_it() {
    verify_git_clone_restores_chunked_public_directory(130);
}

fn verify_chunked_replay_stream_survives_git_clone(mib: usize, min_chunks: usize) {
    use std::io::Write as _;
    let p = Project::new();
    let origin = TempDir::new().unwrap();
    let source = origin.path().join("raw.bin");
    let mut file = std::fs::File::create(&source).unwrap();
    file.set_len((mib * 1024 * 1024) as u64).unwrap();
    file.write_all(b"a private large-file marker").unwrap();
    drop(file);
    p.source("raw.bin", "raw", source.to_str().unwrap(), None);
    p.write(
        "derived.bin.evid",
        &format!(
            "\"$schema\" = {SCHEMA:?}\nid = \"derived\"\n\n[evidence]\nfrom = \"raw\"\nby = \"make\"\n\n[commands.make]\nrun = [\"cp\", \"{{input.raw}}\", \"{{output}}\"]\n"
        ),
    );
    p.cmd(&["update"]).assert().success();
    let clone = commit_and_clone(&p, &["raw.bin.evid", "derived.bin.evid"]);
    let tracked = run_git(clone.dir.path(), &["ls-tree", "-rl", "HEAD"]);
    let chunks: Vec<_> = tracked
        .lines()
        .filter(|line| line.contains(".evidence/objects/confidential/v1/chunk/"))
        .collect();
    assert!(chunks.len() >= min_chunks, "{tracked}");
    assert!(chunks.iter().all(|line| {
        line.split_whitespace()
            .nth(3)
            .unwrap()
            .parse::<usize>()
            .unwrap()
            <= CHUNK_SIZE
    }));
    for forbidden in [
        ".evidence/private/",
        ".evidence/objects/sealed/",
        ".evidence/objects/public/",
        ".evidence/history/",
    ] {
        assert!(!tracked.contains(forbidden), "{tracked}");
    }
    clone.cmd(&["update", "raw"]).assert().success();
    assert_eq!(
        file_digest(&clone.dir.path().join("derived.bin")),
        file_digest(&source)
    );
}

#[test]
fn large_replay_stream_survives_a_git_clone_without_sharing_its_key() {
    // 9 MiB spans 3 confidential chunks (> 4 MiB CHUNK_SIZE) for fast multi-chunk verification.
    verify_chunked_replay_stream_survives_git_clone(9, 3);
}

#[test]
#[ignore = "130 MiB GitHub-limit scale test; run in nightly/scale suite"]
fn replay_stream_130_mib_survives_a_git_clone_without_sharing_its_key() {
    verify_chunked_replay_stream_survives_git_clone(130, 33);
}

#[test]
fn replay_restores_a_directory_from_directory_and_file_inputs() {
    let p = Project::new();
    p.write("raw/nested/data.txt", "private data\n");
    p.write(
        "raw.evid",
        &format!("\"$schema\" = {SCHEMA:?}\nid = \"raw\"\n"),
    );
    p.write("label.txt", "private label\n");
    p.write(
        "label.txt.evid",
        &format!("\"$schema\" = {SCHEMA:?}\nid = \"label\"\n"),
    );
    p.write(
        "bundle.evid",
        &format!(
            "\"$schema\" = {SCHEMA:?}\nid = \"bundle\"\nformat = \"directory\"\n\n[evidence]\nfrom = [\"raw\", \"label\"]\nby = \"bundle\"\n\n[commands.bundle]\nrun = [\"sh\", \"bundle.sh\", \"{{input.raw}}\", \"{{input.label}}\", \"{{output}}\"]\n"
        ),
    );
    p.write(
        "bundle.sh",
        "mkdir -p \"$3\" && cp -R \"$1/nested\" \"$3/nested\" && cp \"$2\" \"$3/label.txt\"\n",
    );
    p.cmd(&["update"]).assert().success();
    let lock: Value = serde_json::from_str(&adoption_document(p.dir.path())).unwrap();
    assert_eq!(
        lock["evidence"]["bundle"]["content"]["kind"],
        "confidential"
    );
    assert!(lock["evidence"]["bundle"]["content"]["inputs_wrap"].is_string());
    assert_eq!(
        lock["evidence"]["bundle"]["content"]["inputs"],
        serde_json::json!(["label", "raw"])
    );

    let clone = commit_and_clone(&p, &["raw.evid", "label.txt.evid", "bundle.evid"]);
    clone.write("raw/nested/data.txt", "private data\n");
    clone.write("label.txt", "private label\n");
    clone.cmd(&["update"]).assert().success();
    assert_eq!(read(&clone, "bundle/nested/data.txt"), "private data\n");
    assert_eq!(read(&clone, "bundle/label.txt"), "private label\n");
}

#[test]
fn reproduce_verifies_production_identity_and_detects_mismatch() {
    let p = Project::new();
    p.write("upstream.txt", "stable-input\n");
    p.write(
        "fetched.txt.evid",
        &format!(
            "\"$schema\" = {SCHEMA:?}\nid = \"fetched\"\n\n[evidence]\nby = \"fetch\"\n\n[commands.fetch]\nrun = [\"cp\", \"upstream.txt\", \"{{output}}\"]\n"
        ),
    );
    p.source("opaque.txt", "opaque", "upstream.txt", None);
    p.cmd(&["update"]).assert().success();
    p.cmd(&["reproduce", "opaque"])
        .assert()
        .success()
        .stdout(predicate::str::contains("non-repro"));
    p.cmd(&["reproduce", "fetched"])
        .assert()
        .success()
        .stdout(predicate::str::contains("reproduced"));
    p.write("upstream.txt", "drifted-input\n");
    p.cmd(&["reproduce", "fetched"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("mismatch"));
    assert_eq!(
        std::fs::read_to_string(p.dir.child("fetched.txt").path()).unwrap(),
        "stable-input\n"
    );
}

#[test]
fn reproduce_explains_a_change_of_kind_with_the_same_digest() {
    let p = Project::new();
    p.write("listing", "cas-fs-tree 1\n");
    p.write(
        "out.evid",
        &format!(r#""$schema" = {SCHEMA:?}
id = "out"
[evidence]
by = "make"
[commands.make]
run = ["sh", "-c", 'if test -e flag; then cp listing "$1"; else mkdir "$1"; fi', "make", "{{output}}"]
"#),
    );
    p.cmd(&["update", "--offline"]).assert().success();
    p.write("flag", "");
    p.cmd(&["reproduce", "out"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("file and directory differ"));
    let json = p.json(&["reproduce", "out"]);
    let result = &json["reproduce"]["results"][0];
    assert_eq!(result["status"], "mismatch");
    assert_eq!(result["expected"], result["actual"]);
}

#[test]
fn git_does_not_convert_line_endings_in_published_chunks() {
    let p = Project::new();
    let body = "first line\r\nsecond line\n";
    p.write("notes.txt", body);
    p.write(
        "notes.txt.evid",
        &format!("\"$schema\" = {SCHEMA:?}\nid = \"notes\"\nvisibility = \"public\"\n"),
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
    assert_eq!(
        clone.client().verify_store().unwrap().corrupt,
        Vec::<String>::new()
    );
}

#[test]
fn git_shares_pins_without_rewriting_definitions_or_exposing_private_fragments() {
    let p = Project::new();
    let upstream = TempDir::new().unwrap();
    let raw = upstream.path().join("private.txt");
    std::fs::write(&raw, "private prerequisite 3eadf11868\n").unwrap();
    p.source("raw.txt", "raw", raw.to_str().unwrap(), None);
    let public_definition = format!(
        "\"$schema\" = {SCHEMA:?}\nid = \"public\"\nvisibility = \"public\"\n\n[evidence]\nid = \"summary\"\nat = \"lines:1\"\nfrom = \"public\"\n"
    );
    let private_definition = format!(
        "\"$schema\" = {SCHEMA:?}\nid = \"private\"\n\n[evidence]\nid = \"summary\"\nat = \"lines:1\"\nfrom = \"raw\"\n"
    );
    let anchor = "a sensitive summary that must stay encrypted";
    let public_text = "an approved public summary\n";
    p.write("public.txt.evid", &public_definition);
    p.write("private.txt.evid", &private_definition);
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
    assert_eq!(plan["pin"]["knowledge"][0]["id"], "public");
    let snapshot = evidence_client::ObjectId::of(public_text.as_bytes()).to_string();
    let fragment =
        evidence_client::ObjectId::of(public_text.trim_end_matches('\n').as_bytes()).to_string();
    assert_eq!(
        plan["pin"]["knowledge"][0]["pinned"],
        serde_json::json!([{
            "claim": "summary",
            "subject": snapshot,
            "fragment": fragment,
            "evidence": [{"key": "public", "snapshot": snapshot}]
        }])
    );
    assert_eq!(read_lock(), before);
    assert!(p.client().show("public").unwrap().state().pins.is_empty());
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
    assert!(!lock.contains(&evidence_client::ObjectId::of(anchor.as_bytes()).to_hex()));
    for (id, expected) in [
        ("public", public_definition.as_str()),
        ("private", private_definition.as_str()),
    ] {
        assert_eq!(
            std::fs::read_to_string(p.dir.path().join(format!("{id}.txt.evid"))).unwrap(),
            expected
        );
    }

    let clone = commit_and_clone(&p, &["raw.txt.evid", "public.txt.evid", "private.txt.evid"]);
    assert_eq!(
        clone.client().verify_store().unwrap().corrupt,
        Vec::<String>::new()
    );
    assert!(clone.client().show("private").unwrap().state().pins_locked);

    clone.cmd(&["update", "raw"]).assert().success();
    let loaded = clone.client();
    for id in ["public", "private"] {
        let status = loaded.knowledge_status(id).unwrap();
        assert_eq!(
            status.claims[0].state,
            evidence_client::ClaimState::Matched,
            "{status:?}"
        );
    }
    assert_eq!(adoption_document(clone.dir.path()), lock);
    clone.client().remove("public", false, false).unwrap();
    let updated: Value = serde_json::from_str(&adoption_document(clone.dir.path())).unwrap();
    assert!(updated["evidence"]["public"].is_null());
    assert_eq!(
        updated["evidence"]["private"],
        document["evidence"]["private"]
    );
}

#[test]
fn status_lists_unreliable_evidence_apart_from_what_needs_attention() {
    let p = Project::new();
    p.write("vendors.json", "{\"price\":120,\"risk\":\"high\"}\n");
    p.write(
        "vendors.json.evid",
        &format!("\"$schema\" = \"{SCHEMA}\"\nid = \"vendors\"\n[[evidence]]\nid = \"risk\"\nat = \"json:/risk\"\nunreliable = \"placeholder\"\n"),
    );
    p.write("report.md", "High risk.\n");
    p.write(
        "report.md.evid",
        &format!("\"$schema\" = \"{SCHEMA}\"\nid = \"report\"\n[[evidence]]\nid = \"c\"\nfrom = \"vendors#json:/risk\"\n"),
    );
    p.cmd(&["update", "--pin", "vendors", "report"])
        .assert()
        .success();
    let text = p.stdout(&["status"]);
    assert!(
        text.contains("unreliable  vendors#risk  placeholder\n"),
        "{text}"
    );
    assert!(
        text.contains("unreliable  report#c  rests on vendors#risk: placeholder\n"),
        "{text}"
    );
    let report = &p.json(&["status"])["status"];
    assert_eq!(report["knowledge"], serde_json::json!([]));
    assert_eq!(report["unreliable"][0]["grounds"][0]["entry"], "risk");
}
