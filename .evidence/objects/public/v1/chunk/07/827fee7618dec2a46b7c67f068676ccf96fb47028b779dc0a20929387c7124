//! Evidence its author marks `unreliable`, and what inherits the mark.
#![cfg(test)]

use std::path::PathBuf;

use evidence::format::EVID_SCHEMA_URL;
use evidence::{ClaimState, ClaimStatus, Currency, PinOptions, Project, UpdateOptions};

const REASON: &str = "estimated by the buyer";

struct Fx {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Fx {
    /// `vendors`, whose `price` cites `quote` and whose `risk` is only a judgment. Both values
    /// of a record are on one line.
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        Project::init(&root).unwrap();
        let fx = Self { _dir: dir, root };
        fx.knowledge("quote", "txt", "acme 120\n", "");
        fx.knowledge(
            "vendors",
            "json",
            "[\n{\"name\":\"acme\",\"price\":120,\"risk\":\"high\"},\n{\"name\":\"bolt\",\"price\":80,\"risk\":\"low\"}\n]\n",
            &format!(
                "{}[[evidence]]\nid = \"risk\"\nat = \"json:/0/risk\"\nunreliable = \"{REASON}\"\n",
                claim("price", Some("json:/0/price"), "quote")
            ),
        );
        fx
    }

    fn knowledge(&self, id: &str, extension: &str, content: &str, body: &str) {
        std::fs::write(self.root.join(format!("{id}.{extension}")), content).unwrap();
        self.define(id, extension, body);
    }

    fn define(&self, id: &str, extension: &str, body: &str) {
        std::fs::write(
            self.root.join(format!("{id}.{extension}.evid")),
            format!("\"$schema\" = \"{EVID_SCHEMA_URL}\"\nid = \"{id}\"\n{body}"),
        )
        .unwrap();
    }

    /// A one-line document whose claim `c` cites `target`.
    fn citing(&self, id: &str, target: &str) {
        self.knowledge(id, "md", "Text.\n", &claim("c", None, target));
    }

    fn project(&self) -> Project {
        Project::open(&self.root).unwrap()
    }

    fn pin(&self, target: &str) {
        let report = self
            .project()
            .pin(&PinOptions {
                targets: vec![target.into()],
                by: None,
                dry_run: false,
            })
            .unwrap();
        assert!(report.recorded, "{report:?}");
    }

    fn update(&self) -> usize {
        let report = self.project().update(&UpdateOptions::default()).unwrap();
        report.runs.len()
    }

    fn claim(&self, id: &str, key: &str) -> ClaimStatus {
        let project = self.project();
        let claims = project.status(project.get(id).unwrap()).claims;
        claims.into_iter().find(|c| c.id == key).unwrap()
    }

    /// The marked entries claim `c` of `id` rests on.
    fn grounds(&self, id: &str) -> Vec<String> {
        self.claim(id, "c")
            .unreliable_grounds
            .into_iter()
            .map(|g| format!("{}#{}", g.id, g.entry))
            .collect()
    }

    fn rows(&self, query: &str) -> Vec<Vec<String>> {
        let report = self.project().graph(Some(query)).unwrap();
        report
            .result
            .unwrap()
            .rows
            .into_iter()
            .map(|row| {
                row.into_iter()
                    .map(|value| value.as_str().unwrap().to_owned())
                    .collect()
            })
            .collect()
    }

    fn codes(&self) -> Vec<&'static str> {
        self.project().problems().iter().map(|d| d.code).collect()
    }
}

fn claim(id: &str, at: Option<&str>, target: &str) -> String {
    let at = at.map_or_else(String::new, |at| format!("at = \"{at}\"\n"));
    format!("[[evidence]]\nid = \"{id}\"\n{at}from = \"{target}\"\n")
}

fn command(name: &str, from: &str, mark: &str) -> String {
    format!(
        "[evidence]\nby = \"{name}\"\nfrom = \"{from}\"\n{mark}[commands.{name}]\nrun = [\"cat\", \"{{input}}\"]\nstdout = true\n"
    )
}

#[test]
fn only_a_marked_claim_may_omit_its_grounds_and_the_mark_needs_a_reason() {
    let fx = Fx::new();
    assert_eq!(fx.codes(), Vec::<&str>::new());
    for body in [
        "[[evidence]]\nid = \"c\"\n",
        "[[evidence]]\nid = \"c\"\nunreliable = \" \"\n",
    ] {
        fx.knowledge("doc", "md", "Text.\n", body);
        assert_eq!(fx.codes(), ["evidence"], "{body}");
    }
}

#[test]
fn a_marked_claim_is_judged_and_pinned_like_any_other() {
    let fx = Fx::new();
    assert_eq!(fx.claim("vendors", "risk").state, ClaimState::Stale);
    fx.pin("vendors");
    let risk = fx.claim("vendors", "risk");
    assert_eq!(risk.state, ClaimState::Matched);
    assert_eq!(risk.unreliable.as_deref(), Some(REASON));
    assert_eq!(risk.notices[0].code, "unreliable");
    let project = fx.project();
    let status = project.status(project.get("vendors").unwrap());
    assert_eq!(status.currency, Currency::Ok);

    let path = fx.root.join("vendors.json.evid");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace(REASON, "a placeholder")).unwrap();
    let risk = fx.claim("vendors", "risk");
    assert_eq!(risk.state, ClaimState::Stale);
    assert_eq!(risk.reasons[0].code, "definition-changed");
    assert_eq!(fx.claim("vendors", "price").state, ClaimState::Matched);
}

#[test]
fn a_citation_inherits_the_mark_exactly_when_its_range_meets_the_marked_one() {
    let fx = Fx::new();
    let marked = ["vendors#risk".to_owned()];
    for (target, inherits) in [
        ("vendors#json:/0/risk", true),
        ("vendors#json:/0", true),
        ("vendors", true),
        ("vendors#lines:2", true),
        // On the same line as the marked value.
        ("vendors#json:/0/price", false),
        ("vendors#json:/1/risk", false),
        ("quote", false),
    ] {
        fx.citing("report", target);
        let expected: &[String] = if inherits { &marked } else { &[] };
        assert_eq!(fx.grounds("report"), expected, "{target}");
    }

    // A citation inside a marked record inherits too.
    fx.define(
        "vendors",
        "json",
        "[[evidence]]\nid = \"risk\"\nat = \"json:/0\"\nunreliable = \"r\"\n",
    );
    fx.citing("report", "vendors#json:/0/price");
    assert_eq!(fx.grounds("report"), marked);
}

#[test]
fn csv_cells_are_marked_one_by_one_even_when_empty() {
    let fx = Fx::new();
    fx.knowledge(
        "table",
        "csv",
        "name,price,risk\nacme,120,\n",
        "[[evidence]]\nid = \"risk\"\nat = \"csv:cell=2,3\"\nunreliable = \"not assessed\"\n",
    );
    for (cell, inherits) in [
        ("csv:cell=2,3", true),
        ("csv:row=2", true),
        ("csv:cell=2,2", false),
        ("csv:cell=2,1", false),
    ] {
        fx.citing("report", &format!("table#{cell}"));
        assert_eq!(!fx.grounds("report").is_empty(), inherits, "{cell}");
    }
}

#[test]
fn the_mark_passes_through_claims_and_commands_without_changing_freshness() {
    let fx = Fx::new();
    fx.define_generated("copy", &command("copy", "vendors#json:/0/risk", ""));
    fx.define_generated("prices", &command("prices", "vendors#json:/0/price", ""));
    fx.pin("vendors");
    assert_eq!(fx.update(), 2);
    fx.citing("report", "copy");
    fx.citing("clean", "prices");
    fx.citing("summary", "report");
    fx.pin("report");
    fx.pin("clean");
    fx.pin("summary");

    assert_eq!(fx.grounds("summary"), ["vendors#risk"]);
    assert_eq!(fx.grounds("clean"), Vec::<String>::new());
    assert_eq!(fx.claim("summary", "c").state, ClaimState::Matched);
    let project = fx.project();
    let copy = project.status(project.get("copy").unwrap());
    assert_eq!(copy.currency, Currency::Ok);
    assert_eq!(copy.commands[0].unreliable_grounds[0].reason, REASON);
    assert_eq!(copy.notices[0].code, "unreliable-ground");

    assert_eq!(
        fx.rows("MATCH (c:Claim) WHERE c.unreliable IS NOT NULL RETURN c.id, c.unreliable"),
        [["risk", REASON]]
    );
    assert_eq!(
        fx.rows(
            "MATCH (e:Evidence)-[:HAS_CLAIM|HAS_COMMAND]->(x)-[:INHERITS_UNRELIABLE]->(o:Claim) RETURN e.id AS id, o.id, o.unreliable ORDER BY id"
        ),
        [
            ["copy", "risk", REASON],
            ["report", "risk", REASON],
            ["summary", "risk", REASON]
        ]
    );

    // Giving the value a source clears everything downstream. No command has to run again.
    fx.define(
        "vendors",
        "json",
        &format!(
            "{}{}",
            claim("price", Some("json:/0/price"), "quote"),
            claim("risk", Some("json:/0/risk"), "quote")
        ),
    );
    assert_eq!(fx.grounds("summary"), Vec::<String>::new());
    assert_eq!(fx.claim("summary", "c").state, ClaimState::Matched);
    assert_eq!(fx.update(), 0);
}

#[test]
fn marking_a_command_covers_everything_it_yields_and_does_not_run_it_again() {
    let fx = Fx::new();
    fx.define_generated("copy", &command("copy", "quote", ""));
    assert_eq!(fx.update(), 1);
    fx.define_generated(
        "copy",
        &command("copy", "quote", "unreliable = \"extracted by a model\"\n"),
    );
    assert_eq!(fx.update(), 0);
    fx.citing("report", "copy#lines:1");
    assert_eq!(fx.grounds("report"), ["copy#by:copy"]);
    assert_eq!(
        fx.rows("MATCH (:Claim)-[:INHERITS_UNRELIABLE]->(o:Command) RETURN o.name, o.unreliable"),
        [["copy", "extracted by a model"]]
    );
}

#[test]
fn claims_that_cite_each_other_share_marks_and_do_not_name_themselves() {
    let fx = Fx::new();
    fx.citing("a", "b");
    fx.knowledge(
        "b",
        "md",
        "Text.\n",
        "[[evidence]]\nid = \"c\"\nfrom = \"a\"\nunreliable = \"r\"\n",
    );
    assert_eq!(fx.grounds("a"), ["b#c"]);
    assert_eq!(fx.grounds("b"), Vec::<String>::new());
}

#[test]
fn a_space_or_an_uncovered_part_carries_no_mark() {
    let fx = Fx::new();
    fx.knowledge(
        "watch",
        "md",
        "Text.\n",
        "[[evidence]]\nid = \"c\"\nfrom = [{ query = \"MATCH (c:Claim) WHERE c.unreliable IS NOT NULL RETURN c\" }]\n",
    );
    fx.pin("watch");
    assert_eq!(fx.grounds("watch"), Vec::<String>::new());
    // The space can list the marked entries, so a new one asks for a review.
    fx.knowledge(
        "guess",
        "md",
        "Text.\n",
        "[[evidence]]\nid = \"c\"\nunreliable = \"r\"\n",
    );
    assert_eq!(fx.claim("watch", "c").state, ClaimState::Suspect);

    fx.citing("report", "vendors#json:/1/name");
    assert_eq!(fx.grounds("report"), Vec::<String>::new());
}

#[test]
fn a_mark_whose_range_is_lost_still_reaches_citations() {
    let fx = Fx::new();
    fx.define(
        "vendors",
        "json",
        "[[evidence]]\nid = \"risk\"\nat = \"json:/9/risk\"\nunreliable = \"r\"\n",
    );
    fx.citing("report", "vendors#json:/0/price");
    assert_eq!(fx.claim("vendors", "risk").state, ClaimState::Broken);
    assert_eq!(fx.grounds("report"), ["vendors#risk"]);
}

#[test]
fn a_reference_fixed_to_another_version_is_reported_as_unknown() {
    let fx = Fx::new();
    fx.pin("vendors");
    let project = fx.project();
    let snapshot = project.status(project.get("vendors").unwrap()).snapshot;
    fx.citing(
        "report",
        &format!("vendors@{}#json:/0/risk", snapshot.unwrap()),
    );
    assert_eq!(fx.grounds("report"), ["vendors#risk"]);

    let path = fx.root.join("vendors.json");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("high", "medium")).unwrap();
    let report = fx.claim("report", "c");
    assert_eq!(report.unreliable_grounds, []);
    assert!(
        report
            .notices
            .iter()
            .any(|n| n.code == "reliability-unknown")
    );
}

impl Fx {
    /// Knowledge a command generates, before its first run.
    fn define_generated(&self, id: &str, body: &str) {
        self.define(id, "txt", body);
    }
}
