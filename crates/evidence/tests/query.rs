//! Evidence that names a space of knowledge with a query.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use evidence::format::EVID_SCHEMA_URL;
use evidence::state::PinnedTarget;
use evidence::{ClaimState, ClaimStatus, Currency, PinOptions, PinReport, Project};

/// Every entry that cites `a`.
const CITES_A: &str = "MATCH (c:Claim)-[:CITES]->(:Evidence {id: 'a'}) RETURN c";

struct Fx {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Fx {
    /// `a`, and `b` whose entry `auth` cites `a` and everything `query` selects.
    fn new(query: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        Project::init(&root).unwrap();
        let fx = Self { _dir: dir, root };
        fx.knowledge("a", "");
        fx.query(query);
        fx
    }

    fn knowledge(&self, id: &str, body: &str) {
        self.knowledge_at("", id, body);
    }

    fn knowledge_at(&self, dir: &str, id: &str, body: &str) {
        let dir = self.root.join(dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{id}.md")), format!("About {id}.\n")).unwrap();
        std::fs::write(
            dir.join(format!("{id}.md.evid")),
            format!("\"$schema\" = \"{EVID_SCHEMA_URL}\"\nid = \"{id}\"\n{body}"),
        )
        .unwrap();
    }

    fn query(&self, query: &str) {
        self.knowledge(
            "b",
            &format!("[[evidence]]\nid = \"auth\"\nfrom = [\"a\", {{ query = \"{query}\" }}]\n"),
        );
    }

    fn project(&self) -> Project {
        Project::open(&self.root).unwrap()
    }

    fn pin(&self, target: &str) -> PinReport {
        self.project()
            .pin(&PinOptions {
                targets: vec![target.into()],
                by: None,
                dry_run: false,
            })
            .unwrap()
    }

    fn auth(&self) -> ClaimStatus {
        let project = self.project();
        project.status(project.get("b").unwrap()).claims.remove(0)
    }

    fn reasons(&self) -> Vec<(&'static str, String)> {
        self.auth()
            .reasons
            .into_iter()
            .map(|r| (r.code, r.message))
            .collect()
    }
}

fn citing(id: &str, target: &str) -> String {
    format!("[[evidence]]\nid = \"{id}\"\nfrom = \"{target}\"\n")
}

#[test]
fn a_new_entry_in_the_space_makes_the_pinned_entry_suspect_until_it_is_pinned_again() {
    let fx = Fx::new(CITES_A);
    assert!(fx.pin("b").recorded);
    assert_eq!(fx.auth().state, ClaimState::Matched);

    fx.knowledge("unrelated", "");
    assert_eq!(fx.auth().state, ClaimState::Matched);

    fx.knowledge("c", &citing("mfa", "a"));
    assert_eq!(
        fx.reasons(),
        [(
            "newly-selected",
            "`c.md#mfa` is newly selected since the pin".to_owned()
        )]
    );
    assert_eq!(fx.auth().state, ClaimState::Suspect);
    let project = fx.project();
    assert_eq!(
        project.status(project.get("b").unwrap()).currency,
        Currency::Suspect
    );

    let report = fx.pin("b");
    let selected: Vec<_> = report.knowledge[0].pinned[0].selected.iter().collect();
    assert_eq!(
        selected,
        [&PinnedTarget {
            id: "c".into(),
            entry: Some("mfa".into())
        }]
    );
    assert_eq!(fx.auth().state, ClaimState::Matched);

    // An entry added to a file that is already in the space is new too.
    fx.knowledge(
        "c",
        &format!("{}{}", citing("mfa", "a"), citing("sso", "a")),
    );
    assert_eq!(
        fx.reasons()[0].1,
        "`c.md#sso` is newly selected since the pin"
    );
}

#[test]
fn editing_or_removing_what_was_selected_changes_nothing() {
    let fx = Fx::new(CITES_A);
    fx.knowledge("c", &citing("mfa", "a"));
    fx.pin("b");

    std::fs::write(fx.root.join("c.md"), "Rewritten.\n").unwrap();
    assert_eq!(fx.auth().state, ClaimState::Matched);
    fx.knowledge("c", "");
    assert_eq!(fx.auth().state, ClaimState::Matched);
}

#[test]
fn files_are_selected_by_directory_and_metadata() {
    for (query, dir, body) in [
        (
            "MATCH (e:Evidence) WHERE 'docs/adr' IN e.dirs RETURN e",
            "docs/adr/2026",
            "",
        ),
        (
            "MATCH (e:Evidence) WHERE e.meta.topic = 'auth' RETURN e",
            "",
            "[meta]\ntopic = \"auth\"\n",
        ),
        (
            "MATCH (e:Evidence) WHERE 'auth' IN e.meta.tags RETURN e",
            "",
            "[meta]\ntags = [\"auth\"]\n",
        ),
    ] {
        let fx = Fx::new(query);
        fx.pin("b");
        let (_, diagnostics) = fx.project().checked_statuses();
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].code, "query-empty", "{query}");
        assert_eq!(fx.auth().state, ClaimState::Matched, "{query}");
        fx.knowledge("other", "[meta]\ntopic = \"billing\"\n");
        assert_eq!(fx.auth().state, ClaimState::Matched, "{query}");
        fx.knowledge_at(dir, "c", body);
        assert_eq!(fx.reasons()[0].0, "newly-selected", "{query}");
    }
}

#[test]
fn files_without_an_id_keep_their_identity_when_they_are_first_recorded() {
    let fx = Fx::new("MATCH (e:Evidence) WHERE 'docs' IN e.dirs RETURN e");
    std::fs::create_dir(fx.root.join("docs")).unwrap();
    std::fs::write(fx.root.join("docs/c.md"), "C.\n").unwrap();
    std::fs::write(
        fx.root.join("docs/c.md.evid"),
        format!("\"$schema\" = \"{EVID_SCHEMA_URL}\"\n"),
    )
    .unwrap();
    fx.pin("b");
    assert_eq!(fx.auth().state, ClaimState::Matched);
}

#[test]
fn changing_the_query_needs_a_new_pin() {
    let fx = Fx::new(CITES_A);
    fx.knowledge("c", "");
    fx.pin("b");
    fx.query("MATCH (e:Evidence) RETURN e");
    let reasons = fx.reasons();
    assert_eq!(reasons.len(), 1, "{reasons:?}");
    assert_eq!(reasons[0].0, "definition-changed");
    assert_eq!(fx.auth().state, ClaimState::Stale);
}

#[test]
fn a_query_that_selects_no_definite_space_is_broken_and_cannot_be_pinned() {
    for query in [
        "MATCH (e:Evidence",
        "MATCH (e:Evidence)",
        "MATCH (e:Evidence) RETURN e LIMIT 1",
        "MATCH (e:Evidence) RETURN e.id",
        "MATCH (p:Command) RETURN p",
    ] {
        let fx = Fx::new(query);
        fx.knowledge(
            "generated",
            "[evidence]\nby = \"make\"\n[commands.make]\nrun = [\"true\"]\n",
        );
        assert!(fx.pin("b").has_failures(), "{query}");
        assert_eq!(fx.auth().state, ClaimState::Broken, "{query}");
        assert_eq!(fx.reasons()[0].0, "query-invalid", "{query}");
    }
}

#[test]
fn a_command_cannot_take_a_query_as_input() {
    let fx = Fx::new(CITES_A);
    fx.knowledge(
        "index",
        "[evidence]\nby = \"make\"\nfrom = [{ query = \"MATCH (e:Evidence) RETURN e\" }]\n[commands.make]\nrun = [\"true\"]\n",
    );
    let project = fx.project();
    assert!(
        project
            .problems()
            .iter()
            .any(|d| d.code == "reference" && d.is_error()),
        "{:?}",
        project.problems()
    );
}

#[test]
fn selections_are_edges_of_the_graph_but_not_dependencies() {
    let fx = Fx::new(CITES_A);
    fx.knowledge("c", &citing("mfa", "a"));
    // Queries see only what is declared, never the selections of another query.
    fx.knowledge(
        "d",
        "[[evidence]]\nid = \"weak\"\nfrom = [{ query = \"MATCH (c:Claim)-[:SELECTS]->(:Claim) RETURN c\" }]\n",
    );
    let project = fx.project();
    let graph = project
        .graph(Some("MATCH (:Claim)-[:SELECTS]->(:Claim)"))
        .unwrap();
    let edges: Vec<_> = graph.edges.iter().map(|e| e.endpoints.clone()).collect();
    assert_eq!(
        edges,
        [["b#claim:auth".to_owned(), "c#claim:mfa".to_owned()]]
    );

    let dependencies = project.show(project.get("b").unwrap()).dependencies;
    let ids: Vec<_> = dependencies.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, ["a"]);
}

#[test]
fn public_pins_are_encrypted_when_the_space_contains_a_sealed_definition() {
    for (visibility, storage) in [("public", "plain"), ("confidential", "encrypted")] {
        let fx = Fx::new(CITES_A);
        fx.knowledge("a", "visibility = \"public\"\n");
        fx.knowledge("c", &format!("visibility = \"{visibility}\"\n"));
        fx.knowledge(
            "b",
            "visibility = \"public\"\n[[evidence]]\nid = \"auth\"\nfrom = [\"a\", { query = \"MATCH (e:Evidence {id: 'c'}) RETURN e\" }]\n",
        );
        fx.pin("a");
        assert!(fx.pin("b").recorded);
        assert_eq!(fx.auth().state, ClaimState::Matched);
        let history = fx.project().version_log("b", None, false).unwrap();
        let record = serde_json::to_value(&history[0].record).unwrap();
        assert_eq!(record["adoption"]["pins"]["storage"], storage, "{record}");
        assert_eq!(record["adoption"]["content"]["kind"], "public", "{record}");
        assert_eq!(record["dependencies"], serde_json::json!(["a"]));
    }
}
