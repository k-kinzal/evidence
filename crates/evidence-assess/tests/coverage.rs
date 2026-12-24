//! Coverage reports through the assessment extension.
#![cfg(test)]
#![cfg(unix)]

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
        self.write(
            "high.json.evid",
            "\"$schema\" = \"https://evidence-cli.github.io/schemas/v1/evid.schema.json\"\nid = \"high\"\n",
        );
        self.write(
            "report.md",
            "# Report\n\n## Findings\n\nCVE-1 is high.\n\nUnbacked.\n",
        );
        self.write(
            "report.md.evid",
            concat!(
                "\"$schema\" = \"https://evidence-cli.github.io/schemas/v1/evid.schema.json\"\n",
                "id = \"report\"\n\n",
                "[evidence]\n",
                "id = \"findings\"\n",
                "at = \"heading:## Findings\"\n",
                "from = \"high\"\n",
            ),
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

#[test]
fn lines_of_unpinned_work_are_read_from_the_measured_version() {
    let p = Project::new();
    p.pipeline();
    for targets in [&["report"][..], &["report", "high"]] {
        let mut args = vec!["coverage", "--lines"];
        args.extend_from_slice(targets);
        p.cmd(&args)
            .assert()
            .success()
            .stdout(predicate::str::contains("CVE-1 is high."));
    }
}

#[test]
fn subject_coverage_and_verification_use_the_same_measurement_policy() {
    use evidence::Extension as _;
    use evidence_assess::{Assess, AssessReport, AssessRequest};
    let p = Project::new();
    let schema = evidence::format::EVID_SCHEMA_URL;
    for (name, policy) in [("one", "1"), ("two", "40")] {
        p.write(&format!("{name}.txt"), "one\n\nthree\n");
        p.write(&format!("{name}.txt.evid"), &format!(
            "\"$schema\" = '{schema}'\nid = '{name}'\n[meta.assess.coverage]\nbroad_min_lines = {policy}\n[evidence]\nid = 'whole'\nfrom = ['proof#lines:1', 'proof#lines:2']\n"
        ));
    }
    p.write("proof.txt", "one\nthree\n");
    p.write("proof.txt.evid", &format!("\"$schema\" = '{schema}'\nid = 'proof'\n[meta.assess.coverage]\nbroad_min_lines = 1\nbroad_share = 0.0\n"));
    p.pin(&["one", "two"]);
    let report = p.json(&["coverage", "one", "two"]);
    let checks = p.json(&["verify", "one", "two", "--no-decision"]);
    for (index, name, narrow) in [(0, "one", 0.0), (1, "two", 1.0)] {
        let cli = &report["coverage"]["reports"][index];
        let saved = &checks["knowledge"][index]["report"]["coverage"];
        assert_eq!(cli["id"], name);
        assert_eq!(cli["counts"]["matched"], 2);
        assert_eq!(cli["narrow_ratio"], narrow);
        assert_eq!(saved["matched"], 2);
        assert_eq!(saved["narrow_matched"], 2 * index);
        assert_eq!(cli["claims"].as_array().unwrap().len(), 1);
        assert_eq!(cli["claims"][0]["references"].as_array().unwrap().len(), 2);
        let AssessReport::Coverage { subject, .. } = Assess::default()
            .call(
                p.dir.path(),
                AssessRequest::Coverage {
                    target: name.to_owned(),
                },
            )
            .unwrap()
        else {
            panic!("expected coverage report");
        };
        let coverage = subject.unwrap();
        assert!((coverage.narrow_ratio - narrow).abs() < f64::EPSILON);
        assert_eq!(coverage.broad.len(), 1 - index);
    }
    assert_eq!(report["coverage"]["narrow_ratio"], 0.5);
    // Usage is measured on proof with proof's policy. Each source selected two ranges.
    let used = p.json(&["coverage", "--used", "proof"]);
    assert_eq!(
        used["usage"]["reports"][0]["broad"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    let broad = p.json(&["coverage", "--broad", "one", "two", "proof"]);
    assert_eq!(broad["broad"]["broad"].as_array().unwrap().len(), 5);
    assert_eq!(broad["broad"]["overrides"]["one"]["broad_min_lines"], 1);
    assert_eq!(broad["broad"]["overrides"]["proof"]["broad_share"], 0.0);
}

#[test]
fn verify_reports_when_no_checks_were_performed() {
    let p = Project::new();
    p.pipeline();
    let text = p.stdout(&["verify", "report", "--no-decision", "--no-coverage"]);
    assert!(text.contains("no checks performed"), "{text}");
    assert!(text.starts_with("skip"));
}

/// A source of 40 numbered lines, a directory subject, and a page whose entries cite them.
fn usage_project() -> Project {
    let p = Project::new();
    let source: String = (1..=40).fold(String::new(), |mut s, i| {
        use std::fmt::Write as _;
        let _ = writeln!(s, "line {i}");
        s
    });
    p.write("source.txt", &source);
    p.write(
        "source.txt.evid",
        "\"$schema\" = \"https://evidence-cli.github.io/schemas/v1/evid.schema.json\"\nid = \"source\"\n",
    );
    p.write("lib/a.txt", "alpha\nbeta\n");
    p.write("lib/b.txt", "gamma\n");
    p.write(
        "lib.evid",
        "\"$schema\" = \"https://evidence-cli.github.io/schemas/v1/evid.schema.json\"\nid = \"lib\"\nsubject = \"lib\"\nformat = \"directory\"\n",
    );
    p.write(
        "page.md",
        "# Page\n\n## One\n\nx\n\n## Two\n\ny\n\n## Three\n\nz\n",
    );
    p.write(
        "page.md.evid",
        concat!(
            "\"$schema\" = \"https://evidence-cli.github.io/schemas/v1/evid.schema.json\"\n",
            "id = \"page\"\n\n",
            "[[evidence]]\nid = \"one\"\nat = \"heading:## One\"\n",
            "from = \"source#lines:1-10\"\n\n",
            "[[evidence]]\nid = \"two\"\nat = \"heading:## Two\"\n",
            "from = \"lib:a.txt#lines:2\"\n\n",
            "[[evidence]]\nid = \"three\"\nat = \"heading:## Three\"\n",
            "from = \"source\"\n",
        ),
    );
    p.pin(&["page"]);
    p
}

#[test]
fn usage_coverage_follows_selected_ranges() {
    let p = usage_project();
    let u = &p.json(&["coverage", "--used", "source"])["usage"];
    // The whole-file reference selects all 40 lines.
    assert_eq!(u["counts"]["matched"], 40);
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

    // Only the entries of the given knowledge count.
    let u = &p.json(&["coverage", "--used", "source", "--from", "lib"])["usage"];
    assert_eq!(u["counts"]["matched"], 0);
    p.cmd(&["coverage", "--used", "source", "--min", "50"])
        .assert()
        .success();
}

#[test]
fn broad_ranges_are_reported_according_to_config_threshold() {
    let p = usage_project();
    p.cmd(&["coverage", "--broad"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("page#three"));
    let broad = &p.json(&["coverage", "--broad", "source"])["broad"];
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
}

#[test]
fn coverage_uses_the_adopted_text_for_produced_subjects() {
    let p = Project::new();
    p.write("original.txt", "Line one\nLine two\n");
    p.write(
        "generated.txt.evid",
        r#""$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "generated"

[evidence]
by = "collect"

[commands.collect]
run = ["cp", "original.txt", "{output}"]
"#,
    );
    let report = evidence::Project::open(p.dir.path())
        .unwrap()
        .update(&evidence::UpdateOptions::default())
        .unwrap();
    assert_eq!(
        report.runs[0].status,
        Some(evidence::state::RunStatus::Changed)
    );
    p.write("generated.txt", "Unadopted edit\n");
    p.cmd(&["coverage", "--lines", "generated"])
        .assert()
        .success()
        .stdout(predicate::str::contains("uncovered     1 | Line one"))
        .stdout(predicate::str::contains("uncovered     2 | Line two"))
        .stdout(predicate::str::contains("Unadopted edit").not())
        .stderr(predicate::str::contains(
            "coverage is of the adopted version",
        ));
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
    .stdout(predicate::str::contains("total (2 subjects)"))
    .stdout(predicate::str::contains("a.txt"))
    .stdout(predicate::str::contains("b.txt"))
    .stdout(predicate::str::contains("page#three"))
    .stderr(predicate::str::contains("--lines needs exactly one file"));
    let usage = &p.json(&["coverage", "--used", "lib", "source"])["usage"];
    assert_eq!(usage["counts"]["matched"], 41);
    assert_eq!(usage["counts"]["unused"], 2);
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
    assert_eq!(report["ratio"], 6.0 / 47.0);
    assert_eq!(report["skipped"].as_array().unwrap().len(), 1);
    assert_eq!(report["skipped"][0]["id"], "lib");
    p.cmd(&["coverage", "page", "source", "lib", "--min", "13"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("12.8%"))
        .stdout(predicate::str::contains("total (2 subjects)"))
        .stdout(predicate::str::contains("skipped 1 subject(s)"));
    p.cmd(&["coverage", "page", "source", "lib", "--min", "12"])
        .assert()
        .success()
        .stdout(predicate::str::contains("total (2 subjects)"));
}

#[test]
fn coverage_totals_mix_claim_states_and_weight_different_subject_sizes() {
    let p = Project::new();
    p.write(
        ".evidence/config.toml",
        "[extensions.assess.coverage]\nbroad_min_lines = 3\nbroad_share = 0.5\n",
    );
    for (id, text) in [
        ("proof", "one\ntwo\nthree\nfour\n"),
        ("changing", "the original result\n"),
        ("removed", "the earlier report\n"),
        ("wide", "first\nsecond\nthird\nfourth\nfifth\nsixth\n"),
    ] {
        p.write(&format!("{id}.txt"), text);
        p.write(
            &format!("{id}.txt.evid"),
            &format!(
                "\"$schema\" = \"https://evidence-cli.github.io/schemas/v1/evid.schema.json\"\nid = {id:?}\n"
            ),
        );
    }
    p.write(
        "first.txt",
        "matched\nstale\nbroken\nuncovered\nuncovered2\n",
    );
    p.write(
        "first.txt.evid",
        r#""$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "first"

[[evidence]]
id = "matched"
at = "lines:1"
from = "proof#lines:1"

[[evidence]]
id = "stale"
at = "lines:2"
from = ["proof#lines:2", "changing"]

[[evidence]]
id = "broken"
at = "lines:3"
from = ["proof#lines:3", "removed"]
"#,
    );
    p.write(
        "second.txt",
        "wide citation\nadditional detail\nuncovered\n",
    );
    p.write(
        "second.txt.evid",
        r#""$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "second"

[evidence]
id = "wide"
at = "lines:1-2"
from = "wide"
"#,
    );
    p.pin(&["first", "second"]);
    p.write("changing.txt", "the revised result\n");
    std::fs::remove_file(p.dir.child("removed.txt.evid").path()).unwrap();

    let result = p.json(&["coverage", "first", "second"]);
    let coverage = &result["coverage"];
    assert_eq!(
        coverage["counts"],
        serde_json::json!({"matched": 3, "suspect": 0, "stale": 1, "broken": 1, "uncovered": 3})
    );
    assert_eq!(coverage["ratio"], 0.375);
    assert_eq!(coverage["narrow_ratio"], 0.125);
    assert_eq!(coverage["broad"], 1);
    assert_eq!(coverage["skipped"], serde_json::json!([]));
    p.cmd(&["coverage", "first", "second", "--min", "37"])
        .assert()
        .success();
    p.cmd(&["coverage", "first", "second", "--min", "38"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("37.5%"));

    let result = p.json(&["coverage", "--used", "proof", "--from", "first"]);
    let usage = &result["usage"];
    assert_eq!(
        usage["counts"],
        serde_json::json!({"matched": 1, "suspect": 0, "stale": 1, "broken": 1, "unused": 1})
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

#[test]
fn overlapping_claims_count_lines_once_and_checks_use_unrounded_shares() {
    let p = Project::new();
    let schema = evidence::format::EVID_SCHEMA_URL;
    p.write("proof.txt", "a\nb\nc\n");
    p.write(
        "proof.txt.evid",
        &format!("\"$schema\" = '{schema}'\nid = 'proof'\n"),
    );
    p.write("note.txt", "a\n \nb\nc\n");
    p.write(
        "note.txt.evid",
        &format!(
            r#""$schema" = "{schema}"
id = "note"

[meta.assess.coverage]
broad_min_lines = 3

[[evidence]]
id = "broad"
at = "lines:1-3"
from = "proof"

[[evidence]]
id = "narrow"
at = "lines:1"
from = "proof#lines:1"

[[evidence]]
id = "last"
at = "lines:4"
from = "proof#lines:3"
"#
        ),
    );
    p.pin(&["note#narrow", "note#last"]);
    let cli = p.json(&["coverage", "note"]);
    let coverage = &cli["coverage"];
    assert_eq!(
        coverage["counts"],
        serde_json::json!({"matched": 1, "suspect": 0, "stale": 2, "broken": 0, "uncovered": 0})
    );
    assert_eq!(
        coverage["segments"][0]["claims"],
        serde_json::json!(["broad", "narrow"])
    );
    assert_eq!(coverage["segments"][1]["start"], 2);
    assert_eq!(coverage["segments"][1]["end"], 3);
    assert_eq!(coverage["narrow_ratio"], 2.0 / 3.0);
    let saved = p.json(&["verify", "note", "--no-decision"]);
    let observed = &saved["knowledge"][0]["report"]["coverage"];
    assert_eq!(observed["matched"], 1);
    assert_eq!(observed["narrow_matched"], 2);
    assert_eq!(observed["stale"], 2);
    for (threshold, exit) in [("33.333333333333336", 0), ("33.34", 1)] {
        p.cmd(&["coverage", "note", "--min", threshold])
            .assert()
            .code(exit);
        p.cmd(&["verify", "note", "--no-decision", "--min", threshold])
            .assert()
            .code(exit);
    }
}

#[test]
fn lines_of_unreliable_entries_are_counted_apart_from_their_status() {
    let p = Project::new();
    let schema = "\"$schema\" = \"https://evidence-cli.github.io/schemas/v1/evid.schema.json\"\n";
    p.write("note.md", "Guess.\nSourced.\n");
    p.write("source.md", "Sourced.\n");
    p.write("source.md.evid", &format!("{schema}id = \"source\"\n"));
    p.write(
        "note.md.evid",
        &format!("{schema}id = \"note\"\n[[evidence]]\nid = \"guess\"\nat = \"lines:1\"\nunreliable = \"no source\"\n[[evidence]]\nid = \"sourced\"\nat = \"lines:2\"\nfrom = \"source\"\n"),
    );
    p.pin(&["note"]);
    let report = p.json(&["coverage", "note"]);
    let report = &report["coverage"];
    assert_eq!(report["counts"]["matched"], 2, "{report}");
    assert_eq!(report["counts"]["unreliable"], 1);
    assert_eq!(report["ratio"], 1.0);
    assert_eq!(report["unreliable"][0]["reason"], "no source");
    let text = p.stdout(&["coverage", "note"]);
    assert!(text.contains("unreliable guess  no source"), "{text}");
}

#[test]
#[cfg(unix)]
fn generated_lines_are_unreliable_as_far_as_the_lineage_tells() {
    let p = Project::new();
    let schema = "\"$schema\" = \"https://evidence-cli.github.io/schemas/v1/evid.schema.json\"\n";
    p.write("a.txt", "guess\nfact\n");
    p.write(
        "a.txt.evid",
        &format!("{schema}id = \"a\"\n[[evidence]]\nid = \"m\"\nat = \"lines:1\"\nunreliable = \"estimate\"\n"),
    );
    p.write("lineage", "{\"version\":1,\"complete\":[\"a\"]}\n{\"at\":\"lines:1\",\"from\":[\"a#lines:2\"]}\n{\"at\":\"lines:2\",\"from\":[\"a#lines:1\"]}\n");
    for (report, unreliable) in [("cp lineage $2", 1), ("true", 2)] {
        let argument = if unreliable == 1 {
            ", \"{lineage}\""
        } else {
            ""
        };
        p.write(
            "b.txt.evid",
            &format!("{schema}id = \"b\"\n[evidence]\nby = \"g\"\nfrom = \"a\"\n[commands.g]\nrun = [\"sh\", \"-c\", \"sort $0 > $1 && {report}\", \"{{input}}\", \"{{output}}\"{argument}]\n"),
        );
        let mut project = evidence::Project::open(p.dir.path()).unwrap();
        let updated = project.update(&evidence::UpdateOptions::default()).unwrap();
        assert!(!updated.has_failures(), "{updated:?}");
        let coverage = p.json(&["coverage", "b"]);
        assert_eq!(
            coverage["coverage"]["counts"]["unreliable"], unreliable,
            "{coverage}"
        );
    }
}
