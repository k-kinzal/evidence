//! Subject coverage from the adopted versions and claim freshness.
#![cfg(test)]
#![cfg(unix)]

use evidence::state::RunStatus;
use evidence::{ClaimState, Currency};
use evidence_assess::report::{LineStatus, coverage};

mod support;
use support::Fixture;

impl Fixture {
    fn currency(&self, id: &str) -> Currency {
        let p = self.project();
        p.status(p.get(id).unwrap()).currency
    }

    /// upstream/vulns.json (outside evidence) -> raw (fetched with `cp`) -> high (filtered with
    /// `jq`) -> report.md (editable, with a claim on `high`).
    fn pipeline(&self) {
        self.write(
            "upstream/vulns.json",
            r#"[{"id":"CVE-1","severity":"high"},{"id":"CVE-2","severity":"low"}]"#,
        );
        self.write(
            "schemas/vulns.schema.json",
            r#"{"type":"array","items":{"type":"object","required":["id","severity"]}}"#,
        );
        self.write(
            "data/raw.json.evid",
            r#""$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "raw"

[evidence]
by = "fetch"

[commands.fetch]
run = ["cp", "../upstream/vulns.json", "{output}"]

[commands.fetch.verify]
run = ["jq", "-e", "length > 0", "{output}"]

[commands.fetch.reproduce]
locate = { path = "upstream/vulns.json" }

[commands.fetch.refresh]
interval = "1h"
"#,
        );
        self.write(
            "data/high.json.evid",
            r#""$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "high"

[evidence]
by = "filter"
from = "raw"

[commands.filter]
run = ["jq", "[.[] | select(.severity == \"high\")]", "{input.raw}"]
stdout = true
"#,
        );
        self.write(
            "reports/triage.md",
            "# Triage\n\n## Findings\n\nCVE-1 is high severity.\n\n## Background\n\nWritten by the team.\n\nUnbacked remark.\n",
        );
        self.write(
            "reports/triage.md.evid",
            r#""$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "triage"

[evidence]
id = "findings"
at = "heading:## Findings"
from = "high#json:/0"
"#,
        );
    }
}

#[test]
fn coverage_follows_the_pipeline_update_and_pin() {
    let fx = Fixture::new();
    fx.pipeline();

    // First update runs everything in dependency order.
    let report = fx.update(|_| {});
    let ran: Vec<_> = report
        .runs
        .iter()
        .map(|r| (r.id.as_str(), r.status))
        .collect();
    assert_eq!(
        ran,
        vec![
            ("raw", Some(RunStatus::Changed)),
            ("high", Some(RunStatus::Changed))
        ]
    );
    assert!(fx.read("data/high.json").contains("CVE-1"));
    assert!(!fx.read("data/high.json").contains("CVE-2"));
    // Local state is separate from the untouched evidence definition.
    let evid = fx.read("data/raw.json.evid");
    assert!(evid.contains("id = \"raw\""));
    assert!(!evid.contains("[state"));
    assert!(!evid.contains("snapshot = \"sha256:"));
    assert!(
        evid.contains("path = \"upstream/vulns.json\""),
        "locator: {evid}"
    );
    let project = fx.project();
    let raw = project.get("raw").unwrap().state();
    assert!(raw.content.is_some());
    assert_eq!(raw.runs["fetch"].locator["path"], "upstream/vulns.json");
    assert_eq!(
        project
            .version_log("raw", None, false)
            .unwrap()
            .iter()
            .filter(|entry| entry.record.kind == evidence::RecordKind::Run)
            .count(),
        1
    );

    // Nothing is due or stale now.
    assert!(fx.update(|_| {}).runs.is_empty());

    // The report is not pinned yet: stale claim.
    assert_eq!(fx.currency("triage"), Currency::Stale);
    fx.pin(&["triage"]);
    assert_eq!(fx.currency("triage"), Currency::Ok);
    let p = fx.project();
    let cov = coverage(&p, p.get("triage").unwrap()).unwrap();
    assert_eq!(cov.counts.matched, 2, "{:?}", cov.segments);
    assert_eq!(cov.counts.uncovered, 4);
    assert_eq!(cov.counts.total(), 6);
    assert!((cov.ratio - 1.0 / 3.0).abs() < f64::EPSILON);
    assert_eq!(cov.lines[0], LineStatus::Uncovered);
    assert_eq!(
        [cov.lines[0].as_str(), cov.lines[4].as_str()],
        ["uncovered", "matched"]
    );

    // An upstream change irrelevant to the claimed fragment keeps the claim covered.
    fx.write(
        "upstream/vulns.json",
        r#"[{"id":"CVE-1","severity":"high"},{"id":"CVE-3","severity":"low"}]"#,
    );
    let report = fx.update(|o| o.force = true);
    assert_eq!(report.runs.len(), 2, "forced raw, then high cascades");
    assert_eq!(report.runs[1].status, Some(RunStatus::Unchanged));
    assert_eq!(fx.currency("triage"), Currency::Ok);

    // A relevant change makes the report stale, pointing at the claim's reference.
    fx.write(
        "upstream/vulns.json",
        r#"[{"id":"CVE-1","severity":"high","fixed":true}]"#,
    );
    let report = fx.update(|o| o.targets = vec!["data/raw.json".into()]);
    assert_eq!(
        report.runs.len(),
        2,
        "explicit path, then cascade to `high`"
    );
    assert_eq!(report.affected, vec!["triage".to_owned()]);
    let p = fx.project();
    let st = p.status(p.get("triage").unwrap());
    assert_eq!(st.currency, Currency::Stale);
    assert_eq!(st.currency.to_string(), "stale");
    let findings = st.claims.iter().find(|c| c.id == "findings").unwrap();
    assert_eq!(findings.state, ClaimState::Stale);
    assert_eq!(findings.state.to_string(), "stale");
    assert_eq!(findings.reasons[0].code, "reference-changed");
    let stale = coverage(&p, p.get("triage").unwrap()).unwrap();
    assert_eq!(stale.lines[4].as_str(), "stale");
    assert_eq!(stale.counts.stale, 2);
    assert_eq!(stale.counts.total(), 6);
    assert_eq!(stale.ratio.to_bits(), 0.0_f64.to_bits());
    assert!(
        findings.reasons[0].message.contains("high#json:/0"),
        "{:?}",
        findings.reasons
    );
}

#[test]
fn coverage_breadth_and_ratios_ignore_blank_lines() {
    let fx = Fixture::new();
    let set_breadth = |minimum, share| {
        fx.write(
            ".evidence/config.local.toml",
            &format!(
                "[extensions.assess.coverage]\nbroad_min_lines = {minimum}\nbroad_share = {share}\n"
            ),
        );
    };
    set_breadth(8, 0.5);
    fx.write("anchors.txt", "verified reference\n");
    fx.write(
        "anchors.txt.evid",
        "\"$schema\" = 'https://evidence-cli.github.io/schemas/v1/evid.schema.json'\nid = 'anchors'\n",
    );
    fx.write(
        "report.txt",
        "one\n\nthree\nfour\nfive\nsix\nseven\neight\nnine\n",
    );
    fx.write(
        "report.txt.evid",
        r#""$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "report"

[[evidence]]
id = "broad"
at = "lines:1-6"
from = "anchors#lines:1"

[[evidence]]
id = "narrow"
at = "lines:7"
from = "anchors#lines:1"
"#,
    );
    fx.pin(&["report"]);
    let coverage = || {
        let project = fx.project();
        coverage(&project, project.get("report").unwrap()).unwrap()
    };
    let report = coverage();
    assert_eq!(report.counts.total(), 8);
    assert_eq!(report.counts.matched, 6);
    assert_eq!(report.counts.uncovered, 2);
    assert!((report.ratio - 0.75).abs() < f64::EPSILON);
    assert!((report.narrow_ratio - 0.125).abs() < f64::EPSILON);
    assert_eq!(report.broad.len(), 1, "{:?}", report.broad);
    let wide = &report.broad[0];
    assert_eq!(wide.claim, "report#broad");
    assert_eq!(wide.target, "report");
    assert_eq!(wide.path, None);
    assert_eq!(wide.lines, (1, 6));
    assert_eq!((wide.selected, wide.total), (5, 8));
    assert!((wide.share - 0.625).abs() < f64::EPSILON);

    set_breadth(9, 0.5);
    let short = coverage();
    assert!(short.broad.is_empty());
    assert!((short.narrow_ratio - 0.75).abs() < f64::EPSILON);
    set_breadth(8, 0.625);
    let boundary = coverage();
    assert!(boundary.broad.is_empty());
    assert!((boundary.narrow_ratio - 0.75).abs() < f64::EPSILON);
    set_breadth(8, 0.5);

    std::fs::remove_file(fx.root.join("anchors.txt.evid")).unwrap();
    let broken = coverage();
    assert_eq!(broken.counts.total(), 8);
    assert_eq!(broken.counts.broken, 6);
    assert_eq!(broken.counts.matched, 0);
    assert_eq!(broken.lines[4].as_str(), "broken");
    assert_eq!(broken.ratio.to_bits(), 0.0_f64.to_bits());
    assert_eq!(broken.narrow_ratio.to_bits(), 0.0_f64.to_bits());

    // Omitting `at` selects the whole subject.
    let definition = fx.read("report.txt.evid");
    fx.write(
        "report.txt.evid",
        &definition.replace("at = \"lines:1-6\"\n", ""),
    );
    let whole = coverage();
    assert_eq!(whole.broad.len(), 1);
    assert_eq!(whole.broad[0].lines, (1, 9));
    assert_eq!((whole.broad[0].selected, whole.broad[0].total), (8, 8));
    assert!((whole.broad[0].share - 1.0).abs() < f64::EPSILON);
}
