//! Usage coverage across project updates and fixed citations.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use evidence::state::{RunStatus, State};
use evidence::{
    ClaimState, ClaimStatus, Currency, KnowledgeStatus, PinOptions, PinReport, Project,
    UpdateOptions, UpdateReport,
};
use evidence_assess::report::{UsageStatus, claim_selections, usage};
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

    fn status(&self, id: &str) -> KnowledgeStatus {
        let p = self.project();
        p.status(p.get(id).unwrap())
    }

    fn claim(&self, id: &str, claim: &str) -> ClaimStatus {
        let project = self.project();
        let inspect = project.inspect();
        claim_selections(&inspect, project.get(id).unwrap())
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
        self.project().get(id).unwrap().state()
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
        self.write(
            "req.md.evid",
            "\"$schema\" = \"https://evidence-cli.github.io/schemas/v1/evid.schema.json\"\nid = \"req\"\n",
        );
        self.write(
            "design.md",
            "# Design\n\nWe use TOTP for MFA.\n\nOther text.\n",
        );
        self.write(
            "design.md.evid",
            &format!(
                "\"$schema\" = \"https://evidence-cli.github.io/schemas/v1/evid.schema.json\"\nid = \"design\"\n\n[evidence]\nid = \"totp\"\nat = \"lines:3\"\nfrom = [{reference}]\n"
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
        concat!(
            "\"$schema\" = \"https://evidence-cli.github.io/schemas/v1/evid.schema.json\"\n",
            "id = \"req\"\n",
            "[evidence]\nby = \"fetch\"\n",
            "[commands.fetch]\nrun = [\"cp\", \"upstream/req.md\", \"{output}\"]\n",
        ),
    );
    fx.write(
        "design-src.md.evid",
        concat!(
            "\"$schema\" = \"https://evidence-cli.github.io/schemas/v1/evid.schema.json\"\n",
            "id = \"design-src\"\n",
            "[evidence]\nby = \"fetch\"\n",
            "[commands.fetch]\nrun = [\"cp\", \"upstream/design.md\", \"{output}\"]\n",
        ),
    );
    fx.write(
        "design.md.evid",
        concat!(
            "\"$schema\" = \"https://evidence-cli.github.io/schemas/v1/evid.schema.json\"\n",
            "id = \"design\"\n",
            "[[evidence]]\nby = \"convert\"\nfrom = \"design-src\"\n",
            "[[evidence]]\nid = \"login\"\nat = \"heading:## Login\"\nfrom = \"req#heading:## Login MFA\"\n",
            "[commands.convert]\nrun = [\"cp\", \"{input.design-src}\", \"{output}\"]\n",
        ),
    );
}

#[test]
fn usage_of_an_adopted_directory_respects_claim_health() {
    let fx = Fx::new();
    fx.write(
        "upstream/sub/data.txt",
        "reviewed\nunreviewed\nbroken reference\nunused\n",
    );
    fx.write("upstream/README", "About this directory\n");
    std::fs::write(fx.root.join("upstream/sub/raw.bin"), [0xff, 0xfe]).unwrap();
    fx.write(
        "collection.evid",
        r#""$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "collection"
format = "directory"

[evidence]
by = "collect"

[commands.collect]
run = ["cp", "-R", "{root}/upstream", "{output}"]
"#,
    );
    let updated = fx.update(|o| o.targets = vec!["collection".into()]);
    assert_eq!(updated.runs[0].status, Some(RunStatus::Changed));
    let adopted = fx.snapshot("collection");
    fx.write("review.md", "The first line was checked.\n");
    fx.write(
        "review.md.evid",
        r#""$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "review"

[evidence]
id = "checked"
at = "lines:1"
from = "collection:sub/data.txt#lines:1"
"#,
    );
    assert!(fx.pin(&["review"]).recorded);
    fx.write("draft.md", "Unreviewed claim.\nBroken claim.\nBad range.\n");
    fx.write(
        "draft.md.evid",
        r#""$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "draft"

[[evidence]]
id = "new"
at = "lines:1"
from = "collection:sub/data.txt#lines:2"

[[evidence]]
id = "missing"
at = "lines:2"
from = ["collection:sub/data.txt#lines:3", "absent"]

[[evidence]]
id = "range"
at = "lines:3"
from = "collection:sub/data.txt#lines:99"
"#,
    );
    fx.write("collection/sub/data.txt", "Unadopted working edit\n");
    let p = fx.project();
    let knowledge = p.get("collection").unwrap();
    let mut reports = usage(
        &p,
        &[(knowledge, None), (knowledge, Some("/sub/".into()))],
        None,
    )
    .unwrap();
    let report = reports.remove(0).1.unwrap();
    let scoped = reports.remove(0).1.unwrap();
    assert_eq!(report.snapshot, adopted);
    assert_eq!(scoped.within.as_deref(), Some("sub"));
    assert_eq!(scoped.files.len(), 1);
    assert_eq!(report.files[0].path.as_deref(), Some("README"));
    assert_eq!(report.files[0].lines, [UsageStatus::Unused]);
    let listing = &scoped.files[0];
    assert_eq!(listing.path.as_deref(), Some("sub/data.txt"));
    assert_eq!(
        listing.lines,
        [
            UsageStatus::Matched,
            UsageStatus::Stale,
            UsageStatus::Broken,
            UsageStatus::Unused,
        ]
    );
    assert_eq!(listing.segments[0].claims, ["review#checked"]);
    assert_eq!(listing.segments[1].claims, ["draft#new"]);
    assert_eq!(listing.segments[2].claims, ["draft#missing"]);
    assert_eq!(scoped.counts.total(), 4);
    assert_eq!(scoped.counts.unused, 1);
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
fn design_claim_tracks_and_can_pin_a_requirements_revision() {
    let fx = Fx::new();
    req_design_pipeline(&fx);

    // First update runs everything; nothing is pinned implicitly.
    let report = fx.update(|_| {});
    assert_eq!(report.runs.len(), 3);
    assert!(fx.codes("design", "login").contains(&"unpinned"));
    fx.pin(&["design"]);
    assert_eq!(fx.status("design").currency, Currency::Ok);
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
    assert_eq!(fx.claim("design", "login").state, ClaimState::Matched);

    // The related section changes: the claim is stale, nothing else runs or is pinned.
    fx.write(
        "upstream/req.md",
        "# Requirements\n\n## Login MFA\n\nLogin needs MFA or passkeys.\n\n## Audit logs\n\nAudit logs for a year.\n",
    );
    let report = fx.update(|o| o.targets = vec!["req".into()]);
    assert!(run(&report, "design").is_none());
    assert!(fx.codes("design", "login").contains(&"reference-changed"));
    assert_eq!(fx.state("design").pins["login"], pin);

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
    assert_eq!(fx.status("design").currency, Currency::Ok);

    // Fix the reference to the first requirements version.
    let text = fx.read("design.md.evid").replace(
        "from = \"req#heading:## Login MFA\"",
        &format!("from = \"req@{req_v1}#heading:## Login MFA\""),
    );
    fx.write("design.md.evid", &text);
    assert!(fx.codes("design", "login").contains(&"definition-changed"));
    fx.pin(&["design"]);
    let c = fx.claim("design", "login");
    assert_eq!(c.state, ClaimState::Matched);
    assert_eq!(c.notices[0].detail, Some("fragment-differs"));
    let p = fx.project();
    let reports = usage(&p, &[(p.get("req").unwrap(), None)], None).unwrap();
    let req_usage = reports[0].1.as_ref().unwrap();
    assert_eq!(req_usage.other_revision, vec!["design#login"]);
}

#[test]
fn fixed_whole_references_keep_the_fixed_bytes_when_the_current_subject_is_missing() {
    let fx = Fx::new();
    fx.req_and_design(r#""req""#);
    let pinned = fx.pin(&["design"]);
    assert!(pinned.recorded, "{pinned:?}");
    assert_eq!(fx.claim("design", "totp").state, ClaimState::Matched);
    let revision = fx.snapshot("req");
    fx.write(
        "design.md.evid",
        &fx.read("design.md.evid")
            .replace(r#"["req"]"#, &format!(r#"["req@{revision}"]"#)),
    );
    assert!(fx.pin(&["design"]).recorded);
    std::fs::remove_file(fx.root.join("req.md")).unwrap();
    let fixed = fx.claim("design", "totp");
    assert_eq!(fixed.state, ClaimState::Matched, "{fixed:?}");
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
}
