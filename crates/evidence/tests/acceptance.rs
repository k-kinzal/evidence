//! Project workflows for updates, pins, revisions, and coverage.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use evidence::format::EVID_SCHEMA_URL;
use evidence::state::{RunStatus, State};
use evidence::{
    ClaimState, ClaimStatus, Currency, KnowledgeStatus, PinOptions, PinReport, Project,
    UpdateOptions, UpdateReport,
};

fn evid(body: &str) -> String {
    format!("\"$schema\" = \"{EVID_SCHEMA_URL}\"\n{body}")
}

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

    /// Replaces the definition of an evidence file, keeping its state.
    fn redefine(&self, rel: &str, definition: &str) {
        self.write(rel, definition);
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
        self.status(id)
            .claims
            .into_iter()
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
        self.write("req.md.evid", &evid("id = \"req\"\n"));
        self.write(
            "design.md",
            "# Design\n\nWe use TOTP for MFA.\n\nOther text.\n",
        );
        self.write(
            "design.md.evid",
            &evid(&format!(
                "id = \"design\"\n\n[[evidence]]\nid = \"totp\"\nat = {{ lines = \"3\" }}\nfrom = [{reference}]\n"
            )),
        );
    }
}

fn run<'a>(report: &'a UpdateReport, id: &str) -> Option<&'a evidence::RunReport> {
    report.runs.iter().find(|r| r.id == id)
}

/// A produced `raw` (copied from `up.json`) referenced by an editable `note`.
fn produced_and_note(fx: &Fx) {
    fx.write("up.json", "{\"a\": 1, \"b\": 2}\n");
    fx.write(
        "raw.json.evid",
        &evid(
            "id = \"raw\"\n\n[evidence]\nby = \"fetch\"\n\n[commands.fetch]\nrun = [\"cp\", \"up.json\", \"{output}\"]\n",
        ),
    );
    fx.write("note.md", "# Note\n\nA is one.\n\nB is two.\n");
    fx.write(
        "note.md.evid",
        &evid(
            "id = \"note\"\n\n[[evidence]]\nid = \"a\"\nat = { lines = \"3\" }\nfrom = [{ ref = \"raw\", at = { json = \"/a\" } }]\n\n[[evidence]]\nid = \"b\"\nat = { lines = \"5\" }\nfrom = [{ ref = \"raw\", at = { json = \"/b\" } }]\n",
        ),
    );
}

#[test]
fn returning_to_a_previous_producer_compares_against_the_adopted_run() {
    for other in ["B", "A"] {
        let fx = Fx::new();
        let declare = |name: &str, value: &str| {
            fx.write(
                "report.txt.evid",
                &evid(&format!(
                    r#"id = "report"
visibility = "public"
[evidence]
by = "{name}"
[commands.{name}]
run = ["printf", "{value}"]
stdout = true
"#
                )),
            );
        };
        fx.write(
            "summary.txt.evid",
            &evid(
                r#"id = "summary"
visibility = "public"
[evidence]
by = "copy"
from = "report"
[commands.copy]
run = ["cat", "{input}"]
stdout = true
"#,
            ),
        );
        declare("alpha", "A");
        assert!(!fx.update(|_| {}).has_failures());
        declare("beta", other);
        assert!(!fx.update(|_| {}).has_failures());
        assert_eq!(fx.read("summary.txt"), other);
        declare("alpha", "A");
        let status = fx.status("report");
        assert_eq!(status.currency, Currency::Stale);
        assert_eq!(status.commands[0].reasons[0].code, "command-changed");
        let planned = fx.update(|o| o.dry_run = true);
        assert_eq!(run(&planned, "report").unwrap().command, "alpha");
        assert_eq!(fx.read("report.txt"), other);
        // Reproduction still concerns the recorded beta run.
        let replay = fx.project().reproduce(&["report".into()]).unwrap();
        assert!(replay.all_reproduced());
        assert_eq!(replay.results[0].command.as_deref(), Some("beta"));

        let applied = fx.update(|_| {});
        assert!(!applied.has_failures(), "{applied:?}");
        let report = run(&applied, "report").unwrap();
        assert_eq!(report.command, "alpha");
        assert_eq!(report.reasons, run(&planned, "report").unwrap().reasons);
        assert_eq!(run(&applied, "summary").is_some(), other != "A");
        assert_eq!(fx.read("summary.txt"), "A");
        let state = fx.state("report");
        assert_eq!(state.content.unwrap().run, state.runs["alpha"].run);
        assert_eq!(
            state.observation,
            Some(evidence::state::SubjectObservation::Executed)
        );
        assert_eq!(fx.status("report").currency, Currency::Ok);
        assert!(fx.update(|_| {}).runs.is_empty());
    }
}

#[test]
fn editing_a_produced_subject_keeps_its_adopted_version() {
    let fx = Fx::new();
    produced_and_note(&fx);
    fx.update(|_| {});
    fx.pin(&["note"]);
    let pins_before = fx.state("note").pins;
    let note_before = fx.snapshot("note");
    let raw_before = fx.snapshot("raw");

    fx.write("note.md", "# Note\n\nA is one.\n\nB is two.\n\nMore.\n");
    fx.write("raw.json", "{\"edited\": true}\n");

    assert_ne!(
        fx.snapshot("note"),
        note_before,
        "editable: the file is current"
    );
    assert_eq!(
        fx.snapshot("raw"),
        raw_before,
        "produced: the adopted version stays"
    );
    assert_eq!(fx.status("raw").currency, Currency::Modified);
    assert_eq!(fx.state("note").pins, pins_before, "no pin changes");
    assert_eq!(fx.claim("note", "a").state, ClaimState::Matched);
}

#[test]
fn subject_run_keeps_hand_written_pins_but_marks_them_stale() {
    let fx = Fx::new();
    fx.write("src.md", "# Doc\n\nline one\n");
    fx.write("src.md.evid", &evid("id = \"src\"\n"));
    fx.write(
        "doc.md.evid",
        &evid(
            "id = \"doc\"\n\n[[evidence]]\nfrom = [\"src\"]\nby = \"render\"\n\n[[evidence]]\nid = \"c\"\nat = { lines = \"3\" }\nfrom = [\"src\"]\n\n[commands.render]\nrun = [\"cp\", \"{input.src}\", \"{output}\"]\n",
        ),
    );
    fx.update(|_| {});
    fx.pin(&["doc"]);
    let pin = fx.state("doc").pins["c"].clone();
    assert_eq!(fx.claim("doc", "c").state, ClaimState::Matched);

    fx.write("src.md", "# Doc\n\nline changed\n");
    let report = fx.update(|_| {});
    assert_eq!(
        run(&report, "doc").unwrap().status,
        Some(RunStatus::Changed)
    );
    assert_eq!(
        fx.read("doc.md"),
        "# Doc\n\nline changed\n",
        "subject adopted"
    );
    assert_eq!(
        fx.state("doc").pins["c"],
        pin,
        "the hand-written pin is kept"
    );
    let codes = fx.codes("doc", "c");
    assert!(codes.contains(&"subject-changed"), "{codes:?}");
    assert!(codes.contains(&"reference-changed"), "{codes:?}");
}

#[test]
fn definition_pins_ignore_formatting_and_detect_value_changes() {
    let fx = Fx::new();
    fx.req_and_design("{ ref = \"req\", at = { heading = \"## Login MFA\" } }");
    fx.write("other.md", "other\n");
    fx.write("other.md.evid", &evid("id = \"other\"\n"));
    fx.pin(&["design"]);
    let c = fx.claim("design", "totp");
    assert_eq!(c.state, ClaimState::Matched, "{c:?}");

    // Whitespace and comments leave the fingerprint intact.
    fx.redefine(
        "design.md.evid",
        &evid(
            "id = \"design\"\n\n# a comment\n[[evidence]]\nid   = \"totp\"\nat = {lines=\"3\"}\nfrom = [ { ref = \"req\", at = { heading = \"## Login MFA\" } } ]\n",
        ),
    );
    assert_eq!(fx.claim("design", "totp").state, ClaimState::Matched);

    for changed in [
        // The note.
        "from = [{ ref = \"req\", at = { heading = \"## Login MFA\" } }]\nnote = \"why\"\n",
        // The referenced evidence.
        "from = [{ ref = \"other\" }]\n",
        // An additional reference.
        "from = [{ ref = \"req\", at = { heading = \"## Login MFA\" } }, \"other\"]\n",
    ] {
        fx.redefine(
            "design.md.evid",
            &evid(&format!(
                "id = \"design\"\n[[evidence]]\nid = \"totp\"\nat = {{ lines = \"3\" }}\n{changed}"
            )),
        );
        assert!(
            fx.codes("design", "totp").contains(&"definition-changed"),
            "{changed}"
        );
    }
}

#[test]
fn update_never_pins_hand_written_claims() {
    let fx = Fx::new();
    produced_and_note(&fx);
    let report = fx.update(|_| {});
    assert!(run(&report, "note").is_none());
    assert!(fx.state("note").pins.is_empty());
    assert!(fx.codes("note", "a").contains(&"unpinned"));

    fx.pin(&["note"]);
    fx.write(
        "note.md.evid",
        &fx.read("note.md.evid")
            .replace("lines = \"5\"", "lines = \"4-5\""),
    );
    fx.update(|o| o.force = true);
    assert!(fx.codes("note", "b").contains(&"definition-changed"));
}

#[test]
fn editing_a_claimed_fragment_stales_current_and_fixed_references() {
    let fx = Fx::new();
    fx.req_and_design("\"req\"");
    fx.pin(&["req"]);
    let v = fx.snapshot("req");
    fx.write(
        "design.md.evid",
        &evid(&format!(
            "id = \"design\"\n[[evidence]]\nid = \"cur\"\nat = {{ lines = \"3\" }}\nfrom = [\"req\"]\n\n[[evidence]]\nid = \"fix\"\nat = {{ lines = \"3\" }}\nfrom = [{{ ref = \"req\", revision = \"{v}\" }}]\n"
        )),
    );
    fx.pin(&["design"]);
    fx.write(
        "design.md",
        "# Design\n\nWe use WebAuthn for MFA.\n\nOther text.\n",
    );
    for c in ["cur", "fix"] {
        assert!(fx.codes("design", c).contains(&"subject-changed"), "{c}");
    }
}

#[test]
fn current_and_fixed_references_respond_differently_to_source_edits() {
    let fx = Fx::new();
    fx.req_and_design("\"req\"");
    let v = fx.snapshot("req");
    // The req is stored by pinning anything that references it.
    fx.pin(&["design"]);
    fx.write(
        "design.md.evid",
        &evid(&format!(
            "id = \"design\"\n[[evidence]]\nid = \"cur\"\nat = {{ lines = \"3\" }}\nfrom = [{{ ref = \"req\", at = {{ heading = \"## Login MFA\" }} }}]\n\n[[evidence]]\nid = \"fix\"\nat = {{ lines = \"3\" }}\nfrom = [{{ ref = \"req\", at = {{ heading = \"## Login MFA\" }}, revision = \"{v}\" }}]\n"
        )),
    );
    fx.pin(&["design"]);

    // Change the audit logs section outside the referenced range.
    fx.write(
        "req.md",
        "# Requirements\n\n## Login MFA\n\nLogin needs MFA.\n\n## Audit logs\n\nAudit logs for a year.\n",
    );
    assert_eq!(fx.claim("design", "cur").state, ClaimState::Matched);
    let fix = fx.claim("design", "fix");
    assert_eq!(fix.state, ClaimState::Matched);
    assert_eq!(fix.notices[0].detail, Some("other-revision"));

    // Change the referenced login requirements.
    fx.write(
        "req.md",
        "# Requirements\n\n## Login MFA\n\nLogin needs MFA and SSO.\n\n## Audit logs\n\nAudit logs.\n",
    );
    assert!(fx.codes("design", "cur").contains(&"reference-changed"));
    let fix = fx.claim("design", "fix");
    assert_eq!(fix.state, ClaimState::Matched, "the fixed base holds");
    assert_eq!(fix.notices[0].detail, Some("fragment-differs"));
    assert_eq!(fx.status("design").currency, Currency::Stale);

    // Remove the login section from the current version.
    fx.write("req.md", "# Requirements\n\n## Audit logs\n\nAudit logs.\n");
    assert_eq!(fx.claim("design", "cur").state, ClaimState::Broken);
    let fix = fx.claim("design", "fix");
    assert_eq!(fix.state, ClaimState::Matched);
    assert_eq!(fix.notices[0].detail, Some("range-missing"));
}

#[test]
fn pinning_a_directory_reference_tracks_only_the_named_file() {
    let fx = Fx::new();
    fx.write("manual/sections/door.md", "Use the north door.\n");
    fx.write("manual/hours.md", "Open on weekdays.\n");
    fx.write(
        "manual.evid",
        &evid("id = 'manual'\nformat = 'directory'\n"),
    );
    let revision = fx.snapshot("manual");
    assert!(fx.pin(&["manual"]).recorded);
    fx.write("directions.md", "The door is identified in the manual.\n");
    fx.write(
        "directions.md.evid",
        &evid(&format!(
            r#"id = "directions"

[[evidence]]
id = "current"
at = {{ lines = "1" }}
from = [{{ ref = "manual", path = "sections/door.md" }}]

[[evidence]]
id = "fixed"
at = {{ lines = "1" }}
from = [{{ ref = "manual", path = "sections/door.md", revision = "{revision}" }}]
"#
        )),
    );
    assert!(fx.pin(&["directions"]).recorded);
    for claim in ["current", "fixed"] {
        let pin = &fx.state("directions").pins[claim];
        assert_eq!(
            pin.evidence[0].fragment,
            Some(evidence_ledger::objects::ObjectId::of(
                b"Use the north door.\n"
            ))
        );
        assert_eq!(fx.claim("directions", claim).state, ClaimState::Matched);
    }

    fx.write("manual/hours.md", "Open every day.\n");
    assert_eq!(fx.claim("directions", "current").state, ClaimState::Matched);
    let fixed = fx.claim("directions", "fixed");
    assert_eq!(fixed.state, ClaimState::Matched);
    assert_eq!(fixed.notices[0].detail, Some("other-revision"));

    fx.write("manual/sections/door.md", "Use the south door.\n");
    assert_eq!(fx.claim("directions", "current").state, ClaimState::Stale);
    assert!(
        fx.codes("directions", "current")
            .contains(&"reference-changed")
    );
    let fixed = fx.claim("directions", "fixed");
    assert_eq!(fixed.state, ClaimState::Matched);
    assert_eq!(fixed.notices[0].detail, Some("fragment-differs"));

    std::fs::remove_file(fx.root.join("manual/sections/door.md")).unwrap();
    assert_eq!(fx.claim("directions", "current").state, ClaimState::Broken);
    assert!(fx.codes("directions", "current").contains(&"unreadable"));
    let fixed = fx.claim("directions", "fixed");
    assert_eq!(fixed.state, ClaimState::Matched);
    assert_eq!(fixed.notices[0].detail, Some("range-missing"));
}

#[test]
fn unavailable_fixed_revision_is_broken() {
    let fx = Fx::new();
    fx.req_and_design("\"req\"");
    let v = fx.snapshot("req");
    fx.write(
        "design.md.evid",
        &evid(&format!(
            "id = \"design\"\n[[evidence]]\nid = \"totp\"\nat = {{ lines = \"3\" }}\nfrom = [{{ ref = \"req\", revision = \"{v}\" }}]\n"
        )),
    );
    // Never stored: the current file has exactly this content, but it is not used instead.
    let c = fx.claim("design", "totp");
    assert_eq!(c.state, ClaimState::Broken);
    assert!(
        c.reasons.iter().any(|r| r.code == "revision-missing"),
        "{c:?}"
    );
}

#[test]
fn moved_sections_preserve_heading_selectors_and_suggest_line_ranges() {
    let fx = Fx::new();
    fx.write("src.md", "source\n");
    fx.write("src.md.evid", &evid("id = \"src\"\n"));
    fx.write("doc.md", "# Doc\n\n## A\n\nalpha\n\n## B\n\nbeta\n");
    let doc_evid = evid(
        "id = \"doc\"\n[[evidence]]\nid = \"h\"\nat = { heading = \"## B\" }\nfrom = [\"src\"]\n\n[[evidence]]\nid = \"l\"\nat = { lines = \"9\" }\nfrom = [\"src\"]\n",
    );
    fx.write("doc.md.evid", &doc_evid);
    fx.pin(&["doc"]);
    fx.write("doc.md", "# Doc\n\n## B\n\nbeta\n\n## A\n\nalpha\n");
    assert_eq!(fx.claim("doc", "h").state, ClaimState::Matched);
    let l = fx.claim("doc", "l");
    assert!(l.reasons.iter().any(|r| r.code == "subject-changed"));
    assert!(
        l.suggestion.as_deref().unwrap().contains("lines 5-5"),
        "{l:?}"
    );
    assert!(
        fx.read("doc.md.evid").starts_with(&doc_evid),
        "the definition is not changed"
    );
}

#[test]
fn fixed_revisions_move_only_by_definition() {
    let fx = Fx::new();
    fx.req_and_design("\"req\"");
    fx.pin(&["design"]);
    let v1 = fx.snapshot("req");
    let fixed = |v: &str| {
        evid(&format!(
            "id = \"design\"\n\n[[evidence]]\nfrom = [{{ ref = \"req\", revision = \"{v}\" }}]\nby = \"render\"\n\n[[evidence]]\nid = \"totp\"\nat = {{ lines = \"3\" }}\nfrom = [{{ ref = \"req\", revision = \"{v}\" }}]\n\n[commands.render]\nrun = [\"cp\", \"{{input.req}}\", \"{{output}}\"]\n"
        ))
    };
    fx.write("design.md.evid", &fixed(&v1));
    fx.update(|_| {});
    fx.pin(&["design"]);
    fx.write("req.md", "# Requirements\n\n## Login MFA\n\nchanged\n");
    fx.update(|o| o.force = true);
    fx.pin(&["design"]);
    fx.update(|o| {
        o.force = true;
        o.targets = vec!["design".into()];
    });
    assert!(fx.read("design.md.evid").contains(v1.as_str()));
    let pin = &fx.state("design").pins["totp"];
    assert_eq!(
        pin.evidence[0].snapshot.to_string(),
        v1,
        "the pin retains the original revision"
    );
    let run_input = &fx.state("design").runs["render"].inputs["req"];
    assert_eq!(run_input.snapshot.to_string(), v1);

    // Set the reference to the new revision explicitly.
    fx.pin(&["req"]);
    let v2 = fx.snapshot("req");
    fx.redefine("design.md.evid", &fixed(&v2));
    assert!(fx.codes("design", "totp").contains(&"definition-changed"));
    fx.pin(&["design"]);
    assert_eq!(
        fx.state("design").pins["totp"].evidence[0]
            .snapshot
            .to_string(),
        v2
    );
    fx.update(|_| {});
    assert_eq!(
        fx.state("design").runs["render"].inputs["req"]
            .snapshot
            .to_string(),
        v2
    );
}

#[test]
fn pinning_one_claim_changes_nothing_else() {
    let fx = Fx::new();
    produced_and_note(&fx);
    fx.update(|_| {});
    fx.pin(&["note#a"]);
    let before_note = fx.state("note");
    let before_raw = fx.state("raw");
    fx.write("up.json", "{\"a\": 9, \"b\": 9}\n");
    let report = fx.pin(&["note#b"]);
    assert!(report.recorded);
    let after = fx.state("note");
    assert_eq!(after.pins["a"], before_note.pins["a"]);
    assert!(after.pins.contains_key("b"));
    assert_eq!(fx.state("raw"), before_raw, "no run, no adoption");
    assert_eq!(after.content, before_note.content);
    assert_eq!(after.runs, before_note.runs);
}

#[test]
fn modified_produced_file_cannot_be_pinned() {
    let fx = Fx::new();
    fx.write("up.md", "# Up\n\nx\n");
    fx.write(
        "doc.md.evid",
        &evid(
            "id = \"doc\"\n\n[[evidence]]\nby = \"copy\"\n\n[[evidence]]\nid = \"c\"\nat = { lines = \"3\" }\nfrom = [\"doc\"]\n\n[commands.copy]\nrun = [\"cp\", \"up.md\", \"{output}\"]\n",
        ),
    );
    fx.update(|_| {});
    fx.write("doc.md", "# Up\n\nedited\n");
    let before = fx.read("doc.md.evid");
    let report = fx.pin(&["doc"]);
    assert!(!report.recorded && report.has_failures());
    assert_eq!(fx.read("doc.md.evid"), before);
    assert_eq!(fx.status("doc").currency, Currency::Modified);
}

#[test]
fn failed_verification_keeps_the_previous_result() {
    let fx = Fx::new();
    fx.write("up.json", "[1]\n");
    fx.write(
        "raw.json.evid",
        &evid(
            "id = \"raw\"\n\n[evidence]\nby = \"fetch\"\n\n[commands.fetch]\nrun = [\"cp\", \"up.json\", \"{output}\"]\n\n[commands.fetch.verify]\nrun = [\"jq\", \"-e\", \"length > 0\", \"{output}\"]\n",
        ),
    );
    fx.update(|_| {});
    let before = fx.state("raw");
    fx.write("up.json", "[]\n");
    let report = fx.update(|o| o.force = true);
    assert_eq!(report.runs[0].status, Some(RunStatus::Failed));
    assert_eq!(fx.read("raw.json"), "[1]\n");
    let after = fx.state("raw");
    assert_eq!(after.content, before.content);
    assert_eq!(after.runs, before.runs);
    assert_eq!(fx.status("raw").currency, Currency::Failed);
}

#[test]
fn recorded_inputs_are_the_versions_used() {
    let fx = Fx::new();
    fx.write("in.md", "v1\n");
    fx.write("in.md.evid", &evid("id = \"in\"\n"));
    // The command copies its input, then changes the original before it ends.
    fx.write(
        "out.md.evid",
        &evid(
            "id = \"out\"\n\n[evidence]\nfrom = [\"in\"]\nby = \"copy\"\n\n[commands.copy]\nrun = [\"sh\", \"-c\", \"cp \\\"$1\\\" \\\"$2\\\" && echo v2 > in.md\", \"sh\", \"{input.in}\", \"{output}\"]\n",
        ),
    );
    let report = fx.update(|_| {});
    assert_eq!(
        run(&report, "out").unwrap().status,
        Some(RunStatus::Changed)
    );
    assert_eq!(fx.read("out.md"), "v1\n");
    let used = fx.state("out").runs["copy"].inputs["in"].snapshot;
    assert_eq!(used, evidence::format::ObjectId::of(b"v1\n"));
    let st = fx.status("out");
    assert!(
        st.reasons.iter().any(|r| r.code == "input-changed"),
        "{st:?}"
    );
    assert!(
        st.commands[0].succeeded_at.is_some(),
        "success and stale at once"
    );
}

#[test]
fn skipped_runs_change_nothing() {
    let fx = Fx::new();
    fx.write("src.md", "# Src\n\nfirst\n");
    fx.write("src.md.evid", &evid("id = \"src\"\n"));
    fx.write(
        "out.md.evid",
        &evid(
            "id = \"out\"\n\n[evidence]\nfrom = [\"src\"]\nby = \"build\"\n\n[commands.build]\nrun = [\"cp\", \"{input.src}\", \"{output}\"]\n",
        ),
    );
    fx.update(|_| {});
    let before = fx.read("out.md.evid");
    let report = fx.update(|_| {});
    assert!(report.runs.is_empty());
    assert_eq!(fx.read("out.md.evid"), before);
}

#[test]
fn update_report_includes_a_fetch_count_only_when_peer_records_arrive() {
    let empty = serde_json::to_value(UpdateReport::default()).unwrap();
    assert!(empty.get("fetched").is_none());

    let received = serde_json::to_value(UpdateReport {
        fetched: 2,
        ..UpdateReport::default()
    })
    .unwrap();
    assert_eq!(received["fetched"], 2);
}

/// Requirements and design sources fetched separately; the design is produced from its
/// source only, and carries a hand-written claim that cites the login MFA requirement.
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
        &evid(
            "id = \"req\"\n\n[evidence]\nby = \"fetch\"\n\n[commands.fetch]\nrun = [\"cp\", \"upstream/req.md\", \"{output}\"]\n",
        ),
    );
    fx.write(
        "design-src.md.evid",
        &evid(
            "id = \"design-src\"\n\n[evidence]\nby = \"fetch\"\n\n[commands.fetch]\nrun = [\"cp\", \"upstream/design.md\", \"{output}\"]\n",
        ),
    );
    fx.write(
        "design.md.evid",
        &evid(
            "id = \"design\"\n\n[[evidence]]\nfrom = [\"design-src\"]\nby = \"convert\"\n\n[[evidence]]\nid = \"login\"\nat = { heading = \"## Login\" }\nfrom = [{ ref = \"req\", at = { heading = \"## Login MFA\" } }]\n\n[commands.convert]\nrun = [\"cp\", \"{input.design-src}\", \"{output}\"]\n",
        ),
    );
}

#[test]
fn claim_reference_changes_do_not_trigger_dependent_productions() {
    let fx = Fx::new();
    req_design_pipeline(&fx);
    fx.write("review.md", "Design review\n");
    fx.write(
        "review.md.evid",
        &evid("id = 'review'\n\n[[evidence]]\nid = 'decision'\nat = { lines = '1' }\nfrom = ['design']\n"),
    );
    fx.update(|_| {});
    fx.pin(&["design"]);
    let pin = fx.state("design").pins["login"].clone();

    fx.write(
        "upstream/req.md",
        "# Requirements\n\n## Login MFA\n\nLogin needs MFA or passkeys.\n\n## Audit logs\n\nAudit logs.\n",
    );
    // The fetch has no interval: it runs when asked.
    let report = fx.update(|o| o.targets = vec!["req".into()]);
    assert!(run(&report, "req").is_some());
    assert!(
        run(&report, "design").is_none(),
        "a change to cited evidence leaves the design production idle"
    );
    assert_eq!(report.affected, ["design", "review"]);
    assert!(fx.codes("design", "login").contains(&"reference-changed"));

    fx.write(
        "upstream/design.md",
        "# Design\n\n## Login\n\nTOTP.\n\n## Misc\n\nMore.\n",
    );
    let report = fx.update(|o| o.targets = vec!["design-src".into()]);
    assert_eq!(
        run(&report, "design").unwrap().status,
        Some(RunStatus::Changed),
        "changing a production input runs the conversion"
    );
    assert_eq!(report.affected, ["review"]);
    assert_eq!(fx.state("design").pins["login"], pin, "and pins nothing");
}

#[test]
fn pin_runs_nothing_and_dry_run_writes_nothing() {
    let fx = Fx::new();
    produced_and_note(&fx);
    fx.update(|_| {});
    fx.write(
        "raw.json.evid",
        &format!(
            "{}\n[commands.fetch.refresh]\ninterval = \"1s\"\n",
            fx.read("raw.json.evid")
        ),
    );
    let later = jiff::Timestamp::now()
        .checked_add(jiff::Span::new().seconds(2))
        .unwrap();
    fx.write("up.json", "{\"a\": 5, \"b\": 6}\n");
    let raw_before = fx.read("raw.json.evid");
    let note_before = fx.read("note.md.evid");
    let dry = fx
        .project()
        .at(later)
        .pin(&PinOptions {
            targets: vec!["note".into()],
            by: None,
            dry_run: true,
        })
        .unwrap();
    assert!(dry.dry_run && !dry.recorded);
    assert_eq!(dry.knowledge[0].pinned.len(), 2);
    assert_eq!(fx.read("note.md.evid"), note_before);
    fx.project()
        .at(later)
        .pin(&PinOptions {
            targets: vec!["note".into()],
            by: Some("tester".into()),
            dry_run: false,
        })
        .unwrap();
    assert_eq!(
        fx.read("raw.json.evid"),
        raw_before,
        "no run of the due production"
    );
    assert_eq!(fx.read("raw.json"), "{\"a\": 1, \"b\": 2}\n");
    let empty = fx.project().pin(&PinOptions::default());
    assert!(empty.is_err(), "targets are required");
}

#[test]
fn pinning_clears_only_claim_reasons() {
    let fx = Fx::new();
    fx.write("dep.md", "dep\n");
    fx.write("dep.md.evid", &evid("id = \"dep\"\n"));
    fx.write("ok.json", "{}\n");
    fx.write(
        "doc.md.evid",
        &evid(
            "id = \"doc\"\n\n[[evidence]]\nfrom = [\"dep\"]\nby = \"make\"\n\n[[evidence]]\nid = \"c\"\nat = { lines = \"1\" }\nfrom = [\"dep\"]\n\n[commands.make]\nrun = [\"sh\", \"-c\", \"test -f fail || cp \\\"$1\\\" \\\"$2\\\"\", \"sh\", \"{input.dep}\", \"{output}\"]\n\n[commands.make.refresh]\ninterval = \"1s\"\n",
        ),
    );
    fx.update(|_| {});
    fx.write("fail", "");
    fx.write("dep.md", "dep2\n");
    let later = jiff::Timestamp::now()
        .checked_add(jiff::Span::new().seconds(2))
        .unwrap();
    let opts = UpdateOptions {
        targets: vec!["doc".into()],
        ..UpdateOptions::default()
    };
    fx.project().at(later).update(&opts).unwrap();
    let codes = |st: &KnowledgeStatus| st.reasons.iter().map(|r| r.code).collect::<Vec<_>>();
    let before = {
        let p = fx.project().at(later);
        codes(&p.status(p.get("doc").unwrap()))
    };
    for c in ["run-failed", "due", "input-changed", "claim-stale"] {
        assert!(before.contains(&c), "{c} in {before:?}");
    }
    fx.project()
        .at(later)
        .pin(&PinOptions {
            targets: vec!["doc".into()],
            by: Some("tester".into()),
            dry_run: false,
        })
        .unwrap();
    let after = {
        let p = fx.project().at(later);
        codes(&p.status(p.get("doc").unwrap()))
    };
    assert!(!after.contains(&"claim-stale"), "{after:?}");
    for c in ["run-failed", "due", "input-changed"] {
        assert!(after.contains(&c), "{c} in {after:?}");
    }
}

#[test]
fn differences_from_fixed_revisions_are_notices() {
    let fx = Fx::new();
    fx.req_and_design("\"req\"");
    fx.pin(&["design"]);
    let v = fx.snapshot("req");
    fx.write(
        "design.md.evid",
        &evid(&format!(
            "id = \"design\"\n[[evidence]]\nid = \"totp\"\nat = {{ lines = \"3\" }}\nfrom = [{{ ref = \"req\", revision = \"{v}\" }}]\n"
        )),
    );
    fx.pin(&["design"]);
    fx.write("req.md", "# Requirements\n\nall new\n");
    let st = fx.status("design");
    assert_eq!(st.currency, Currency::Ok, "{st:?}");
    assert!(
        st.notices
            .iter()
            .any(|n| n.code == "reference-current-diff")
    );
}

#[test]
fn produced_references_use_the_adopted_version() {
    let fx = Fx::new();
    produced_and_note(&fx);
    fx.write(
        "copy.json.evid",
        &evid(
            "id = \"copy\"\n\n[evidence]\nfrom = [\"raw\"]\nby = \"copy\"\n\n[commands.copy]\nrun = [\"cp\", \"{input.raw}\", \"{output}\"]\n",
        ),
    );
    fx.update(|_| {});
    fx.pin(&["note"]);
    let adopted = fx.snapshot("raw");
    fx.write("raw.json", "{\"a\": 100, \"b\": 200}\n");
    // Whole and fragment references resolve to the adopted version.
    assert_eq!(fx.claim("note", "a").state, ClaimState::Matched);
    let c = fx.claim("note", "a");
    assert_eq!(c.references[0].snapshot.as_deref(), Some(adopted.as_str()));
    // A run reads the adopted version too.
    fx.update(|o| o.targets = vec!["copy".into()]);
    assert_eq!(fx.read("copy.json"), "{\"a\": 1, \"b\": 2}\n");
    assert_eq!(
        fx.state("copy").runs["copy"].inputs["raw"]
            .snapshot
            .to_string(),
        adopted
    );
}

#[test]
fn a_broken_claim_blocks_every_pin() {
    let fx = Fx::new();
    produced_and_note(&fx);
    fx.update(|_| {});
    fx.write(
        "note.md.evid",
        &fx.read("note.md.evid")
            .replace("json = \"/b\"", "json = \"/nope\""),
    );
    let before = fx.read("note.md.evid");
    let report = fx.pin(&["note"]);
    assert!(!report.recorded);
    assert_eq!(report.knowledge[0].failed[0].claim.as_deref(), Some("b"));
    assert_eq!(
        fx.read("note.md.evid"),
        before,
        "claim a is not pinned either"
    );
}

#[test]
fn prune_keeps_what_current_definitions_need() {
    let fx = Fx::new();
    fx.req_and_design("\"req\"");
    fx.pin(&["design"]);
    let pinned_design = fx.state("design").pins["totp"].content.snapshot;
    let v = fx.snapshot("req");
    // A fixed reference without any state.
    fx.write("other.md", "x\n");
    fx.write(
        "other.md.evid",
        &evid(&format!(
            "id = \"other\"\n[[evidence]]\nid = \"o\"\nat = {{ lines = \"1\" }}\nfrom = [{{ ref = \"req\", revision = \"{v}\" }}]\n"
        )),
    );
    fx.write("design.md", "# Design\n\nchanged\n");
    fx.write("req.md", "changed\n");
    fx.project().prune_store(true).unwrap();
    let p = fx.project();
    assert!(p.object(&pinned_design.to_string()).is_ok());
    assert!(p.object(&v).is_ok());
    assert_eq!(
        fx.claim("other", "o").state,
        ClaimState::Stale,
        "unpinned, not broken"
    );
}

#[test]
fn whole_references_keep_the_fixed_bytes_when_the_current_subject_is_missing() {
    let fx = Fx::new();
    fx.req_and_design(r#"{ ref = "req" }"#);
    let pinned = fx.pin(&["design"]);
    assert!(pinned.recorded, "{pinned:?}");
    assert_eq!(fx.claim("design", "totp").state, ClaimState::Matched);
    let revision = fx.snapshot("req");
    fx.write(
        "design.md.evid",
        &fx.read("design.md.evid").replace(
            r#"ref = "req""#,
            &format!(r#"ref = "req", revision = "{revision}""#),
        ),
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

#[test]
fn removing_a_knowledge_referenced_only_by_revision() {
    let fx = Fx::new();
    fx.req_and_design("\"req\"");
    fx.pin(&["design"]);
    let v = fx.snapshot("req");
    assert!(
        fx.project().remove("req", false, false).is_err(),
        "Current blocks"
    );
    fx.write(
        "design.md.evid",
        &evid(&format!(
            "id = \"design\"\n[[evidence]]\nid = \"totp\"\nat = {{ lines = \"3\" }}\nfrom = [{{ ref = \"req\", revision = \"{v}\" }}]\n"
        )),
    );
    fx.pin(&["design"]);
    fx.project().remove("req", false, false).unwrap();
    let c = fx.claim("design", "totp");
    assert_eq!(c.state, ClaimState::Matched, "{c:?}");
    assert_eq!(c.notices[0].detail, Some("current-unavailable"));
    assert!(
        fx.project()
            .problems()
            .iter()
            .all(|d| d.code != "unknown-ref")
    );
}

#[test]
fn discovery_ignores_configured_paths_and_reports_duplicates_and_invalid_references() {
    let fx = Fx::new();
    fx.write(
        ".evidence/config.toml",
        "[discovery]\nignore = [\"/configured/\"]\n",
    );
    fx.write(".evidenceignore", "/ignored/\n");
    for (rel, id) in [
        ("a.txt", "same"),
        ("z.txt", "same"),
        ("configured/invisible.txt", "hidden-config"),
        ("ignored/invisible.txt", "hidden-file"),
        ("visible/normal.txt", "normal"),
    ] {
        fx.write(rel, &format!("body for {id}\n"));
        fx.write(&format!("{rel}.evid"), &evid(&format!("id = {id:?}\n")));
    }
    fx.write("visible/claim.md", "This cites the normal file.\n");
    fx.write(
        "visible/claim.md.evid",
        &evid(
            r#"id = "claim"

[[evidence]]
id = "check"
at = { lines = "1" }
from = [{ ref = "normal" }]
"#,
        ),
    );
    fx.write(
        "visible/orphan.txt.evid",
        &evid("id = \"orphan\"\n[[evidence]]\nid = \"c\"\nfrom = [\"missing\"]\n"),
    );
    let p = fx.project();
    assert_eq!(
        p.knowledge()
            .iter()
            .map(|knowledge| knowledge.id.as_str())
            .collect::<Vec<_>>(),
        ["same", "claim", "normal", "orphan"]
    );
    assert_eq!(p.get("same").unwrap().subject_rel, "a.txt");
    let found = p.select(&["visible".into()]).unwrap();
    assert_eq!(
        found
            .iter()
            .map(|knowledge| knowledge.id.as_str())
            .collect::<Vec<_>>(),
        ["claim", "normal", "orphan"]
    );
    assert!(
        p.find("visible")
            .unwrap_err()
            .to_string()
            .contains("matches 3 subjects (claim, normal, orphan)")
    );
    assert_eq!(
        p.dependencies("claim")
            .iter()
            .map(|knowledge| knowledge.id.as_str())
            .collect::<Vec<_>>(),
        ["normal"]
    );
    assert_eq!(
        p.downstream("normal")
            .iter()
            .map(|knowledge| knowledge.id.as_str())
            .collect::<Vec<_>>(),
        ["claim"]
    );
    for (code, file, message) in [
        ("duplicate-id", "z.txt.evid", "already used by a.txt.evid"),
        (
            "unknown-ref",
            "visible/orphan.txt.evid",
            "unknown evidence `missing`",
        ),
    ] {
        assert!(
            p.problems().iter().any(|d| {
                d.code == code
                    && d.file.as_deref() == Some(std::path::Path::new(file))
                    && d.message.contains(message)
                    && d.is_error()
            }),
            "{:?}",
            p.problems()
        );
    }
}

/// A definition edited while its production runs is not overwritten, and nothing of the
/// run is adopted.
#[test]
fn a_definition_edited_during_the_run_is_not_adopted() {
    let fx = Fx::new();
    fx.write("up.md", "up\n");
    // The command edits the evidence file (as a manual edit might meanwhile), then succeeds.
    fx.write(
        "edit.sh",
        "cp up.md \"$1\"\nprintf '\\n[meta]\\ntitle = \"edited\"\\n' >> out.md.evid\n",
    );
    fx.write(
        "out.md.evid",
        &evid(
            "id = \"out\"\n\n[evidence]\nby = \"copy\"\n\n[commands.copy]\nrun = [\"sh\", \"edit.sh\", \"{output}\"]\n",
        ),
    );
    let report = fx.update(|_| {});
    let r = run(&report, "out").unwrap();
    assert_eq!(r.status, Some(RunStatus::Failed));
    assert!(
        r.message
            .as_deref()
            .unwrap()
            .contains("changed during the run"),
        "{r:?}"
    );
    assert!(
        !fx.root.join("out.md").exists(),
        "the output is not adopted"
    );
    let text = fx.read("out.md.evid");
    assert!(
        text.contains("title = \"edited\""),
        "the edit is kept: {text}"
    );
    let state = fx.state("out");
    assert!(
        state.content.is_none() && state.runs.is_empty(),
        "{state:?}"
    );
}

/// An input fixed to a revision is passed as that revision, and a change of the target's
/// current version is not a reason to run; changing the revision in the definition is.
#[test]
fn fixed_inputs_do_not_follow_the_current_version() {
    let fx = Fx::new();
    fx.req_and_design("\"req\"");
    fx.pin(&["design"]);
    let v1 = fx.snapshot("req");
    let evid_for = |v: &str| {
        evid(&format!(
            "id = \"copy\"\n\n[evidence]\nfrom = [{{ ref = \"req\", revision = \"{v}\" }}]\nby = \"copy\"\n\n[commands.copy]\nrun = [\"cp\", \"{{input.req}}\", \"{{output}}\"]\n"
        ))
    };
    fx.write("copy.md.evid", &evid_for(&v1));
    fx.update(|_| {});
    let original = fx.read("req.md");
    assert_eq!(fx.read("copy.md"), original);

    fx.write("req.md", "# Requirements\n\nrewritten\n");
    let report = fx.update(|_| {});
    assert!(run(&report, "copy").is_none(), "{report:?}");
    assert_eq!(fx.status("copy").currency, Currency::Ok);
    let report = fx.update(|o| o.force = true);
    assert_eq!(
        run(&report, "copy").unwrap().status,
        Some(RunStatus::Unchanged)
    );
    assert_eq!(
        fx.read("copy.md"),
        original,
        "--force still reads the fixed revision"
    );

    fx.pin(&["req"]);
    let v2 = fx.snapshot("req");
    fx.redefine("copy.md.evid", &evid_for(&v2));
    let report = fx.update(|_| {});
    let r = run(&report, "copy").unwrap();
    assert!(
        r.reasons.iter().any(|x| x.code == "command-changed"),
        "{r:?}"
    );
    assert_eq!(fx.read("copy.md"), "# Requirements\n\nrewritten\n");
    assert_eq!(
        fx.state("copy").runs["copy"].inputs["req"]
            .snapshot
            .to_string(),
        v2
    );
}

#[test]
fn pin_resolves_complete_paths_and_claim_keys_containing_hashes() {
    let fx = Fx::new();
    fx.write("source", "3\n");
    fx.write("source.evid", &evid("id = 'source'\n"));
    fx.write("foo#bar.md", "## Total\n\n3\n");
    fx.write(
        "foo#bar.md.evid",
        &evid("id = 'note'\n[[evidence]]\nat = 'heading:## Total'\nfrom = 'source'\n[[evidence]]\nid = 'rest'\nfrom = 'source'\n"),
    );
    let report = fx.pin(&["foo#bar.md#heading:## Total"]);
    assert!(report.recorded);
    assert_eq!(report.knowledge[0].pinned.len(), 1);
    assert_eq!(report.knowledge[0].pinned[0].claim, "heading:## Total");
    fx.write("foo#bar.md#rest", "a separate subject\n");
    fx.write("foo#bar.md#rest.evid", &evid("id = 'other'\n"));
    let report = fx.pin(&["foo#bar.md#rest"]);
    assert_eq!(report.knowledge[0].id, "other");
    assert!(!fx.state("note").pins.contains_key("rest"));
}

/// `--pin <target>#<claim>` with an unknown claim id is an error and records nothing.
#[test]
fn pinning_an_unknown_claim_is_an_error() {
    let fx = Fx::new();
    produced_and_note(&fx);
    fx.update(|_| {});
    let before = fx.read("note.md.evid");
    let err = fx
        .project()
        .pin(&PinOptions {
            targets: vec!["note#a".into(), "note#nope".into()],
            ..PinOptions::default()
        })
        .unwrap_err();
    assert!(matches!(err, evidence::Error::NotFound(_)), "{err}");
    assert_eq!(fx.read("note.md.evid"), before);
}
