//! Usage and requirements across project updates and fixed citations.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use evidence::format::{RunStatus, State};
use evidence::{
    ClaimHealth, ClaimStatus, Health, PairStatus, PinOptions, PinReport, Project, UpdateOptions,
    UpdateReport,
};
use evidence_assess::report::{
    LineStatus, RequirementState, UsageStatus, claim_selections, coverage, requirements, usage,
};
use std::path::PathBuf;

struct Fx {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Fx {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        Project::init(&root).unwrap();
        Self { _dir: dir, root }
    }

    fn write(&self, rel: &str, text: &str) {
        let p = self.root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.root.join(rel)).unwrap()
    }

    fn project(&self) -> Project {
        Project::open(&self.root).unwrap()
    }

    fn update(&self, f: impl FnOnce(&mut UpdateOptions)) -> UpdateReport {
        let mut opts = UpdateOptions::default();
        f(&mut opts);
        self.project().update(&opts).unwrap()
    }

    fn pin(&self, targets: &[&str]) -> PinReport {
        self.project()
            .pin(&PinOptions {
                targets: targets.iter().map(|t| (*t).to_owned()).collect(),
                by: Some("tester".into()),
                dry_run: false,
            })
            .unwrap()
    }

    fn status(&self, id: &str) -> PairStatus {
        let p = self.project();
        p.status(p.pair(id).unwrap())
    }

    fn claim(&self, id: &str, claim: &str) -> ClaimStatus {
        let project = self.project();
        let inspect = project.inspect();
        claim_selections(&inspect, &project, project.pair(id).unwrap())
            .unwrap()
            .into_iter()
            .map(|selection| selection.status)
            .find(|c| c.id == claim)
            .unwrap()
    }

    fn codes(&self, id: &str, claim: &str) -> Vec<&'static str> {
        self.claim(id, claim)
            .reasons
            .iter()
            .map(|r| r.code)
            .collect()
    }

    fn state(&self, id: &str) -> State {
        self.project().pair(id).unwrap().file.state()
    }

    fn snapshot(&self, id: &str) -> String {
        self.status(id).snapshot.unwrap()
    }

    /// An editable requirements document and a design with a `totp` claim on line 3.
    fn req_and_design(&self, reference: &str) {
        self.write(
            "req.md",
            "# Requirements\n\n## Login MFA\n\nLogin needs MFA.\n\n## Audit logs\n\nAudit logs.\n",
        );
        self.write("req.md.evid", "version = 2\nid = \"req\"\n");
        self.write(
            "design.md",
            "# Design\n\nWe use TOTP for MFA.\n\nOther text.\n",
        );
        self.write(
            "design.md.evid",
            &format!(
                "version = 2\nid = \"design\"\n\n[[claims]]\nid = \"totp\"\nselect = {{ lines = \"3\" }}\nevidence = [{reference}]\n"
            ),
        );
    }
}

fn run<'a>(report: &'a UpdateReport, id: &str) -> Option<&'a evidence::RunReport> {
    report.runs.iter().find(|r| r.id == id)
}

fn req_design_pipeline(fx: &Fx) {
    fx.write(
        "upstream/req.md",
        "# Requirements\n\n## Login MFA\n\nLogin needs MFA.\n\n## Audit logs\n\nAudit logs.\n",
    );
    fx.write(
        "upstream/design.md",
        "# Design\n\n## Login\n\nTOTP.\n\n## Misc\n\nOther.\n",
    );
    fx.write(
        "req.md.evid",
        "version = 2\nid = \"req\"\n[[productions]]\nname = \"fetch\"\nwrites = [\"subject\"]\nrun = [\"cp\", \"upstream/req.md\", \"{output}\"]\n\n[[extensions.assess.requirements]]\nid = \"login-mfa\"\nselect = { heading = \"## Login MFA\" }\n\n[[extensions.assess.requirements]]\nid = \"audit-logs\"\nselect = { heading = \"## Audit logs\" }\n",
    );
    fx.write(
        "design-src.md.evid",
        "version = 2\nid = \"design-src\"\n[[productions]]\nname = \"fetch\"\nwrites = [\"subject\"]\nrun = [\"cp\", \"upstream/design.md\", \"{output}\"]\n",
    );
    fx.write(
        "design.md.evid",
        "version = 2\nid = \"design\"\n[[productions]]\nname = \"convert\"\nwrites = [\"subject\"]\nrun = [\"cp\", \"{input.design-src}\", \"{output}\"]\ninputs = [\"design-src\"]\n\n[[claims]]\nid = \"login\"\nselect = { heading = \"## Login\" }\nevidence = [{ ref = \"req\", select = { heading = \"## Login MFA\" }, extensions.assess.satisfies = \"login-mfa\" }]\n",
    );
}

#[test]
fn usage_of_an_adopted_directory_respects_scope_and_claim_health() {
    let fx = Fx::new();
    fx.write(
        "upstream/sub/data.txt",
        "reviewed\nexcluded\nunreviewed\nbroken reference\nunused\noutside\n",
    );
    fx.write("upstream/README", "About this directory\n");
    std::fs::write(fx.root.join("upstream/sub/raw.bin"), [0xff, 0xfe]).unwrap();
    fx.write(
        "collection.evid",
        r#"version = 2
id = "collection"
format = "directory"

[[productions]]
name = "collect"
writes = ["subject"]
run = ["cp", "-R", "{root}/upstream", "{output}"]

[[extensions.assess.scope]]
path = "sub"
select = { lines = "1-5" }

[[extensions.assess.scope]]
path = "sub/data.txt"
select = { lines = "2" }
exclude = true
"#,
    );
    let updated = fx.update(|o| o.targets = vec!["collection".into()]);
    assert_eq!(updated.runs[0].status, Some(RunStatus::Changed));
    let adopted = fx.snapshot("collection");
    fx.write("review.md", "The first line was checked.\n");
    fx.write(
        "review.md.evid",
        r#"version = 2
id = "review"

[[claims]]
id = "checked"
select = { lines = "1" }
evidence = [{ ref = "collection", path = "sub/data.txt", select = { lines = "1" } }]
"#,
    );
    assert!(fx.pin(&["review"]).recorded);
    fx.write("draft.md", "Unreviewed claim.\nBroken claim.\nBad range.\n");
    fx.write(
        "draft.md.evid",
        r#"version = 2
id = "draft"

[[claims]]
id = "new"
select = { lines = "1" }
evidence = [{ ref = "collection", path = "sub/data.txt", select = { lines = "3" } }]

[[claims]]
id = "missing"
select = { lines = "2" }
evidence = [{ ref = "collection", path = "sub/data.txt", select = { lines = "4" } }, "absent"]

[[claims]]
id = "range"
select = { lines = "3" }
evidence = [{ ref = "collection", path = "sub/data.txt", select = { lines = "99" } }]
"#,
    );
    fx.write("collection/sub/data.txt", "Unadopted working edit\n");
    let p = fx.project();
    let pair = p.pair("collection").unwrap();
    let mut reports = usage(&p, &[(pair, None), (pair, Some("/sub/".into()))], None).unwrap();
    let report = reports.remove(0).1.unwrap();
    let scoped = reports.remove(0).1.unwrap();
    assert_eq!(report.snapshot, adopted);
    assert_eq!(scoped.within.as_deref(), Some("sub"));
    assert_eq!(scoped.files.len(), 1);
    assert_eq!(report.files[0].path.as_deref(), Some("README"));
    assert_eq!(report.files[0].lines, [UsageStatus::Excluded]);
    let listing = &scoped.files[0];
    assert_eq!(listing.path.as_deref(), Some("sub/data.txt"));
    assert_eq!(
        listing.lines,
        [
            UsageStatus::Matched,
            UsageStatus::Excluded,
            UsageStatus::Stale,
            UsageStatus::Broken,
            UsageStatus::Unused,
            UsageStatus::Excluded,
        ]
    );
    assert_eq!(listing.segments[0].claims, ["review#checked"]);
    assert_eq!(listing.segments[2].claims, ["draft#new"]);
    assert_eq!(listing.segments[3].claims, ["draft#missing"]);
    assert_eq!(scoped.counts.in_scope(), 4);
    assert_eq!(scoped.counts.unused, 1);
    assert_eq!(scoped.counts.excluded, 2);
    assert_eq!(report.counts.excluded, 3);
    assert!((scoped.ratio - 0.75).abs() < f64::EPSILON);
    assert!((scoped.matched_ratio - 0.25).abs() < f64::EPSILON);
    assert_eq!(scoped.skipped.len(), 1);
    assert_eq!(scoped.skipped[0].path.as_deref(), Some("sub/raw.bin"));
    assert_eq!(scoped.skipped[0].reason, "not text");
    assert!(
        scoped
            .unresolved
            .iter()
            .any(|s| s.starts_with("draft#range: sub/data.txt: ") && s.contains("99")),
        "{:?}",
        scoped.unresolved
    );
}

#[test]
fn requirement_coverage_counts_explicit_claims_by_health() {
    let fx = Fx::new();
    fx.write(
        "req.md",
        "# Requirements\n\n## Login MFA\n\nLogin needs MFA.\n\n## Audit logs\n\nAudit logs.\n\n## Notes\n\nnone\n",
    );
    fx.write(
        "req.md.evid",
        "version = 2\nid = \"req\"\n[[extensions.assess.requirements]]\nid = \"login-mfa\"\nselect = { heading = \"## Login MFA\" }\n\n[[extensions.assess.requirements]]\nid = \"audit-logs\"\nselect = { heading = \"## Audit logs\" }\n",
    );
    fx.write("design.md", "# Design\n\nTOTP.\n\nLogs.\n\nMore.\n");
    fx.write(
        "design.md.evid",
        "version = 2\nid = \"design\"\n[[primary]]\nselect = { lines = \"1-3\" }\n\n[[claims]]\nid = \"ok\"\nselect = { lines = \"3\" }\nevidence = [{ ref = \"req\", select = { heading = \"## Login MFA\" }, extensions.assess.satisfies = \"login-mfa\" }]\n\n[[claims]]\nid = \"later\"\nselect = { lines = \"3-5\" }\nevidence = [{ ref = \"req\", select = { heading = \"## Login MFA\" }, extensions.assess.satisfies = \"login-mfa\" }]\n\n[[claims]]\nid = \"plain\"\nselect = { lines = \"5\" }\nevidence = [{ ref = \"req\", select = { heading = \"## Audit logs\" } }]\n\n[[claims]]\nid = \"notes\"\nselect = { lines = \"7\" }\nevidence = [{ ref = \"req\", select = { heading = \"## Notes\" } }]\n",
    );
    fx.pin(&["design"]);
    fx.write("design.md", "# Design\n\nTOTP.\n\nLogs!\n\nMore.\n");
    let p = fx.project();
    let req = requirements(&p, p.pair("req").unwrap(), None).unwrap();
    let login_mfa = &req.requirements[0];
    let audit_logs = &req.requirements[1];
    assert_eq!(login_mfa.claims.len(), 2);
    assert_eq!(
        login_mfa.state,
        RequirementState::Stale,
        "the worst claim wins: {login_mfa:?}"
    );
    assert!(
        login_mfa
            .claims
            .iter()
            .any(|c| c.health == ClaimHealth::Matched)
    );
    assert_eq!(
        audit_logs.state,
        RequirementState::None,
        "a plain reference does not count"
    );
    assert!(audit_logs.claims.is_empty());

    // Lines are counted once, by priority: stale > matched > primary.
    let cov = coverage(&p, p.pair("design").unwrap()).unwrap();
    assert_eq!(cov.lines[2], LineStatus::Stale);
    assert_eq!(cov.lines[0], LineStatus::Primary);
    assert_eq!(cov.counts.total(), 4);

    // A satisfies reference that selects something else is broken, not inferred.
    fx.write(
        "design.md.evid",
        &fx.read("design.md.evid").replacen(
            "heading = \"## Login MFA\" }, extensions.assess.satisfies",
            "heading = \"## Notes\" }, extensions.assess.satisfies",
            1,
        ),
    );
    let st = fx.claim("design", "ok");
    assert!(
        st.reasons.iter().any(|r| r.code == "satisfies-mismatch"),
        "{st:?}"
    );
}

#[test]
fn fixed_claims_count_toward_the_referenced_revision() {
    let fx = Fx::new();
    fx.write("req.md", "# R\n\n## Login MFA\n\nold\n");
    fx.write(
        "req.md.evid",
        "version = 2\nid = \"req\"\n[[extensions.assess.requirements]]\nid = \"login-mfa\"\nselect = { heading = \"## Login MFA\" }\n",
    );
    fx.write("other.md", "x\n");
    fx.write("other.md.evid", "version = 2\nid = \"other\"\n[[claims]]\nid = \"keep\"\nselect = { lines = \"1\" }\nevidence = [\"req\"]\n");
    fx.pin(&["other"]);
    let old = fx.snapshot("req");
    fx.write("design.md", "# D\n\nyes\n");
    fx.write(
        "design.md.evid",
        &format!(
            "version = 2\nid = \"design\"\n[[claims]]\nid = \"c\"\nselect = {{ lines = \"3\" }}\nevidence = [{{ ref = \"req\", select = {{ heading = \"## Login MFA\" }}, revision = \"{old}\", extensions.assess.satisfies = \"login-mfa\" }}]\n"
        ),
    );
    fx.pin(&["design"]);
    fx.write("req.md", "# R\n\n## Login MFA\n\nnew\n");
    let p = fx.project();
    let pair = p.pair("req").unwrap();
    let now = requirements(&p, pair, None).unwrap();
    assert_eq!(now.requirements[0].state, RequirementState::OtherRevision);
    assert!(now.ratio.abs() < f64::EPSILON);
    let then = requirements(&p, pair, Some(&old)).unwrap();
    assert_eq!(then.requirements[0].state, RequirementState::Matched);
}

#[test]
fn design_claim_tracks_and_can_pin_a_requirements_revision() {
    let fx = Fx::new();
    req_design_pipeline(&fx);

    // First update runs everything; nothing is pinned implicitly.
    let report = fx.update(|_| {});
    assert_eq!(report.runs.len(), 3);
    assert!(fx.codes("design", "login").contains(&"unpinned"));
    fx.pin(&["design"]);
    assert_eq!(fx.status("design").health, Health::Ok);
    let pin = fx.state("design").pins["login"].clone();
    let req_v1 = fx.snapshot("req");

    // An unrelated section of the requirements changes.
    fx.write(
        "upstream/req.md",
        "# Requirements\n\n## Login MFA\n\nLogin needs MFA.\n\n## Audit logs\n\nAudit logs for a year.\n",
    );
    let report = fx.update(|o| o.targets = vec!["req".into()]);
    assert_eq!(
        report
            .runs
            .iter()
            .map(|r| r.id.as_str())
            .collect::<Vec<_>>(),
        vec!["req"]
    );
    assert_eq!(fx.claim("design", "login").health, ClaimHealth::Matched);

    // The related section changes: the claim is stale, nothing else runs or is pinned.
    fx.write(
        "upstream/req.md",
        "# Requirements\n\n## Login MFA\n\nLogin needs MFA or passkeys.\n\n## Audit logs\n\nAudit logs for a year.\n",
    );
    let report = fx.update(|o| o.targets = vec!["req".into()]);
    assert!(run(&report, "design").is_none());
    assert!(fx.codes("design", "login").contains(&"reference-changed"));
    assert_eq!(fx.state("design").pins["login"], pin);
    let p = fx.project();
    assert_eq!(
        requirements(&p, p.pair("req").unwrap(), None)
            .unwrap()
            .requirements[0]
            .state,
        RequirementState::Stale
    );

    // The design's claimed section changes upstream: the conversion runs, the pin stays.
    fx.write(
        "upstream/design.md",
        "# Design\n\n## Login\n\nTOTP or passkeys.\n\n## Misc\n\nOther.\n",
    );
    let report = fx.update(|o| o.targets = vec!["design-src".into()]);
    assert_eq!(report.runs.len(), 2);
    assert_eq!(fx.state("design").pins["login"], pin);
    assert!(fx.codes("design", "login").contains(&"subject-changed"));

    // A normal update has nothing left to do.
    assert!(fx.update(|_| {}).runs.is_empty());

    // Re-pin the claim: only it changes.
    fx.pin(&["design#login"]);
    assert_eq!(fx.status("design").health, Health::Ok);
    let p = fx.project();
    assert_eq!(
        requirements(&p, p.pair("req").unwrap(), None)
            .unwrap()
            .requirements[0]
            .state,
        RequirementState::Matched
    );

    // Fix the reference to the first requirements version.
    let text = fx.read("design.md.evid").replace(
        "satisfies = \"login-mfa\" }",
        &format!("satisfies = \"login-mfa\", revision = \"{req_v1}\" }}"),
    );
    fx.write("design.md.evid", &text);
    assert!(fx.codes("design", "login").contains(&"definition-changed"));
    fx.pin(&["design"]);
    let c = fx.claim("design", "login");
    assert_eq!(c.health, ClaimHealth::Matched);
    assert_eq!(c.notices[0].detail, Some("fragment-differs"));
    let p = fx.project();
    assert_eq!(
        requirements(&p, p.pair("req").unwrap(), None)
            .unwrap()
            .requirements[0]
            .state,
        RequirementState::OtherRevision
    );
}

#[test]
fn whole_requirement_references_keep_the_fixed_bytes_when_the_current_subject_is_missing() {
    let fx = Fx::new();
    fx.req_and_design(r#"{ ref = "req", extensions.assess.satisfies = "all" }"#);
    fx.write(
        "req.md.evid",
        "version = 2\nid = 'req'\n[[extensions.assess.requirements]]\nid = 'all'\nselect = { whole = true }\n",
    );
    let pinned = fx.pin(&["design"]);
    assert!(pinned.recorded, "{pinned:?}");
    assert_eq!(fx.claim("design", "totp").health, ClaimHealth::Matched);
    let revision = fx.snapshot("req");
    fx.write(
        "design.md.evid",
        &fx.read("design.md.evid").replace(
            r#"ref = "req", extensions.assess.satisfies = "all""#,
            &format!(
                r#"ref = "req", revision = "{revision}", extensions.assess.satisfies = "all""#
            ),
        ),
    );
    assert!(fx.pin(&["design"]).recorded);
    std::fs::remove_file(fx.root.join("req.md")).unwrap();
    let fixed = fx.claim("design", "totp");
    assert_eq!(fixed.health, ClaimHealth::Matched, "{fixed:?}");
    assert_eq!(
        fixed.references[0].snapshot.as_deref(),
        Some(revision.as_str())
    );
    assert!(
        fixed
            .notices
            .iter()
            .any(|notice| notice.detail == Some("current-unavailable")
                && notice
                    .message
                    .contains("the current version cannot be read")),
        "{fixed:?}"
    );

    fx.write("req.md.evid", "version = 2\nid = 'req'\n");
    let broken = fx.claim("design", "totp");
    assert_eq!(broken.health, ClaimHealth::Broken, "{broken:?}");
    assert!(
        broken
            .reasons
            .iter()
            .any(|reason| reason.code == "unknown-requirement"
                && reason
                    .message
                    .contains("`req` declares no requirement `all`")),
        "{broken:?}"
    );
}

#[test]
fn primary_is_explicit() {
    let fx = Fx::new();
    fx.write("plain.md", "# Plain\n\ntext\n");
    fx.write("plain.md.evid", "version = 2\nid = \"plain\"\n");
    fx.write("prim.md", "# Prim\n\ntext\n");
    fx.write(
        "prim.md.evid",
        "version = 2\nid = \"prim\"\n[[primary]]\nselect = { whole = true }\n\n[[primary]]\nselect = { heading = \"## Missing\" }\n",
    );
    let p = fx.project();
    let plain = coverage(&p, p.pair("plain").unwrap()).unwrap();
    assert_eq!(plain.counts.primary, 0);
    assert_eq!(plain.counts.uncovered, 2);
    let prim = coverage(&p, p.pair("prim").unwrap()).unwrap();
    assert_eq!(prim.counts.primary, 2);
    assert_eq!(prim.unresolved_primary.len(), 1);
    assert_eq!(fx.status("prim").health, Health::Ok, "primary needs no pin");
    let empty = fx.root.join("empty.md");
    std::fs::write(&empty, "").unwrap();
    fx.write("empty.md.evid", "version = 2\nid = \"empty\"\n");
    let p = fx.project();
    assert!(coverage(&p, p.pair("empty").unwrap()).unwrap().ratio.abs() < f64::EPSILON);
}

#[test]
fn namespaced_requirements_change_coverage_without_changing_core_freshness() {
    let fx = Fx::new();
    fx.req_and_design(
        r#"{ ref = "req", select = { lines = "3-5" }, extensions = { assess = { satisfies = "login" } } }"#,
    );
    fx.write(
        "req.md.evid",
        r#"version = 2
id = "req"
[[extensions.assess.requirements]]
id = "login"
select = { lines = "3-5" }
"#,
    );
    assert!(fx.pin(&["design"]).recorded);
    let project = fx.project();
    let req = project.pair("req").unwrap();
    assert_eq!(
        requirements(&project, req, None).unwrap().requirements[0].state,
        RequirementState::Matched
    );

    let definition = fx
        .read("design.md.evid")
        .replace("satisfies = \"login\"", "satisfies = \"wrong\"");
    fx.write("design.md.evid", &definition);
    let project = fx.project();
    let design = project.pair("design").unwrap();
    assert_eq!(
        project.status(design).claims[0].health,
        ClaimHealth::Matched
    );
    assert!(project.validate(&[]).unwrap().is_empty());
    let report = coverage(&project, design).unwrap();
    assert_eq!(report.claims[0].health, ClaimHealth::Broken);
    assert!(
        report.claims[0]
            .reasons
            .iter()
            .any(|reason| reason.code == "unknown-requirement")
    );
}
