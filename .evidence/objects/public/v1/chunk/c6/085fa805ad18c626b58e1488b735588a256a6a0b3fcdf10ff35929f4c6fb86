//! Coverage reports through the assessment extension.

#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use assert_cmd::Command;
use assert_fs::TempDir;
use assert_fs::prelude::*;
use evidence::PinOptions;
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
        evidence::Project::init(p.dir.path()).unwrap();
        p
    }

    /// `evidence` in the project, isolated from the user's global configuration.
    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::cargo_bin("evidence-assess").unwrap();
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

    fn pin(&self, targets: &[&str]) {
        let mut project = evidence::Project::open(self.dir.path()).unwrap();
        let report = project
            .pin(&PinOptions {
                targets: targets.iter().map(|target| (*target).to_owned()).collect(),
                ..PinOptions::default()
            })
            .unwrap();
        assert!(report.recorded, "{report:?}");
    }

    fn pipeline(&self) {
        self.write("high.json", r#"[{"id":"CVE-1","severity":"high"}]"#);
        self.write("high.json.evid", "version = 1\nid = \"high\"\n");
        self.write(
            "report.md",
            "# Report\n\n## Findings\n\nCVE-1 is high.\n\nUnbacked.\n",
        );
        self.write(
            "report.md.evid",
            "version = 1\nid = \"report\"\n\n[[claims]]\nid = \"findings\"\nselect = { heading = \"## Findings\" }\nevidence = [\"high\"]\n",
        );
    }
}

#[test]
fn coverage_and_minimum() {
    let p = Project::new();
    p.pipeline();
    p.pin(&["report"]);
    let cov = p.json(&["coverage", "report.md"]);
    // The section runs to the end of the file; only the title is uncovered.
    assert_eq!(cov["coverage"]["counts"]["matched"], 3);
    assert_eq!(cov["coverage"]["counts"]["uncovered"], 1);
    p.cmd(&["coverage", "report", "--min", "90"])
        .assert()
        .code(1);
    p.cmd(&["coverage", "report", "--min", "50"])
        .assert()
        .success();
    insta::assert_snapshot!(
        "coverage_lines",
        p.stdout(&["coverage", "report", "--lines"])
    );
}

/// A source of 50 numbered lines, a directory subject, and a page whose claims cite them.
fn usage_project() -> Project {
    let p = Project::new();
    let source: String = (1..=50).fold(String::new(), |mut s, i| {
        use std::fmt::Write as _;
        let _ = writeln!(s, "line {i}");
        s
    });
    p.write("source.txt", &source);
    p.write(
        "source.txt.evid",
        "version = 1\nid = \"source\"\n\n[[extensions.assess.scope]]\nselect = { lines = \"41-50\" }\nexclude = true\nnote = \"appendix\"\n",
    );
    p.write("lib/a.txt", "alpha\nbeta\n");
    p.write("lib/b.txt", "gamma\n");
    p.write(
        "lib.evid",
        "version = 1\nid = \"lib\"\nsubject = \"lib\"\nformat = \"directory\"\n",
    );
    p.write(
        "page.md",
        "# Page\n\n## One\n\nx\n\n## Two\n\ny\n\n## Three\n\nz\n",
    );
    p.write(
        "page.md.evid",
        concat!(
            "version = 1\nid = \"page\"\n\n",
            "[[claims]]\nid = \"one\"\nselect = { heading = \"## One\" }\n",
            "evidence = [{ ref = \"source\", select = { lines = \"1-10\" } }]\n\n",
            "[[claims]]\nid = \"two\"\nselect = { heading = \"## Two\" }\n",
            "evidence = [{ ref = \"lib\", path = \"a.txt\", select = { lines = \"2\" } }]\n\n",
            "[[claims]]\nid = \"three\"\nselect = { heading = \"## Three\" }\n",
            "evidence = [\"source\"]\n",
        ),
    );
    p.pin(&["page"]);
    p
}

#[test]
fn usage_coverage_follows_selected_ranges_and_scope() {
    let p = usage_project();
    let u = &p.json(&["coverage", "--used", "source"])["usage"];
    // The whole-file reference selects all 40 lines in scope; the appendix is excluded.
    assert_eq!(u["counts"]["matched"], 40);
    assert_eq!(u["counts"]["excluded"], 10);
    assert_eq!(u["ratio"], 1.0);
    // Without the broad whole-file reference only lines 1-10 are used.
    assert_eq!(u["narrow_ratio"], 0.25);
    assert_eq!(u["broad"], 1);
    assert_eq!(u["reports"][0]["broad"][0]["claim"], "page#three");

    // A file inside a directory subject, by path; the other file stays unused.
    let u = &p.json(&["coverage", "--used", "lib/a.txt"])["usage"];
    assert_eq!(u["reports"][0]["within"], "a.txt");
    assert_eq!(u["counts"]["matched"], 1);
    assert_eq!(u["counts"]["unused"], 1);
    let u = &p.json(&["coverage", "--used", "lib"])["usage"];
    assert_eq!(u["counts"]["unused"], 2);

    // Only the claims of the given pairs count.
    let u = &p.json(&["coverage", "--used", "source", "--from", "lib"])["usage"];
    assert_eq!(u["counts"]["matched"], 0);
    p.cmd(&["coverage", "--used", "source", "--min", "50"])
        .assert()
        .success();
}

#[test]
fn broad_ranges_are_reported_until_acknowledged() {
    let p = usage_project();
    p.cmd(&["coverage", "--broad"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("page#three"));
    let broad = &p.json(&["coverage", "--broad", "source"])["broad"];
    assert_eq!(broad["unacknowledged"], 1);
    assert_eq!(broad["broad_share"], 0.5);
    assert_eq!(broad["broad_min_lines"], 40);
    assert_eq!(broad["broad"].as_array().unwrap().len(), 1);
    assert_eq!(broad["broad"][0]["target"], "source");
    assert_eq!(broad["broad"][0]["claim"], "page#three");
    assert_eq!(broad["broad"][0]["selected"], 40);
    // The threshold comes from the configuration.
    p.write(
        ".evidence/config.toml",
        "[extensions.assess.coverage]\nbroad_share = 1.0\n",
    );
    p.cmd(&["coverage", "--broad"]).assert().success();
    p.write(".evidence/config.toml", "");
    let page = std::fs::read_to_string(p.dir.child("page.md.evid").path()).unwrap();
    p.write(
        "page.md.evid",
        &page.replacen(
            "evidence = [\"source\"]\n",
            "evidence = [\"source\"]\nextensions.assess.broad = \"the section is about the whole source\"\n",
            1,
        ),
    );
    p.cmd(&["coverage", "--broad"])
        .assert()
        .success()
        .stdout(predicate::str::contains("acknowledged"));
}

#[test]
fn coverage_uses_the_adopted_text_and_reports_unresolved_annotations() {
    let p = Project::new();
    p.write("original.txt", "Primary line\nAppendix\n");
    p.write(
        "generated.txt.evid",
        r#"version = 1
id = "generated"

[[productions]]
name = "collect"
writes = ["subject"]
run = ["cp", "original.txt", "{output}"]

[[primary]]
select = { lines = "1" }

[[primary]]
select = { lines = "7" }

[[extensions.assess.scope]]
select = { lines = "2" }
exclude = true

[[extensions.assess.scope]]
select = { lines = "9" }
exclude = true
"#,
    );
    let report = evidence::Project::open(p.dir.path())
        .unwrap()
        .update(&evidence::UpdateOptions::default())
        .unwrap();
    assert_eq!(
        report.runs[0].status,
        Some(evidence::format::RunStatus::Changed)
    );
    p.write("generated.txt", "Unadopted edit\n");
    p.cmd(&["coverage", "--lines", "generated", "--min", "100"])
        .assert()
        .success()
        .stdout(predicate::str::contains("primary       1 | Primary line"))
        .stdout(predicate::str::contains("excluded      2 | Appendix"))
        .stdout(predicate::str::contains("excluded by scope 1"))
        .stdout(predicate::str::contains("unresolved primary").and(predicate::str::contains("7")))
        .stdout(predicate::str::contains("unresolved scope").and(predicate::str::contains("9")))
        .stdout(predicate::str::contains("Unadopted edit").not())
        .stderr(predicate::str::contains(
            "coverage is of the adopted version",
        ));
    p.cmd(&["coverage", "generated"])
        .assert()
        .success()
        .stdout(predicate::str::contains("primary   lines 1"));
}

#[test]
fn subject_coverage_honours_scope_and_reports_narrow_share() {
    let p = usage_project();
    let page = std::fs::read_to_string(p.dir.child("page.md.evid").path()).unwrap();
    p.write(
        "page.md.evid",
        &format!("{page}\n[[extensions.assess.scope]]\nselect = {{ heading = \"## Three\" }}\nexclude = true\n"),
    );
    let c = &p.json(&["coverage", "page"])["coverage"];
    assert_eq!(c["counts"]["excluded"], 2);
    // Several targets: one row each and a total.
    let all = &p.json(&["coverage", "page", "source"])["coverage"];
    assert_eq!(all["reports"].as_array().unwrap().len(), 2);
}

#[test]
fn usage_prints_the_selected_file_and_applies_the_aggregate_minimum() {
    let p = usage_project();
    p.cmd(&["coverage", "--used", "--lines", "lib/a.txt", "--min", "51"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("lib:a.txt"))
        .stdout(predicate::str::contains("50.0%"))
        .stdout(predicate::str::contains("unused        1 | alpha"))
        .stdout(predicate::str::contains("matched       2 | beta"));
    p.cmd(&[
        "coverage", "--used", "--files", "--lines", "lib", "source", "--min", "90",
    ])
    .assert()
    .success()
    .stdout(predicate::str::contains("total (2 pairs)"))
    .stdout(predicate::str::contains("a.txt"))
    .stdout(predicate::str::contains("b.txt"))
    .stdout(predicate::str::contains("page#three"))
    .stderr(predicate::str::contains("--lines needs exactly one file"));
    let usage = &p.json(&["coverage", "--used", "lib", "source"])["usage"];
    assert_eq!(usage["counts"]["matched"], 41);
    assert_eq!(usage["counts"]["unused"], 2);
    assert_eq!(usage["counts"]["excluded"], 10);
    assert_eq!(usage["broad"], 1);
}

#[test]
fn subject_totals_count_covered_lines_and_report_skipped_directory_subjects() {
    let p = usage_project();
    let summary = p.json(&["coverage", "page", "source", "lib"]);
    let report = &summary["coverage"];
    assert_eq!(summary["version"], 1);
    assert_eq!(report["reports"].as_array().unwrap().len(), 2);
    assert_eq!(report["counts"]["matched"], 6);
    assert_eq!(report["counts"]["uncovered"], 41);
    assert_eq!(report["counts"]["excluded"], 10);
    assert_eq!(report["ratio"], 6.0 / 47.0);
    assert_eq!(report["skipped"].as_array().unwrap().len(), 1);
    assert_eq!(report["skipped"][0]["id"], "lib");
    p.cmd(&["coverage", "page", "source", "lib", "--min", "13"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("12.8%"))
        .stdout(predicate::str::contains("total (2 pairs)"))
        .stdout(predicate::str::contains("skipped 1 pair(s)"));
    p.cmd(&["coverage", "page", "source", "lib", "--min", "12"])
        .assert()
        .success()
        .stdout(predicate::str::contains("total (2 pairs)"));
}

#[test]
fn requirement_reports_distinguish_satisfied_and_uncovered_requirements() {
    let p = Project::new();
    p.write("req.md", "MFA is required.\nLogs must be kept.\n");
    p.write(
        "req.md.evid",
        r#"
version = 1
id = "req"

[[extensions.assess.requirements]]
id = "login-mfa"
select = { lines = "1" }

[[extensions.assess.requirements]]
id = "audit-logs"
select = { lines = "2" }
"#,
    );
    p.write("design.md", "Use TOTP at login.\n");
    p.write(
        "design.md.evid",
        r#"
version = 1
id = "design"

[[claims]]
id = "totp"
select = { whole = true }
evidence = [{ ref = "req", select = { lines = "1" }, extensions.assess.satisfies = "login-mfa" }]
"#,
    );
    p.pin(&["design"]);
    let report = &p.json(&["coverage", "--requirements", "req"])["requirements"];
    assert_eq!(report["id"], "req");
    assert_eq!(report["ratio"], 0.5);
    assert_eq!(report["requirements"][0]["state"], "matched");
    assert_eq!(report["requirements"][0]["claims"][0]["claim"], "totp");
    assert_eq!(report["requirements"][1]["state"], "none");
    assert_eq!(
        report["requirements"][1]["claims"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    p.cmd(&["coverage", "--requirements", "req", "--min", "50"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "50.0% of 2 requirement(s) matched",
        ))
        .stdout(predicate::str::contains("design#totp (matched)"))
        .stdout(predicate::str::contains("audit-logs"));
    p.cmd(&["coverage", "--requirements", "req", "--min", "51", "--json"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("\"requirements\""));
    p.cmd(&["coverage", "--requirements", "req", "design"])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "--requirements takes exactly one target",
        ));
}

#[test]
fn coverage_totals_mix_claim_states_and_weight_different_subject_sizes() {
    let p = Project::new();
    p.write(
        ".evidence/config.toml",
        "[extensions.assess.coverage]\nbroad_min_lines = 3\nbroad_share = 0.5\n",
    );
    for (id, text) in [
        ("proof", "one\ntwo\nthree\nfour\nappendix\n"),
        ("changing", "the original result\n"),
        ("removed", "the earlier report\n"),
        ("wide", "first\nsecond\nthird\nfourth\nfifth\nsixth\n"),
    ] {
        p.write(&format!("{id}.txt"), text);
        p.write(
            &format!("{id}.txt.evid"),
            &format!("version = 1\nid = {id:?}\n"),
        );
    }
    p.write(
        "proof.txt.evid",
        "version = 1\nid = 'proof'\n[[extensions.assess.scope]]\nselect = { lines = '5' }\nexclude = true\n",
    );
    p.write(
        "first.txt",
        "primary\nmatched\nstale\nbroken\nexcluded\nuncovered\n",
    );
    p.write(
        "first.txt.evid",
        r"version = 1
id = 'first'

[[primary]]
select = { lines = '1' }

[[claims]]
id = 'matched'
select = { lines = '2' }
evidence = [{ ref = 'proof', select = { lines = '1' } }]

[[claims]]
id = 'stale'
select = { lines = '3' }
evidence = [{ ref = 'proof', select = { lines = '2' } }, 'changing']

[[claims]]
id = 'broken'
select = { lines = '4' }
evidence = [{ ref = 'proof', select = { lines = '3' } }, 'removed']

[[extensions.assess.scope]]
select = { lines = '5' }
exclude = true
",
    );
    p.write(
        "second.txt",
        "wide citation\nadditional detail\nuncovered\n",
    );
    p.write(
        "second.txt.evid",
        r"version = 1
id = 'second'
[[claims]]
id = 'wide'
select = { lines = '1-2' }
evidence = ['wide']
",
    );
    p.pin(&["first", "second"]);
    p.write("changing.txt", "the revised result\n");
    std::fs::remove_file(p.dir.child("removed.txt.evid").path()).unwrap();

    let result = p.json(&["coverage", "first", "second"]);
    let coverage = &result["coverage"];
    assert_eq!(
        coverage["counts"],
        serde_json::json!({"matched": 3, "primary": 1, "stale": 1, "broken": 1, "uncovered": 2, "excluded": 1})
    );
    assert_eq!(coverage["ratio"], 0.5);
    assert_eq!(coverage["evidence_ratio"], 0.375);
    assert_eq!(coverage["narrow_ratio"], 0.25);
    assert_eq!(coverage["narrow_evidence_ratio"], 0.125);
    assert_eq!(coverage["broad"], 1);
    assert_eq!(coverage["skipped"], serde_json::json!([]));
    p.cmd(&["coverage", "first", "second", "--min", "50"])
        .assert()
        .success();
    p.cmd(&["coverage", "first", "second", "--min", "50.1"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("50.0%"));

    let result = p.json(&["coverage", "--used", "proof", "--from", "first"]);
    let usage = &result["usage"];
    assert_eq!(
        usage["counts"],
        serde_json::json!({"matched": 1, "stale": 1, "broken": 1, "unused": 1, "excluded": 1})
    );
    assert_eq!(usage["ratio"], 0.75);
    assert_eq!(usage["matched_ratio"], 0.25);
    assert_eq!(usage["narrow_ratio"], 0.75);
    p.cmd(&[
        "coverage", "--used", "proof", "--from", "first", "--min", "25",
    ])
    .assert()
    .success();
    p.cmd(&[
        "coverage", "--used", "proof", "--from", "first", "--min", "25.1",
    ])
    .assert()
    .code(1)
    .stdout(predicate::str::contains("75.0%"));
}
