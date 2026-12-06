//! Subject coverage from the adopted versions and claim freshness.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use evidence::format::RunStatus;
use evidence::{ClaimHealth, Health};
use evidence_assess::report::{LineStatus, coverage};

mod support;
use support::Fixture;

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
    assert!(evid.starts_with("version = 1\nid = \"raw\""));
    assert!(!evid.contains("[state"));
    assert!(!evid.contains("snapshot = \"sha256:"));
    assert!(
        evid.contains("path = \"upstream/vulns.json\""),
        "locator: {evid}"
    );
    let project = fx.project();
    let raw = project.pair("raw").unwrap().file.state();
    assert!(raw.content.is_some());
    assert_eq!(raw.runs["fetch"].locator["path"], "upstream/vulns.json");
    assert_eq!(
        project
            .version_log("raw", None, false)
            .unwrap()
            .iter()
            .filter(|entry| entry.record.kind == evidence::distributed::RecordKind::Run)
            .count(),
        1
    );

    // Nothing is due or stale now.
    assert!(fx.update(|_| {}).runs.is_empty());

    // The report is not pinned yet: stale claim; primary lines count as primary.
    assert_eq!(fx.health("triage"), Health::Stale);
    fx.pin(&["triage"]);
    assert_eq!(fx.health("triage"), Health::Ok);
    let p = fx.project();
    let cov = coverage(&p, p.pair("triage").unwrap()).unwrap();
    assert_eq!(cov.counts.matched, 2, "{:?}", cov.segments);
    assert_eq!(cov.counts.primary, 1, "line 9 (line 10 is blank)");
    assert_eq!(
        cov.counts.uncovered, 3,
        "title, the Background heading, and the unbacked remark"
    );
    assert_eq!(cov.counts.total(), 6);
    assert!((cov.ratio - 0.5).abs() < f64::EPSILON);
    assert!((cov.evidence_ratio - 1.0 / 3.0).abs() < f64::EPSILON);
    assert_eq!(cov.lines[0], LineStatus::Uncovered);
    assert_eq!(
        [
            cov.lines[0].as_str(),
            cov.lines[4].as_str(),
            cov.lines[8].as_str()
        ],
        ["uncovered", "matched", "primary"]
    );

    // An upstream change irrelevant to the claimed fragment keeps the claim covered.
    fx.write(
        "upstream/vulns.json",
        r#"[{"id":"CVE-1","severity":"high"},{"id":"CVE-3","severity":"low"}]"#,
    );
    let report = fx.update(|o| o.force = true);
    assert_eq!(report.runs.len(), 2, "forced raw, then high cascades");
    assert_eq!(report.runs[1].status, Some(RunStatus::Unchanged));
    assert_eq!(fx.health("triage"), Health::Ok);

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
    let st = p.status(p.pair("triage").unwrap());
    assert_eq!(st.health, Health::Stale);
    assert_eq!(st.health.to_string(), "stale");
    let findings = st.claims.iter().find(|c| c.id == "findings").unwrap();
    assert_eq!(findings.health, ClaimHealth::Stale);
    assert_eq!(findings.health.to_string(), "stale");
    assert_eq!(findings.reasons[0].code, "reference-changed");
    let stale = coverage(&p, p.pair("triage").unwrap()).unwrap();
    assert_eq!(stale.lines[4].as_str(), "stale");
    assert_eq!(stale.counts.stale, 2);
    assert_eq!(stale.counts.total(), 6);
    assert!((stale.ratio - 1.0 / 6.0).abs() < f64::EPSILON);
    assert_eq!(stale.evidence_ratio.to_bits(), 0.0_f64.to_bits());
    assert!(
        findings.reasons[0].message.contains("high#json_pointer=/0"),
        "{:?}",
        findings.reasons
    );
}

#[test]
fn coverage_json_records_excluded_lines_only_when_they_exist() {
    let fx = Fixture::new();
    fx.write("scope.txt", "included\nsecond line\n\n");
    let definition = r#"version = 1
id = "scope"
[[primary]]
select = { lines = "1" }
"#;
    fx.write("scope.txt.evid", definition);
    let coverage = || {
        let project = fx.project();
        coverage(&project, project.pair("scope").unwrap()).unwrap()
    };
    let all = coverage();
    assert_eq!(all.counts.total(), 2);
    assert_eq!(all.lines[1], LineStatus::Uncovered);
    assert!(
        serde_json::to_value(&all).unwrap()["counts"]
            .get("excluded")
            .is_none()
    );

    fx.write(
        "scope.txt.evid",
        &format!(
            "{definition}\n[[extensions.assess.scope]]\nselect = {{ lines = '2' }}\nexclude = true\n\
             \n[[primary]]\nselect = {{ lines = '2-3' }}\n"
        ),
    );
    let scoped = coverage();
    assert_eq!(scoped.counts.total(), 1);
    assert_eq!(scoped.counts.primary, 1);
    assert_eq!(scoped.lines[1].as_str(), "excluded");
    assert!((scoped.ratio - 1.0).abs() < f64::EPSILON);
    assert!((scoped.narrow_ratio - 1.0).abs() < f64::EPSILON);
    assert_eq!(
        serde_json::to_value(&scoped).unwrap()["counts"]["excluded"],
        1
    );
}

#[test]
fn coverage_breadth_and_ratios_ignore_blank_and_excluded_lines() {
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
    fx.write("anchors.txt.evid", "version = 1\nid = 'anchors'\n");
    fx.write(
        "report.txt",
        "one\n\nthree\nfour\nfive\nsix\nseven\neight\nnine\nten\n",
    );
    fx.write(
        "report.txt.evid",
        r"version = 1
id = 'report'

[[extensions.assess.scope]]
select = { lines = '4' }
exclude = true

[[primary]]
select = { lines = '9' }

[[claims]]
id = 'broad'
select = { lines = '1-7' }
extensions.assess.broad = 'Single reference for this section'
evidence = [{ ref = 'anchors', select = { lines = '1' } }]

[[claims]]
id = 'narrow'
select = { lines = '8' }
evidence = [{ ref = 'anchors', select = { lines = '1' } }]
",
    );
    fx.pin(&["report"]);
    let coverage = || {
        let project = fx.project();
        coverage(&project, project.pair("report").unwrap()).unwrap()
    };
    let report = coverage();
    assert_eq!(report.counts.total(), 8);
    assert_eq!(report.counts.excluded, 1);
    assert_eq!(report.lines[3], LineStatus::Excluded);
    assert_eq!(report.counts.matched, 6);
    assert_eq!(report.counts.primary, 1);
    assert_eq!(report.counts.uncovered, 1);
    assert!((report.ratio - 0.875).abs() < f64::EPSILON);
    assert!((report.evidence_ratio - 0.75).abs() < f64::EPSILON);
    assert!((report.narrow_ratio - 0.25).abs() < f64::EPSILON);
    assert!((report.narrow_evidence_ratio - 0.125).abs() < f64::EPSILON);
    let segments: Vec<_> = report
        .segments
        .iter()
        .map(|segment| {
            (
                segment.start,
                segment.end,
                segment.status,
                segment
                    .claims
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    assert_eq!(
        segments,
        [
            (1, 3, LineStatus::Matched, vec!["broad"]),
            (4, 4, LineStatus::Excluded, vec!["broad"]),
            (5, 7, LineStatus::Matched, vec!["broad"]),
            (8, 8, LineStatus::Matched, vec!["narrow"]),
            (9, 9, LineStatus::Primary, vec![]),
            (10, 10, LineStatus::Uncovered, vec![]),
        ]
    );
    assert_eq!(report.broad.len(), 1, "{:?}", report.broad);
    let wide = &report.broad[0];
    assert_eq!(wide.claim, "report#broad");
    assert_eq!(wide.target, "report");
    assert_eq!(wide.path, None);
    assert_eq!(wide.lines, (1, 7));
    assert_eq!((wide.selected, wide.total), (5, 8));
    assert!((wide.share - 0.625).abs() < f64::EPSILON);
    assert_eq!(
        wide.acknowledged.as_deref(),
        Some("Single reference for this section")
    );

    set_breadth(9, 0.5);
    let short = coverage();
    assert!(short.broad.is_empty());
    assert!((short.narrow_ratio - 0.875).abs() < f64::EPSILON);
    set_breadth(8, 0.625);
    let boundary = coverage();
    assert!(boundary.broad.is_empty());
    assert!((boundary.narrow_evidence_ratio - 0.75).abs() < f64::EPSILON);
    set_breadth(8, 0.5);

    std::fs::remove_file(fx.root.join("anchors.txt.evid")).unwrap();
    let broken = coverage();
    assert_eq!(broken.counts.total(), 8);
    assert_eq!(broken.counts.broken, 6);
    assert_eq!(broken.counts.matched, 0);
    assert_eq!(broken.lines[4].as_str(), "broken");
    assert!((broken.ratio - 0.125).abs() < f64::EPSILON);
    assert!((broken.narrow_ratio - 0.125).abs() < f64::EPSILON);

    let definition = fx.read("report.txt.evid");
    fx.write(
        "report.txt.evid",
        &definition.replace("lines = '1-7'", "whole = true"),
    );
    let whole = coverage();
    assert_eq!(whole.broad.len(), 1);
    assert_eq!(whole.broad[0].lines, (1, 10));
    assert_eq!((whole.broad[0].selected, whole.broad[0].total), (8, 8));
    assert!((whole.broad[0].share - 1.0).abs() < f64::EPSILON);
}
