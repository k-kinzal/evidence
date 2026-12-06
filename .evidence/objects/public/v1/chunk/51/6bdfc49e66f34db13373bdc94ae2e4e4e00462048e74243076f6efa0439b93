//! End-to-end behavior through the public interface ([`Project`]) on temporary projects, without
//! the SQLite index.
//!
//! Evidence files run ordinary programs; these tests use `cp`, `cat`, `jq`, and `git`, the
//! kind of tools real projects use.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use evidence::format::{EVID_SCHEMA_URL, RunStatus};
use evidence::{ClaimHealth, Health, Object, PinOptions, Project, UpdateOptions, UpdateReport};
use serde_json::json;

fn evid(body: &str) -> String {
    format!("\"$schema\" = \"{EVID_SCHEMA_URL}\"\n{body}")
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

fn adoption_document(root: &std::path::Path) -> String {
    let ledger = evidence_ledger::Ledger::<evidence::distributed::Record>::at(
        root.join(".evidence/distributed"),
    );
    let mut entries = serde_json::Map::new();
    for (id, hash) in ledger.accepted_heads("main").unwrap() {
        let record = serde_json::to_value(ledger.record(hash).unwrap().unwrap()).unwrap();
        if let Some(value) = record.get("adoption") {
            entries.insert(id, value.clone());
        }
    }
    serde_json::json!({"evidence": entries}).to_string()
}

struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        Project::init(&root).unwrap();
        Self { _dir: dir, root }
    }

    fn write(&self, rel: &str, text: &str) -> PathBuf {
        let p = self.root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.root.join(rel)).unwrap()
    }

    /// Opens the project afresh, as a new `evidence` invocation would.
    fn project(&self) -> Project {
        Project::open(&self.root).unwrap()
    }

    fn update(&self, f: impl FnOnce(&mut UpdateOptions)) -> UpdateReport {
        let mut opts = UpdateOptions::default();
        f(&mut opts);
        self.project().update(&opts).unwrap()
    }

    fn pin(&self, targets: &[&str]) {
        let report = self
            .project()
            .pin(&PinOptions {
                targets: targets.iter().map(|t| (*t).to_owned()).collect(),
                by: Some("tester".into()),
                dry_run: false,
            })
            .unwrap();
        assert!(report.recorded, "{report:?}");
    }

    fn health(&self, id: &str) -> Health {
        let p = self.project();
        p.status(p.pair(id).unwrap()).health
    }

    /// upstream/vulns.json (outside evidence) -> raw (fetched with `cp`) -> high (filtered with
    /// `jq`) -> report.md (editable, with a claim on `high`).
    fn pipeline(&self) {
        self.write(
            "upstream/vulns.json",
            r#"[{"id":"CVE-1","severity":"high"},{"id":"CVE-2","severity":"low"}]"#,
        );
        self.write(
            "data/raw.json.evid",
            &evid(
                r#"id = "raw"

[evidence]
by = "fetch"

[commands.fetch]
run = ["cp", "../upstream/vulns.json", "{output}"]

[commands.fetch.refresh]
interval = "1h"

[commands.fetch.reproduce]
locate = { path = "upstream/vulns.json" }

[commands.fetch.verify]
run = ["jq", "-e", "length > 0", "{output}"]
"#,
            ),
        );
        self.write(
            "data/high.json.evid",
            &evid(
                r#"id = "high"

[evidence]
from = ["raw"]
by = "filter"

[commands.filter]
run = ["jq", "[.[] | select(.severity == \"high\")]", "{input.raw}"]
stdout = true
"#,
            ),
        );
        self.write(
            "reports/triage.md",
            "# Triage\n\n## Findings\n\nCVE-1 is high severity.\n\n## Background\n\nWritten by the team.\n\nUnbacked remark.\n",
        );
        self.write(
            "reports/triage.md.evid",
            &evid(
                r###"id = "triage"

[[evidence]]
id = "findings"
at = { heading = "## Findings" }
from = [{ ref = "high", at = { json = "/0" } }]
"###,
            ),
        );
    }
}

#[test]
fn initializing_a_project_preserves_its_existing_marker_or_reports_an_occupied_path() {
    let fx = Fixture::new();
    let settings = "[execution]\njobs = 2\n";
    fx.write(".evidence/config.toml", settings);
    let error = Project::initialize(&fx.root).unwrap_err();
    assert!(
        matches!(&error, evidence::Error::AlreadyInitialized(root) if *root == fx.root),
        "{error:?}"
    );
    assert_eq!(fx.read(".evidence/config.toml"), settings);

    let occupied = fx.write("occupied/.evidence", "existing file\n");
    let error = Project::initialize(occupied.parent().unwrap()).unwrap_err();
    assert!(
        matches!(&error, evidence::Error::Io { path, source }
        if *path == occupied && source.kind() == std::io::ErrorKind::AlreadyExists),
        "{error:?}"
    );
    assert_eq!(fx.read("occupied/.evidence"), "existing file\n");
}

#[test]
fn project_locates_files_inside_directory_subjects_and_reads_their_text() {
    let fx = Fixture::new();
    let nested = fx.write("assets/spec/proof.md", "A recorded proof.\n");
    fx.write("assets.evid", &evid("id = 'assets'\n"));
    fx.write("notes.txt", "A single file.\n");
    fx.write("notes.txt.evid", &evid("id = 'notes'\n"));
    fx.pin(&["assets"]);

    let project = fx.project();
    assert_eq!(project.relative(&nested), "assets/spec/proof.md");
    let located = project
        .locate(&[
            "assets/spec/proof.md".into(),
            "assets".into(),
            "notes".into(),
        ])
        .unwrap();
    assert_eq!(
        located
            .iter()
            .map(|(pair, path)| (pair.id.as_str(), path.as_deref()))
            .collect::<Vec<_>>(),
        [
            ("assets", Some("spec/proof.md")),
            ("assets", None),
            ("notes", None)
        ]
    );
    assert!(matches!(
        project.locate(&["notes.txt/child".into()]),
        Err(evidence::Error::NotFound(path)) if path == "notes.txt/child"
    ));
    assert_eq!(
        project
            .inspect()
            .subject("assets", evidence::format::RefVersion::Current)
            .unwrap()
            .text(Some("spec/proof.md"))
            .unwrap(),
        "A recorded proof.\n"
    );
}

#[test]
fn project_fingerprint_changes_when_a_subject_is_edited() {
    let fx = Fixture::new();
    fx.write("notes.txt", "Original.\n");
    fx.write("notes.txt.evid", &evid("id = 'notes'\n"));
    let project = fx.project();
    let original = project.fingerprint();
    assert_eq!(project.fingerprint(), original);

    fx.write("notes.txt", "A longer observation after the edit.\n");
    assert_ne!(project.fingerprint(), original);
}

#[test]
fn graph_keeps_input_and_claim_edges_to_the_same_evidence_separate() {
    let fx = Fixture::new();
    fx.write(".evidence/config.toml", "[store]\nencryption = false\n");
    fx.write("source.txt", "current source\n");
    fx.write("source.txt.evid", &evid("id = 'source'\n"));
    fx.write("previous.txt", "another source\n");
    fx.write("previous.txt.evid", &evid("id = 'previous'\n"));
    let store = evidence_ledger::objects::Store::at(fx.root.join(".evidence/objects"));
    let archived = store.put_bytes(b"previously recorded source\n").unwrap();
    let archived_other = store
        .put_bytes(b"previously recorded other source\n")
        .unwrap();
    fx.write(
        "report.txt.evid",
        &evid(&format!(r#"id = "report"

[[evidence]]
from = ["source"]
by = "collect"

[[evidence]]
id = "fixed"
from = [{{ ref = "source", revision = "{archived}" }}, {{ ref = "previous", revision = "{archived_other}" }}]

[[evidence]]
id = "current"
from = ["source", "report"]

[commands.collect]
run = ["cat", "{{input.source}}"]
stdout = true
"#)),
    );
    let updated = fx.update(|_| {});
    assert!(!updated.has_failures(), "{updated:?}");
    assert_eq!(fx.read("report.txt"), "current source\n");
    let project = fx.project();
    let report = project.pair("report").unwrap();
    assert_eq!(
        report
            .edges()
            .iter()
            .map(|edge| edge.relation.as_str())
            .collect::<Vec<_>>(),
        ["input", "claim", "claim"]
    );
    assert_eq!(
        serde_json::to_value(report.edges()).unwrap(),
        json!([
            {"id":"source", "relation":"input", "fixed":false},
            {"id":"source", "relation":"claim", "fixed":false},
            {"id":"previous", "relation":"claim", "fixed":true}
        ])
    );
    assert_eq!(
        project
            .dependencies("report")
            .iter()
            .map(|pair| pair.id.as_str())
            .collect::<Vec<_>>(),
        ["source", "previous"]
    );
    assert_eq!(
        project
            .dependents("source")
            .iter()
            .map(|pair| pair.id.as_str())
            .collect::<Vec<_>>(),
        ["report"]
    );
}

#[test]
fn project_views_serialize_state_and_neighbors_independently_of_companion_files() {
    let f = Fixture::new();
    f.pipeline();
    f.write(".evidence/config.toml", "[store]\nencryption = false\n");
    let report = f.update(|_| {});
    assert!(!report.has_failures());

    let project = f.project();
    let high = project.pair("high").unwrap();
    let adopted = high.file.state().content.unwrap().snapshot;
    let view = serde_json::to_value(project.show(high)).unwrap();
    assert_eq!(view["evid"], "data/high.json.evid");
    assert_eq!(view["subject"], "data/high.json");
    assert_eq!(
        view["definition"]["state"]["content"]["snapshot"],
        adopted.to_string()
    );
    assert_eq!(
        view["dependencies"],
        json!([{"id": "raw", "relation": "input", "fixed": false}])
    );
    assert_eq!(
        view["dependents"],
        json!([{"id": "triage", "relation": "claim", "fixed": false}])
    );
    assert!(view.get("working_differs").is_none());

    f.write("reports/triage.md.asse", "incomplete assessment");
    let triage = serde_json::to_value(project.show(project.pair("triage").unwrap())).unwrap();
    assert!(triage.get("assessments").is_none());
    assert!(triage.get("assessment_problem").is_none());
    f.write("data/high.json", "[]\n");
    let project = f.project();
    let high = serde_json::to_value(project.show(project.pair("high").unwrap())).unwrap();
    assert_eq!(high["working_differs"], true);
    assert_eq!(
        high["definition"]["state"]["content"]["snapshot"],
        adopted.to_string()
    );
}

fn plain_snapshot(root: &Path, body: &[u8]) -> PathBuf {
    let hex = evidence_ledger::objects::ObjectId::of(body).to_hex();
    root.join(".evidence/objects/blob")
        .join(&hex[..2])
        .join(&hex[2..])
}

#[test]
fn a_configured_store_can_read_adopted_bytes_and_reports_a_blocked_parent_path() {
    let fx = Fixture::new();
    fx.pipeline();
    fx.write(
        ".evidence/config.toml",
        "[store]\npath = 'separate/store'\nencryption = true\n",
    );
    let updated = fx.update(|_| {});
    assert!(!updated.has_failures(), "{updated:?}");
    let archived = fx.read("data/high.json");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&archived).unwrap(),
        json!([{
            "id": "CVE-1", "severity": "high"
        }])
    );
    let project = fx.project();
    let content = project.pair("high").unwrap().file.state().content.unwrap();
    assert_eq!(
        content.storage,
        evidence::format::SnapshotStorage::Encrypted
    );
    assert_eq!(
        fx.read("separate/store/.gitignore"),
        "/blob/\n/tree/\n/sealed/\n/tmp/\n"
    );
    assert!(fx.root.join("separate/store/sealed").is_dir());
    assert!(!fx.root.join(".evidence/objects/sealed").exists());
    fx.write("data/high.json", "[]\n");
    assert_eq!(
        project
            .snapshot_text(&content.snapshot.to_string())
            .unwrap(),
        archived
    );
    assert_eq!(fx.read("data/high.json"), "[]\n");

    std::fs::rename(fx.root.join("separate"), fx.root.join("previous-store")).unwrap();
    fx.write("separate", "replacement file\n");
    let Err(error) = Project::open(&fx.root) else {
        panic!("expected the configured store path to fail");
    };
    assert!(
        matches!(&error, evidence::Error::Io { path, source }
        if *path == fx.root.join("separate/store")
            && source.kind() == std::io::ErrorKind::NotADirectory),
        "{error:?}"
    );
    assert_eq!(fx.read("separate"), "replacement file\n");
}

#[test]
fn circular_claim_references_propagate_an_explicit_encryption_requirement() {
    use evidence::format::SnapshotStorage::{Encrypted, Plain};

    for (protection, storage) in [
        ("visibility = \"public\"\n\n", Plain),
        ("visibility = \"confidential\"\n\n", Encrypted),
    ] {
        let f = Fixture::new();
        for (id, other, text, explicit) in [
            (
                "a",
                "b",
                "first note\n",
                if storage == Plain { protection } else { "" },
            ),
            ("b", "a", "second note\n", protection),
        ] {
            f.write(&format!("{id}.md"), text);
            f.write(
                &format!("{id}.md.evid"),
                &evid(&format!(
                    "id = {id:?}\n\n{explicit}[[evidence]]\nid = 'paired'\nfrom = [{other:?}]\n"
                )),
            );
        }
        let mut project = f.project();
        let captured = project
            .record(|tx| {
                let a = tx.select_span(
                    "a",
                    evidence::format::RefVersion::Current,
                    None,
                    None,
                )?;
                let b = tx.select_span(
                    "b",
                    evidence::format::RefVersion::Current,
                    None,
                    None,
                )?;
                Ok([a, b])
            })
            .unwrap();
        assert_eq!(captured.len(), 2);
        for (span, text) in &captured {
            assert_eq!(span.storage, Some(storage));
            assert_eq!(
                plain_snapshot(&f.root, text.as_bytes()).exists(),
                storage == Plain
            );
        }

        if storage == Encrypted {
            let public = f
                .read("a.md.evid")
                .replace("[[evidence]]", "visibility = \"public\"\n\n[[evidence]]");
            f.write("a.md.evid", &public);
            let diagnostic = f
                .project()
                .record(|tx| {
                    tx.select_span(
                        "a",
                        evidence::format::RefVersion::Current,
                        None,
                        None,
                    )
                })
                .unwrap_err()
                .to_string();
            assert!(
                diagnostic.contains("requests public snapshots"),
                "{diagnostic}"
            );
            assert!(diagnostic.contains("`b` is encrypted"), "{diagnostic}");
            assert!(!plain_snapshot(&f.root, b"first note\n").exists());
        }
    }
}

#[test]
fn replay_archive_is_reused_for_the_same_inputs_and_replaced_for_new_bytes() {
    let fx = Fixture::new();
    fx.write(
        "input.txt.evid",
        &evid("id = 'input'\nvisibility = 'confidential'\n"),
    );
    fx.write("input.txt", "first private input\n");
    fx.write(
        "output.txt.evid",
        &evid(
            r"id = 'output'
visibility = 'confidential'

[evidence]
from = ['input']
by = 'copy'

[commands.copy]
run = ['cp', '{input.input}', '{output}']
",
        ),
    );
    let replay = || {
        let lock: serde_json::Value = serde_json::from_str(&adoption_document(&fx.root)).unwrap();
        let replay = &lock["evidence"]["output"]["replay"];
        assert_eq!(replay["inputs"], json!(["input"]));
        assert!(replay["project_key_wrap"].is_string(), "{replay}");
        assert!(replay["inputs_wrap"].is_string(), "{replay}");
        replay["object"]
            .as_str()
            .unwrap()
            .parse::<evidence_ledger::objects::ObjectId>()
            .unwrap()
    };

    let first = fx.update(|_| {});
    assert_eq!(first.runs.len(), 1);
    assert_eq!(first.runs[0].status, Some(RunStatus::Changed));
    assert_eq!(fx.read("output.txt"), "first private input\n");
    let original_archive = replay();

    let repeated = fx.update(|options| options.force = true);
    assert_eq!(repeated.runs.len(), 1);
    assert_eq!(repeated.runs[0].status, Some(RunStatus::Unchanged));
    assert_eq!(replay(), original_archive);

    fx.write("input.txt", "second private input\n");
    let revised = fx.update(|_| {});
    assert_eq!(revised.runs.len(), 1);
    assert_eq!(revised.runs[0].status, Some(RunStatus::Changed));
    assert_eq!(fx.read("output.txt"), "second private input\n");
    assert_ne!(replay(), original_archive);
}

#[test]
fn a_production_using_its_previous_subject_cannot_publish_it_as_plaintext() {
    use evidence::format::SnapshotStorage::Encrypted;

    let f = Fixture::new();
    let recipe = evid(
        r#"id = "journal"

[evidence]
by = "append"

[commands.append]
run = ["sh", "-c", 'if test -f "$1"; then cat "$1"; fi; printf "entry\n"', "sh", "{subject}"]
stdout = true
"#,
    );
    f.write("journal.txt.evid", &recipe);
    assert!(!f.update(|_| {}).has_failures());
    assert_eq!(f.read("journal.txt"), "entry\n");
    assert!(!f.update(|opts| opts.force = true).has_failures());
    let accepted = "entry\nentry\n";
    assert_eq!(f.read("journal.txt"), accepted);
    let project = f.project();
    let state = project.pair("journal").unwrap().file.state();
    let recorded = state.content.unwrap();
    assert_eq!(recorded.storage, Encrypted);
    assert_eq!(
        recorded.snapshot,
        evidence_ledger::objects::ObjectId::of(accepted.as_bytes())
    );

    f.write(
        "journal.txt.evid",
        &recipe.replace("[evidence]", "visibility = \"public\"\n\n[evidence]"),
    );
    let denied = f.update(|opts| opts.force = true);
    assert!(denied.has_failures());
    assert_eq!(denied.runs[0].status, Some(RunStatus::Failed));
    let error = denied.runs[0].message.as_ref().unwrap();
    assert!(error.contains("`previous subject` is encrypted"), "{error}");
    assert_eq!(f.read("journal.txt"), accepted);
    assert!(!plain_snapshot(&f.root, accepted.as_bytes()).exists());
    let project = f.project();
    assert_eq!(
        project
            .pair("journal")
            .unwrap()
            .file
            .state()
            .content
            .unwrap()
            .snapshot,
        recorded.snapshot
    );
}

#[test]
fn snapshot_encryption_follows_used_versions_and_keeps_metadata_private() {
    use evidence::format::SnapshotStorage::{Encrypted, Plain};

    let fx = Fixture::new();
    for (id, storage) in [
        ("public", "visibility = \"public\"\n"),
        ("private", ""),
    ] {
        fx.write(
            &format!("{id}.txt.evid"),
            &evid(&format!(
                r#"id = "{id}"
{storage}
[evidence]
by = "fetch"

[commands.fetch]
run = ["printf", "same input"]
stdout = true
"#
            )),
        );
    }
    for (id, inputs, storage) in [
        ("public-result", "\"public\"", "visibility = \"public\"\n"),
        ("mixed-result", "\"public\", \"private\"", ""),
        (
            "forced-result",
            "\"public\"",
            "visibility = \"confidential\"\n",
        ),
        ("denied-result", "\"private\"", "visibility = \"public\"\n"),
    ] {
        fx.write(
            &format!("{id}.txt.evid"),
            &evid(&format!(
                r#"id = "{id}"
{storage}
[evidence]
from = [{inputs}]
by = "derive"

[commands.derive]
run = ["printf", "{id} body"]
stdout = true
"#
            )),
        );
    }

    let report = fx.update(|_| {});
    let denied = report
        .runs
        .iter()
        .find(|r| r.id == "denied-result")
        .unwrap();
    assert_eq!(denied.status, Some(RunStatus::Failed));
    assert!(
        denied
            .message
            .as_ref()
            .unwrap()
            .contains("`private` is encrypted")
    );
    assert!(!fx.root.join("denied-result.txt").exists());
    assert!(!plain_snapshot(&fx.root, b"denied-result body").exists());
    let project = fx.project();
    let lock: serde_json::Value = serde_json::from_str(&adoption_document(&fx.root)).unwrap();
    for (id, storage, name) in [
        ("public", Plain, "fetch"),
        ("private", Encrypted, "fetch"),
        ("public-result", Plain, "derive"),
        ("mixed-result", Encrypted, "derive"),
        ("forced-result", Encrypted, "derive"),
    ] {
        let state = project.pair(id).unwrap().file.state();
        assert_eq!(state.content.as_ref().unwrap().storage, storage, "{id}");
        assert_eq!(state.runs[name].subject_storage, Some(storage), "{id}");
        let evid = fx.read(&format!("{id}.txt.evid"));
        assert!(!evid.contains("[state"), "{id}");
        if storage == Plain {
            assert!(lock["evidence"][id]["plain"].is_object(), "{id}");
        } else {
            let replay = &lock["evidence"][id]["replay"];
            assert!(replay["project_key_wrap"].is_string(), "{id}: {replay}");
            // `private` has the same bytes as `public`, so its snapshot is already in the plain
            // store and is not used as a high-entropy input wrap.
            assert!(replay.get("inputs_wrap").is_none(), "{id}: {replay}");
        }
    }
    let mixed = project.pair("mixed-result").unwrap().file.state();
    let used = &mixed.runs["derive"].inputs;
    assert_eq!(used["public"].snapshot, used["private"].snapshot);
    assert_eq!(used["public"].storage, Some(Plain));
    assert_eq!(used["private"].storage, Some(Encrypted));
    assert_eq!(
        std::fs::read(plain_snapshot(&fx.root, b"public-result body")).unwrap(),
        b"public-result body"
    );
    assert!(!plain_snapshot(&fx.root, b"mixed-result body").exists());
    assert!(!plain_snapshot(&fx.root, b"forced-result body").exists());

    let checkout = Fixture::new();
    for file in ["public.txt.evid", "public-result.txt.evid"] {
        checkout.write(file, &fx.read(file));
    }
    copy_adopted_records(&fx.root, &checkout.root);
    // A checkout needs the published chunks as well as the definition of an accepted revision.
    let error = checkout
        .project()
        .update(&UpdateOptions::default())
        .unwrap_err();
    assert!(error.to_string().contains("not found"), "{error}");
    assert!(!checkout.root.join("public-result.txt").exists());
}

#[test]
fn encrypted_pins_can_be_recovered_without_cached_state_and_missing_objects_are_reported() {
    use std::io::Read as _;

    let fx = Fixture::new();
    fx.pipeline();
    let report = fx.update(|_| {});
    assert!(!report.has_failures(), "{report:?}");
    fx.pin(&["triage"]);
    let project = fx.project();
    let expected = project.pair("triage").unwrap().file.state().pins;
    assert_eq!(expected.len(), 1);
    let findings = &expected["findings"];
    assert_eq!(findings.recorded_by.as_deref(), Some("tester"));
    assert_eq!(findings.evidence.len(), 1);
    assert!(findings.content.snapshot.to_string().starts_with("sha256:"));
    let lock: serde_json::Value = serde_json::from_str(&adoption_document(&fx.root)).unwrap();
    let pin = &lock["evidence"]["triage"]["pins"];
    assert_eq!(pin["storage"], "encrypted");
    let object: evidence_ledger::objects::ObjectId =
        pin["object"].as_str().unwrap().parse().unwrap();
    let key = evidence_ledger::read_key(&fx.root.join(".evidence/private/key"))
        .unwrap()
        .unwrap();
    let scoped = evidence_ledger::confidentiality::ScopedKey::record_field(&key, "pins").unwrap();
    assert_eq!(pin["key"], scoped.id().to_string());
    let chunks = evidence_ledger::objects::ChunkStore::new(
        fx.root.join(".evidence/objects/confidential/v1"),
        fx.root.join(".evidence/objects/tmp"),
    );
    let mut sealed = Vec::new();
    chunks
        .open(&object)
        .unwrap()
        .read_to_end(&mut sealed)
        .unwrap();
    let payload = scoped.open(b"triage", &sealed).unwrap();
    let archived = serde_json::from_slice::<std::collections::BTreeMap<_, _>>(&payload).unwrap();
    assert_eq!(archived, expected);
    assert!(scoped.open(b"another", &sealed).is_err());
    assert!(project.verify_store().unwrap().corrupt.is_empty());

    std::fs::rename(
        fx.root.join(".evidence/private/worktree.sqlite"),
        fx.root.join(".evidence/private/saved-state.sqlite"),
    )
    .unwrap();
    let reopened = fx.project();
    let actual = reopened.pair("triage").unwrap().file.state();
    assert_eq!(actual.pins, expected);
    assert!(!actual.pins_locked);

    let hex = object.to_hex();
    let manifest = fx
        .root
        .join(".evidence/objects/confidential/v1/manifest")
        .join(&hex[..2])
        .join(&hex[2..]);
    let original = std::fs::read(&manifest).unwrap();
    std::fs::remove_file(&manifest).unwrap();
    assert_eq!(
        reopened.verify_store().unwrap().corrupt,
        [object.to_string()]
    );
    std::fs::write(manifest, original).unwrap();
    assert!(reopened.verify_store().unwrap().corrupt.is_empty());
}

#[test]
fn loading_rejects_unsupported_versions_and_conflicting_references_in_a_written_adoption() {
    let fx = Fixture::new();
    fx.pipeline();
    fx.write(
        "public.txt.evid",
        &evid(
            r#"id = "public"
visibility = "public"

[evidence]
by = "fetch"

[commands.fetch]
run = ["printf", "%s", "published text"]
stdout = true
"#,
        ),
    );
    let result = fx.update(|_| {});
    assert!(!result.has_failures(), "{result:?}");
    let lock: serde_json::Value = serde_json::from_str(&adoption_document(&fx.root)).unwrap();
    let ledger = evidence_ledger::Ledger::<evidence::distributed::Record>::at(
        fx.root.join(".evidence/distributed"),
    );
    let prior = ledger.accepted_head("main", "high").unwrap().unwrap();
    let record = serde_json::to_value(ledger.record(prior).unwrap().unwrap()).unwrap();
    let mut unsupported = record.clone();
    unsupported["version"] = json!(99);
    let mut replay_inputs = record.clone();
    replay_inputs["adoption"]["replay"]["inputs"] = json!(["unexpected"]);
    let mut both = record.clone();
    both["adoption"]["plain"] = lock["evidence"]["public"]["plain"].clone();
    let mut no_wraps = record.clone();
    no_wraps["adoption"]["replay"]
        .as_object_mut()
        .unwrap()
        .remove("project_key_wrap");
    no_wraps["adoption"]["replay"]
        .as_object_mut()
        .unwrap()
        .remove("inputs_wrap");
    for value in [unsupported, replay_inputs, both, no_wraps] {
        let invalid: evidence::distributed::Record = serde_json::from_value(value).unwrap();
        assert!(ledger.save(&invalid).is_err());
        assert_eq!(ledger.accepted_head("main", "high").unwrap(), Some(prior));
        assert_eq!(fx.read("public.txt"), "published text");
    }
    let mut unknown_field = record;
    unknown_field["adoption"]["replay"]["grant"] = json!("unknown");
    assert!(serde_json::from_value::<evidence::distributed::Record>(unknown_field).is_err());
    let reopened = fx.project();
    assert!(reopened.verify_store().unwrap().corrupt.is_empty());
    let published: evidence_ledger::objects::ObjectId =
        lock["evidence"]["public"]["plain"]["object"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
    let hex = published.to_hex();
    let manifest = fx
        .root
        .join(".evidence/objects/public/v1/manifest")
        .join(&hex[..2])
        .join(&hex[2..]);
    let original = std::fs::read(&manifest).unwrap();
    std::fs::remove_file(&manifest).unwrap();
    assert_eq!(
        reopened.verify_store().unwrap().corrupt,
        [published.to_string()]
    );
    assert_eq!(fx.read("public.txt"), "published text");
    std::fs::write(manifest, original).unwrap();
    assert!(reopened.verify_store().unwrap().corrupt.is_empty());
    assert!(
        reopened
            .pair("high")
            .unwrap()
            .file
            .state()
            .content
            .is_some()
    );
}

#[test]
fn policy_change_on_identical_bytes_cascades_and_preserves_the_previous_copy_in_history() {
    use evidence::format::SnapshotStorage::Encrypted;

    let fx = Fixture::new();
    let source = evid(
        r#"id = "raw"
visibility = "public"

[evidence]
by = "fetch"

[commands.fetch]
run = ["printf", "fixed bytes"]
stdout = true
"#,
    );
    fx.write("raw.txt.evid", &source);
    fx.write(
        "derived.txt.evid",
        &evid(
            r#"id = "derived"

[evidence]
from = ["raw"]
by = "copy"

[commands.copy]
run = ["cp", "{input.raw}", "{output}"]
"#,
        ),
    );
    assert!(!fx.update(|_| {}).has_failures());
    let plain = plain_snapshot(&fx.root, b"fixed bytes");
    assert!(plain.exists());
    fx.write(
        "raw.txt.evid",
        &fx.read("raw.txt.evid")
            .replace("visibility = \"public\"", "visibility = \"confidential\""),
    );
    let report = fx.update(|_| {});
    assert!(!report.has_failures(), "{report:?}");
    assert_eq!(report.runs.len(), 2, "{report:?}");
    for run in &report.runs {
        let expected = if run.id == "raw" {
            RunStatus::Changed
        } else {
            RunStatus::Unchanged
        };
        assert_eq!(run.status, Some(expected), "{run:?}");
        assert!(!run.content.as_ref().unwrap().changed);
    }
    let mut project = fx.project();
    let state = project.pair("derived").unwrap().file.state();
    assert_eq!(state.content.as_ref().unwrap().storage, Encrypted);
    assert_eq!(state.runs["copy"].inputs["raw"].storage, Some(Encrypted));
    project.prune_store(false).unwrap();
    assert!(plain.exists());
    project.prune_store(true).unwrap();
    assert!(!plain.exists());
    let snapshot = state.content.unwrap().snapshot;
    assert_eq!(
        project.object(&snapshot.to_string()).unwrap(),
        Object::File(b"fixed bytes".to_vec())
    );
}

#[test]
fn written_citations_inherit_protection_before_a_snapshot_is_written() {
    use evidence::format::SnapshotStorage::{Encrypted, Plain};

    let fx = Fixture::new();
    for (id, visibility) in [
        ("manual-private", ""),
        ("manual-public", "visibility = \"public\"\n"),
        ("manual-derived", "visibility = \"public\"\n"),
    ] {
        let target = if id == "manual-derived" {
            "manual-public"
        } else {
            id
        };
        fx.write(&format!("{id}.txt"), &format!("{id} body\n"));
        fx.write(
            &format!("{id}.txt.evid"),
            &evid(&format!(
                r#"id = "{id}"
{visibility}
[[evidence]]
id = "boundary"
at = {{ lines = "1" }}
from = ["{target}"]
"#
            )),
        );
        fx.pin(&[id]);
    }
    let p = fx.project();
    let private = p.pair("manual-private").unwrap().file.state();
    assert_eq!(private.pins["boundary"].content.storage, Some(Encrypted));
    let public = p.pair("manual-public").unwrap().file.state();
    assert_eq!(public.pins["boundary"].content.storage, Some(Plain));
    let derived = p.pair("manual-derived").unwrap().file.state();
    assert_eq!(derived.pins["boundary"].content.storage, Some(Plain));
    assert!(!plain_snapshot(&fx.root, b"manual-private body\n").exists());
    assert!(plain_snapshot(&fx.root, b"manual-derived body\n").exists());

    fx.write("draft.txt", "new manual text\n");
    fx.write(
        "draft.txt.evid",
        &evid(
            r#"id = "draft"
visibility = "public"

[[evidence]]
id = "check"
at = { lines = "1" }
from = ["manual-private"]
"#,
        ),
    );
    let pin = fx
        .project()
        .pin(&PinOptions {
            targets: vec!["draft".into()],
            ..PinOptions::default()
        })
        .unwrap();
    assert!(pin.has_failures());
    assert!(!plain_snapshot(&fx.root, b"new manual text\n").exists());

    let revision = private.pins["boundary"].content.snapshot;
    fx.write(
        "manual-private.txt.evid",
        &fx.read("manual-private.txt.evid")
            .replace("[[evidence]]", "visibility = \"public\"\n\n[[evidence]]"),
    );
    fx.write("historical.txt", "cites archived encrypted version\n");
    let historical_evid = evid(&format!(
        r#"id = "historical"
visibility = "public"

[[evidence]]
id = "check"
at = {{ lines = "1" }}
from = [{{ ref = "manual-private", revision = "{revision}" }}]
"#
    ));
    fx.write("historical.txt.evid", &historical_evid);
    let pin = fx
        .project()
        .pin(&PinOptions {
            targets: vec!["historical".into()],
            ..PinOptions::default()
        })
        .unwrap();
    assert!(pin.has_failures(), "{pin:?}");
    assert!(!plain_snapshot(&fx.root, b"cites archived encrypted version\n").exists());
    fx.write(
        "historical.txt.evid",
        &historical_evid.replace("visibility = \"public\"\n", ""),
    );
    fx.pin(&["historical"]);
    let p = fx.project();
    let state = p.pair("historical").unwrap().file.state();
    assert_eq!(state.pins["check"].content.storage, Some(Encrypted));
    assert_eq!(state.pins["check"].evidence[0].storage, Some(Encrypted));
    assert!(!plain_snapshot(&fx.root, b"cites archived encrypted version\n").exists());
}

#[test]
fn an_unpinned_input_checks_the_current_citation_before_publication() {
    use evidence::format::SnapshotStorage::{Encrypted, Plain};

    let fx = Fixture::new();
    fx.write("source.txt", "cited source\n");
    for (visibility, body, storage) in [
        ("public", "public reading\n", Plain),
        ("confidential", "private reading\n", Encrypted),
    ] {
        fx.write(
            "source.txt.evid",
            &evid(&format!("id = 'source'\nvisibility = '{visibility}'\n")),
        );
        fx.write(
            "reading.txt.evid",
            &evid(&format!(
                "id = 'reading'\nvisibility = '{visibility}'\n[[evidence]]\nid = 'review'\nat = {{ lines = '1' }}\nfrom = ['source']\n"
            )),
        );
        fx.write(
            "report.txt.evid",
            &evid(&format!(
                "id = 'report'\nvisibility = '{visibility}'\n[evidence]\nfrom = ['reading']\nby = 'copy'\n[commands.copy]\nrun = ['cp', '{{input.reading}}', '{{output}}']\n"
            )),
        );

        fx.write("reading.txt", body);
        let report = fx.update(|opts| opts.force = true);
        assert!(!report.has_failures(), "{report:?}");
        assert_eq!(fx.read("report.txt"), body);
        let project = fx.project();
        assert!(
            project
                .pair("reading")
                .unwrap()
                .file
                .state()
                .pins
                .is_empty()
        );
        let state = project.pair("report").unwrap().file.state();
        assert_eq!(state.runs["copy"].inputs["reading"].storage, Some(storage));
        assert_eq!(state.content.unwrap().storage, storage);
        let public_object = plain_snapshot(&fx.root, body.as_bytes());
        if storage == Plain {
            assert_eq!(std::fs::read(public_object).unwrap(), body.as_bytes());
        } else {
            assert!(!public_object.exists());
        }
    }
}

#[test]
fn full_pipeline_update_and_pin() {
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
    assert!(evid.starts_with(&format!("\"$schema\" = \"{EVID_SCHEMA_URL}\"\nid = \"raw\"")));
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
    assert!(!project.version_log("raw", None, false).unwrap().is_empty());

    // Nothing is due or stale now.
    assert!(fx.update(|_| {}).runs.is_empty());

    // The report is not pinned yet: stale claim; primary lines count as primary.
    assert_eq!(fx.health("triage"), Health::Stale);
    fx.pin(&["triage"]);
    assert_eq!(fx.health("triage"), Health::Ok);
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
    assert!(
        findings.reasons[0].message.contains("high#json:/0"),
        "{:?}",
        findings.reasons
    );
}

#[test]
fn merging_public_pins_records_concurrent_changes_to_the_same_claim() {
    let fx = Fixture::new();
    let source = "stable source text\n";
    let body = "shared statement\nleft statement\nright statement\n";
    fx.write("source.txt", source);
    fx.write(
        "source.txt.evid",
        &evid("id = 'source'\nvisibility = 'public'\n"),
    );
    fx.write("notes.txt", body);
    let definition = evid(
        r"id = 'notes'
visibility = 'public'

[[evidence]]
id = 'shared'
at = { lines = '1' }
from = [{ ref = 'source', at = { lines = '1' } }]

[[evidence]]
id = 'left'
at = { lines = '2' }
from = [{ ref = 'source', at = { lines = '1' } }]

[[evidence]]
id = 'right'
at = { lines = '3' }
from = [{ ref = 'source', at = { lines = '1' } }]
",
    );
    fx.write("notes.txt.evid", &definition);
    assert!(!fx.update(|_| {}).has_failures());
    fx.pin(&["source"]);
    let base_at = "2025-01-01T00:00:00Z".parse().unwrap();
    let left_at = "2025-01-02T00:00:00Z".parse().unwrap();
    let right_at = "2025-01-03T00:00:00Z".parse().unwrap();
    let pin = |project: &mut Project, claims: &[&str]| {
        let report = project
            .pin(&PinOptions {
                targets: claims
                    .iter()
                    .map(|claim| format!("notes#{claim}"))
                    .collect(),
                by: None,
                dry_run: false,
            })
            .unwrap();
        assert!(report.recorded && !report.has_failures(), "{report:?}");
        let history = project.version_log("notes", None, false).unwrap();
        let record = serde_json::to_value(&history[0].record).unwrap();
        assert_eq!(record["adoption"]["pins"]["storage"], "plain", "{record}");
        history[0].version
    };
    let mut project = fx.project().at(base_at);
    let base = pin(&mut project, &["shared"]);
    project.change_branch("left-pins", false).unwrap();
    project.change_branch("right-pins", false).unwrap();

    project.switch_branch("left-pins").unwrap();
    let mut project = project.at(left_at);
    let left = pin(&mut project, &["shared", "left"]);
    let left_pins = project.pair("notes").unwrap().file.state().pins;
    assert_eq!(left_pins["shared"].recorded_at, left_at);
    assert!(!left_pins.contains_key("right"));

    project.switch_branch("right-pins").unwrap();
    let mut project = project.at(right_at);
    let right = pin(&mut project, &["shared", "right"]);
    let right_pins = project.pair("notes").unwrap().file.state().pins;
    assert_eq!(right_pins["shared"].recorded_at, right_at);
    assert!(!right_pins.contains_key("left"));

    let issues = project.merge_branch("left-pins").unwrap();
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].code, "conflict");
    let history = project.version_log("notes", None, false).unwrap();
    let last = &history[0].record;
    assert_eq!(last.kind, evidence::distributed::RecordKind::Conflict);
    assert_eq!(last.conflicts, ["pins.shared"]);
    assert_eq!(last.ancestor, Some(base));
    let mut parents = [left, right];
    parents.sort_unstable();
    assert_eq!(last.parents, parents);
    let notes = project.pair("notes").unwrap();
    let pins = notes.file.state().pins;
    assert_eq!(pins, right_pins);
    assert_eq!(fx.read("notes.txt"), body);
    assert_eq!(fx.read("notes.txt.evid"), definition);
}

#[test]
fn fixed_revisions_ignore_upstream_changes_but_not_edits() {
    let fx = Fixture::new();
    fx.pipeline();
    fx.update(|_| {});
    let p = fx.project();
    let high = p.status(p.pair("high").unwrap()).snapshot.unwrap();
    let evid = fx.read("reports/triage.md.evid").replace(
        "at = { json = \"/0\" } }",
        &format!("at = {{ json = \"/0\" }}, revision = \"{high}\" }}"),
    );
    fx.write("reports/triage.md.evid", &evid);
    fx.pin(&["reports/triage.md"]);
    fx.write(
        "upstream/vulns.json",
        r#"[{"id":"CVE-9","severity":"high"}]"#,
    );
    fx.update(|o| o.force = true);
    assert_eq!(
        fx.health("triage"),
        Health::Ok,
        "a fixed revision does not follow upstream changes"
    );

    // Editing the claimed text breaks the claim: its heading is gone.
    let text = fx
        .read("reports/triage.md")
        .replace("## Findings", "## Findings (updated)");
    fx.write("reports/triage.md", &text);
    let p = fx.project();
    let st = p.status(p.pair("triage").unwrap());
    assert_eq!(
        st.health,
        Health::Broken,
        "heading no longer exists: {:?}",
        st.reasons
    );
}

#[test]
fn invalid_output_keeps_previous_snapshot() {
    let fx = Fixture::new();
    fx.pipeline();
    fx.update(|_| {});
    let before = fx.read("data/raw.json");

    // Malformed JSON is rejected before adoption.
    fx.write("upstream/vulns.json", "{not json");
    let report = fx.update(|o| o.targets = vec!["raw".into()]);
    assert_eq!(report.runs[0].status, Some(RunStatus::Failed));
    assert!(
        report.runs[0]
            .message
            .as_deref()
            .unwrap()
            .contains("invalid JSON")
    );
    assert_eq!(
        fx.read("data/raw.json"),
        before,
        "good data is never replaced by bad data"
    );
    assert_eq!(fx.health("raw"), Health::Failed);
    assert_eq!(report.runs.len(), 1, "failed runs do not cascade");

    // Fails verification (empty array).
    fx.write("upstream/vulns.json", "[]");
    let report = fx.update(|o| o.targets = vec!["raw".into()]);
    assert!(
        report.runs[0]
            .message
            .as_deref()
            .unwrap()
            .contains("verification failed")
    );
    assert_eq!(fx.read("data/raw.json"), before);

    // Recovery clears the failure.
    fx.write(
        "upstream/vulns.json",
        r#"[{"id":"CVE-5","severity":"high"}]"#,
    );
    fx.update(|o| o.targets = vec!["raw".into()]);
    assert_eq!(fx.health("raw"), Health::Ok);
}

#[test]
fn intervals_isolation_and_dry_run() {
    let fx = Fixture::new();
    fx.pipeline();
    fx.update(|_| {});

    // Two hours later the 1h source is due; `update` without paths picks it up.
    let later = jiff::Timestamp::now()
        .checked_add(jiff::SignedDuration::from_hours(2))
        .unwrap();
    let plan = fx
        .project()
        .at(later)
        .update(&UpdateOptions {
            dry_run: true,
            ..UpdateOptions::default()
        })
        .unwrap();
    assert!(plan.dry_run);
    assert_eq!(
        plan.runs.len(),
        2,
        "raw is due; high would cascade: {:?}",
        plan.runs
    );
    assert_eq!(plan.runs[0].reasons[0].code, "due");
    assert!(plan.runs.iter().all(|r| r.status.is_none()));

    // --isolated updates only the selection and reports dependents as affected.
    fx.write(
        "upstream/vulns.json",
        r#"[{"id":"CVE-7","severity":"high"}]"#,
    );
    let report = fx.update(|o| {
        o.targets = vec!["raw".into()];
        o.isolated = true;
    });
    assert!(!report.dry_run);
    assert_eq!(report.runs.len(), 1);
    assert_eq!(
        report.affected,
        vec!["high".to_owned(), "triage".to_owned()]
    );
    assert_eq!(fx.health("high"), Health::Stale);

    // A plain update now catches up the stale filtered pair.
    let report = fx.update(|_| {});
    assert_eq!(report.runs.len(), 1);
    assert_eq!(report.runs[0].id, "high");
}

#[test]
fn modified_subjects_and_missing_subjects_are_detected() {
    let fx = Fixture::new();
    fx.pipeline();
    fx.update(|_| {});
    fx.write("data/high.json", "[]\n");
    assert_eq!(fx.health("high"), Health::Modified);
    let report = fx.update(|_| {});
    assert_eq!(report.runs[0].id, "high");
    assert_eq!(fx.health("high"), Health::Ok);

    std::fs::remove_file(fx.root.join("data/high.json")).unwrap();
    assert_eq!(fx.health("high"), Health::Missing);
    fx.update(|_| {});
    assert!(fx.root.join("data/high.json").is_file());
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// A git sync is an ordinary directory source: `git clone` writes `{output}`, and the commit
/// is recorded through a locator command. Nothing in Evidence knows about git.
#[test]
fn directory_sources_and_store_prune() {
    let fx = Fixture::new();
    let upstream = fx.root.join("upstream-repo");
    fx.write("upstream-repo/a.txt", "a");
    fx.write("upstream-repo/sub/b.txt", "b");
    git(&upstream, &["init", "-q", "-b", "main"]);
    git(&upstream, &["add", "."]);
    git(&upstream, &["commit", "-q", "-m", "one"]);
    let first = git(&upstream, &["rev-parse", "HEAD"]);
    fx.write(
        "mirror.evid",
        &evid(
            r#"id = "mirror"

[evidence]
by = "sync"

[commands.sync]
run = ["git", "clone", "-q", "--depth=1", "--branch", "main", "file://{root}/upstream-repo", "{output}"]

[commands.sync.reproduce]
locate = { remote = "upstream-repo", ref = "main", commit = ["git", "-C", "{output}", "rev-parse", "HEAD"] }
"#,
        ),
    );
    fx.update(|_| {});
    assert_eq!(fx.read("mirror/sub/b.txt"), "b");
    let p = fx.project();
    let state = p.pair("mirror").unwrap().file.state();
    assert_eq!(state.runs["sync"].locator["commit"], first);
    assert_eq!(state.runs["sync"].locator["ref"], "main");
    let snap = state.content.unwrap().snapshot;
    let a = evidence_ledger::objects::ObjectId::of(b"a").short();
    let b = evidence_ledger::objects::ObjectId::of(b"b").short();
    assert_eq!(
        p.snapshot_text(&snap.to_string()).unwrap(),
        format!("a.txt  {a}\nsub/b.txt  {b}")
    );
    assert_eq!(
        p.object(&format!("{snap}:sub/b.txt")).unwrap(),
        Object::File(b"b".to_vec())
    );
    assert!(
        p.object(&format!("{snap}:.git")).is_err(),
        "the .git directory is not part of the snapshot"
    );

    fx.write("upstream-repo/a.txt", "changed");
    git(&upstream, &["commit", "-q", "-am", "two"]);
    let report = fx.update(|o| o.force = true);
    assert_eq!(report.runs[0].status, Some(RunStatus::Changed));
    let p = fx.project();
    let state = p.pair("mirror").unwrap().file.state();
    assert_eq!(
        state.runs["sync"].locator["commit"],
        git(&upstream, &["rev-parse", "HEAD"])
    );
    // The old tree is still referenced by history, so it survives a normal prune.
    let kept = fx.project().prune_store(false).unwrap();
    assert_eq!(kept.removed, 0);
    assert!(fx.project().object(&snap.to_string()).is_ok());
    let dropped = fx.project().prune_store(true).unwrap();
    assert!(dropped.removed > 0);
    assert!(fx.project().object(&snap.to_string()).is_err());
}

#[test]
fn cycles_and_unknown_refs_are_reported() {
    let fx = Fixture::new();
    fx.write(
        "a.json.evid",
        &evid(
            "id = \"a\"\n[evidence]\nfrom = [\"b\"]\nby = \"t\"\n[commands.t]\nrun = [\"cp\", \"{input.b}\", \"{output}\"]\n",
        ),
    );
    fx.write(
        "b.json.evid",
        &evid(
            "id = \"b\"\n[evidence]\nfrom = [\"a\", \"ghost\"]\nby = \"t\"\n[commands.t]\nrun = [\"cp\", \"{input.a}\", \"{output}\"]\n",
        ),
    );
    let p = fx.project();
    let diagnostics = p.problems();
    assert!(
        diagnostics.iter().any(|diagnostic| {
            diagnostic.code == "cycle"
                && diagnostic.message == "command dependency cycle: a/t -> b/t -> a/t"
        }),
        "{diagnostics:?}"
    );
    assert!(
        diagnostics.iter().any(|diagnostic| {
            diagnostic.code == "unknown-ref"
                && diagnostic.message.contains("ghost")
                && diagnostic.file.as_deref() == Some(Path::new("b.json.evid"))
        }),
        "{diagnostics:?}"
    );
    let err = fx
        .project()
        .update(&UpdateOptions {
            ..UpdateOptions::default()
        })
        .unwrap_err();
    assert!(
        matches!(&err, evidence::Error::Cycle(path) if path == &["a/t", "b/t", "a/t"]),
        "{err}"
    );
    assert!(!fx.root.join("a.json").exists());
    assert!(!fx.root.join("b.json").exists());
}

#[test]
fn directory_subjects_are_not_scanned_for_evidence_files() {
    let fx = Fixture::new();
    fx.write("vendor/repo/inner.json.evid", "garbage");
    fx.write(
        "vendor/repo.evid",
        &evid(
            "id = \"repo\"\n[evidence]\nby = \"sync\"\n[commands.sync]\nrun = [\"git\", \"clone\", \"x\", \"{output}\"]\n",
        ),
    );
    let p = fx.project();
    assert_eq!(p.pairs().len(), 1);
    assert!(p.problems().is_empty(), "{:?}", p.problems());
}

#[test]
fn version_diffs_report_changed_definitions_and_pins_for_identical_subject_bytes() {
    let fx = Fixture::new();
    fx.write("notes.txt", "first observation\nsecond observation\n");
    let before = evid(
        r#"id = "notes"
visibility = "public"

[[evidence]]
id = "fact"
at = { lines = "1" }
from = ["notes"]

[meta]
title = "First title"
description = "Obsolete notes"
"#,
    );
    fx.write("notes.txt.evid", &before);
    fx.pin(&["notes"]);
    let history = fx.project().version_log("notes", None, false).unwrap();
    let first = format!("notes@{}", history[0].version);
    assert!(history[0].changes.contains(&"subject".into()));
    assert!(history[0].changes.contains(&"pin:fact".into()));

    let after = before
        .replace("First title", "Revised title")
        .replace("description = \"Obsolete notes\"", "tags = [\"reviewed\"]")
        .replace("lines = \"1\"", "lines = \"2\"");
    fx.write("notes.txt.evid", &after);
    fx.pin(&["notes"]);
    let project = fx.project();
    let result = project.version_diff(&first, Some("notes")).unwrap();
    let changes = [
        "~evidence.fact.at.lines",
        "-meta.description",
        "+meta.tags",
        "~meta.title",
        "subject",
        "pin:fact",
    ];
    assert_eq!(result.changes, changes);
    assert_eq!(
        result.definition,
        [
            "~evidence.fact.at.lines",
            "    - \"1\"",
            "    + \"2\"",
            "-meta.description",
            "    - \"Obsolete notes\"",
            "+meta.tags",
            "    + [\"reviewed\"]",
            "~meta.title",
            "    - \"First title\"",
            "    + \"Revised title\"",
        ]
    );
    assert_eq!(result.subject, None);
    assert!(result.claims.is_empty());

    let history = project.version_log("notes", None, false).unwrap();
    assert_eq!(
        history[0].record.kind,
        evidence::distributed::RecordKind::Pin
    );
    assert_eq!(history[0].changes, ["subject", "pin:fact"]);
    assert_eq!(
        history[1].record.kind,
        evidence::distributed::RecordKind::Define
    );
    assert_eq!(
        history[1].changes,
        [
            "~evidence.fact.at.lines",
            "-meta.description",
            "+meta.tags",
            "~meta.title",
        ]
    );
    let same = project.version_diff("notes", Some("notes")).unwrap();
    assert!(same.changes.is_empty(), "{same:?}");
    assert!(same.definition.is_empty());
    assert_eq!(same.subject, None);
    assert!(same.claims.is_empty());
}

#[test]
fn merges_disjoint_text_edits_at_the_size_limit_and_keeps_both_oversized_versions() {
    use evidence::distributed::RecordKind;

    const LIMIT: usize = 256 * 1024;
    for size in [LIMIT, LIMIT + 1] {
        let fx = Fixture::new();
        let middle = "x".repeat(size - "first\n\nthird\n".len());
        let body = |first, third| format!("{first}\n{middle}\n{third}\n");
        fx.write("notes.txt", &body("first", "third"));
        fx.write(
            "notes.txt.evid",
            &evid("id = 'notes'\nvisibility = 'public'\n"),
        );
        fx.pin(&["notes"]);
        let mut project = fx.project();
        let head =
            |project: &Project| project.version_log("notes", None, false).unwrap()[0].version;
        let base = head(&project);
        project.change_branch("proposal", false).unwrap();
        project.switch_branch("proposal").unwrap();
        fx.write("notes.txt", &body("first", "THIRD"));
        fx.pin(&["notes"]);
        let proposal = head(&project);
        project.switch_branch("main").unwrap();
        assert!(fx.read("notes.txt") == body("first", "third"));
        let current = body("FIRST", "third");
        fx.write("notes.txt", &current);
        fx.pin(&["notes"]);
        let main = head(&project);

        let issues = project.merge_branch("proposal").unwrap();
        let history = project.version_log("notes", None, false).unwrap();
        let result = &history[0].record;
        let mut parents = [main, proposal];
        parents.sort_unstable();
        assert_eq!(result.parents, parents);
        assert_eq!(result.ancestor, Some(base));
        if size == LIMIT {
            assert!(issues.is_empty(), "{issues:?}");
            assert_eq!(result.kind, RecordKind::Merge);
            assert!(result.conflicts.is_empty());
            assert!(fx.read("notes.txt") == body("FIRST", "THIRD"));
        } else {
            assert_eq!(result.kind, RecordKind::Conflict);
            assert_eq!(result.conflicts, ["subject"]);
            assert_eq!(issues.len(), 1, "{issues:?}");
            assert_eq!(issues[0].code, "conflict");
            assert_eq!(issues[0].id, "notes");
            assert!(fx.read("notes.txt") == current);
        }
    }
}

#[test]
fn version_history_reports_an_acquisition_locator_change_for_identical_content() {
    let fx = Fixture::new();
    let content = "verified source text\n";
    fx.write("source/v1", content);
    fx.write("source/v2", content);
    fx.write("source/latest", "v1\n");
    fx.write(
        "raw.txt.evid",
        &evid(
            r#"id = "raw"

[evidence]
by = "fetch"

[commands.fetch]
run = ["sh", "-c", 'cp "source/$(cat source/latest)" "$1"', "sh", "{output}"]

[commands.fetch.reproduce]
run = ["cp", "source/{locate.version}", "{output}"]
locate.version = ["cat", "source/latest"]
"#,
        ),
    );
    let acquire = || {
        let report = fx.update(|opts| {
            opts.targets.push("raw".into());
            opts.force = true;
        });
        assert_eq!(report.runs.len(), 1, "{report:?}");
        assert!(!report.has_failures(), "{report:?}");
        assert_eq!(fx.read("raw.txt"), content);
        let mut history = fx.project().version_log("raw", None, false).unwrap();
        history.remove(0)
    };
    let first = acquire();
    let previous = serde_json::to_value(&first.record).unwrap();
    assert_eq!(
        previous["adoption"]["acquisition"]["locator"]["version"],
        "v1"
    );
    fx.write("source/latest", "v2\n");
    let latest = acquire();
    assert_eq!(latest.record.parents, [first.version]);
    assert_eq!(latest.changes, ["acquisition"]);
    let current = serde_json::to_value(&latest.record).unwrap();
    assert_eq!(
        current["adoption"]["acquisition"]["locator"]["version"],
        "v2"
    );
    let diff = fx
        .project()
        .version_diff(&format!("raw@{}", first.version), Some("raw"))
        .unwrap();
    assert_eq!(diff.changes, ["acquisition"]);
    assert!(diff.definition.is_empty());
    assert_eq!(diff.subject, None);
}

#[test]
fn validate_reports_command_and_schema_problems() {
    let fx = Fixture::new();
    fx.pipeline();
    fx.write(
        "bad.json.evid",
        &evid(
            "id = \"bad\"\n[evidence]\nby = \"p\"\n[commands.p]\nrun = [\"cp\", \"{input.nope}\", \"{output}\"]\nnot_an_option = 1\n",
        ),
    );
    fx.write(
        "ghost.json.evid",
        &evid(
            "id = \"ghost\"\n[evidence]\nby = \"p\"\n[commands.p]\nrun = [\"no-such-program-xyz\", \"{output}\"]\n",
        ),
    );
    let p = fx.project();
    let diags = p.validate(&[]).unwrap();
    let codes: Vec<_> = diags.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"schema"), "unknown key: {codes:?}");
    assert!(codes.contains(&"program-not-found"), "{codes:?}");
    assert!(
        codes.contains(&"input-not-ready"),
        "never produced: {codes:?}"
    );
    std::fs::remove_file(fx.root.join("reports/triage.md")).unwrap();
    let codes: Vec<_> = fx
        .project()
        .validate(&[])
        .unwrap()
        .iter()
        .map(|d| d.code)
        .collect();
    assert!(
        codes.contains(&"missing-subject"),
        "an editable subject: {codes:?}"
    );

    fx.write(
        "bad.json.evid",
        &evid(
            "id = \"bad\"\n[evidence]\nby = \"p\"\n[commands.p]\nrun = [\"cp\", \"{input.nope}\", \"{output}\"]\n",
        ),
    );
    let p = fx.project();
    let diags = p.validate(&[]).unwrap();
    assert!(
        diags
            .iter()
            .any(|d| d.code == "placeholder" && d.message.contains("input.nope")),
        "{diags:?}"
    );
}

#[test]
fn validation_reports_a_missing_adopted_snapshot_and_the_broken_claim() {
    let fx = Fixture::new();
    let subject = "a recorded observation\n";
    fx.write("seed.txt", subject);
    let definition = evid(
        r#"id = "notes"
visibility = "public"

[[evidence]]
id = "fact"
at = { lines = "1" }
from = ["notes"]

[[evidence]]
by = "build"

[commands.build]
run = ["cp", "seed.txt", "{output}"]
"#,
    );
    fx.write("notes.txt.evid", &definition);
    let report = fx.update(|opts| opts.targets.push("notes".into()));
    assert_eq!(report.runs.len(), 1, "{report:?}");
    assert!(!report.has_failures(), "{report:?}");
    fx.pin(&["notes"]);
    let targets = ["notes".into()];
    assert!(fx.project().validate(&targets).unwrap().is_empty());

    let hash = evidence_ledger::objects::ObjectId::of(subject.as_bytes());
    let project = fx.project();
    let adopted = project.pair("notes").unwrap().file.state().content.unwrap();
    assert_eq!(adopted.snapshot, hash);
    fx.write(
        "notes.txt.evid",
        &definition.replace("lines = \"1\"", "lines = \"20\""),
    );
    let diagnostics = fx.project().validate(&targets).unwrap();
    let [claim] = diagnostics.as_slice() else {
        panic!("expected just the claim error: {diagnostics:?}");
    };
    assert_eq!(claim.code, "claim-broken");
    assert!(
        claim.message.contains("evidence `fact`: range"),
        "{claim:?}"
    );
    assert!(claim.message.contains("20"), "{claim:?}");

    std::fs::remove_file(plain_snapshot(&fx.root, subject.as_bytes())).unwrap();
    let diagnostics = fx.project().validate(&targets).unwrap();
    let codes: Vec<_> = diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code)
        .collect();
    assert_eq!(
        codes,
        ["snapshot-missing", "claim-broken"],
        "{diagnostics:?}"
    );
    let [snapshot, claim] = diagnostics.as_slice() else {
        panic!("expected the snapshot warning and the claim error");
    };
    assert_eq!(
        snapshot.message,
        format!(
            "adopted version {} is not in the object store",
            hash.short()
        )
    );
    assert!(!snapshot.is_error());
    assert!(claim.message.contains("evidence `fact`:"), "{claim:?}");
    assert!(claim.is_error());
    for diagnostic in diagnostics {
        assert_eq!(
            diagnostic.file.as_deref(),
            Some(Path::new("notes.txt.evid"))
        );
    }
    assert_eq!(fx.read("notes.txt"), subject);
}

#[test]
fn validation_resolves_relative_programs_and_defers_template_paths() {
    use std::os::unix::fs::PermissionsExt;

    let fx = Fixture::new();
    for (file, body) in [
        ("notes.txt", "#!/bin/sh\nprintf '%s\\n' 'field note'\n"),
        ("in-root", "#!/bin/sh\ngrep -q 'field note' \"$1\"\n"),
        ("tools/inspect", "#!/bin/sh\ngrep -q 'field note' \"$1\"\n"),
    ] {
        let path = fx.write(file, body);
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    fx.write("source.txt", "field note\n");
    let definition = |cwd, run| {
        evid(&format!(
            r"id = 'notes'

[evidence]
by = 'build'

[commands.build]
run = ['cp', 'source.txt', '{{output}}']

[commands.build.verify]
cwd = '{cwd}'
run = ['{run}', '{{subject}}']
"
        ))
    };
    let targets = ["notes".into()];
    for (cwd, run) in [
        ("tools", "./inspect"),
        ("{root}", "./in-root"),
        ("{root}", "{subject}"),
    ] {
        fx.write("notes.txt.evid", &definition(cwd, run));
        let diagnostics = fx.project().validate(&targets).unwrap();
        assert!(diagnostics.is_empty(), "{cwd}, {run}: {diagnostics:?}");
    }
    fx.write("notes.txt.evid", &definition(".", "./inspect"));
    let diagnostics = fx.project().validate(&targets).unwrap();
    let [missing] = diagnostics.as_slice() else {
        panic!("expected one missing program diagnostic: {diagnostics:?}");
    };
    assert_eq!(missing.code, "program-not-found");
    assert_eq!(missing.pointer.as_deref(), Some("/commands/build"));
    assert_eq!(missing.file.as_deref(), Some(Path::new("notes.txt.evid")));
    assert!(missing.message.contains("`./inspect`"));
    assert!(!missing.is_error());
}

#[test]
fn validation_filters_requested_pairs() {
    let fx = Fixture::new();
    fx.write("wrong.json", r#"{"ready":"pending"}"#);
    fx.write(
        "wrong.json.evid",
        &evid(
            r#"id = "wrong"

[evidence]
by = "build"

[commands.build]
run = ["true"]

[commands.build.verify]
run = ["./nonexistent-validator", "{output}"]
cwd = "./unavailable"
"#,
        ),
    );
    fx.write("other.json", "{}");
    fx.write(
        "other.json.evid",
        &evid(
            "id = \"other\"\n[evidence]\nby = \"p\"\n[commands.p]\nrun = [\"no-such-program-xyz\", \"{output}\"]\n",
        ),
    );
    let p = fx.project();
    let scoped = p.validate(&["wrong".into()]).unwrap();
    assert!(
        scoped.iter().any(|d| {
            d.code == "program-not-found"
                && d.pointer.as_deref() == Some("/commands/build")
                && d.message.contains("./nonexistent-validator")
                && !d.is_error()
        }),
        "{scoped:?}"
    );
    assert!(
        !scoped
            .iter()
            .any(|d| d.message.contains("no-such-program-xyz")),
        "{scoped:?}"
    );

    let all = p.validate(&[]).unwrap();
    assert!(
        all.iter()
            .any(|d| d.message.contains("no-such-program-xyz")),
        "{all:?}"
    );
}

#[test]
fn production_without_schema_refuses_malformed_json_without_replacing_the_snapshot() {
    let fx = Fixture::new();
    fx.write("source.txt", "{\"ready\":true}\n");
    fx.write(
        "output.json.evid",
        &evid(
            r#"id = "output"

[evidence]
by = "copy"

[commands.copy]
run = ["cp", "source.txt", "{output}"]
"#,
        ),
    );
    let first = fx.update(|_| {});
    assert!(!first.has_failures(), "{first:?}");
    let before = fx
        .project()
        .pair("output")
        .unwrap()
        .file
        .state()
        .content
        .unwrap();
    assert_eq!(fx.read("output.json"), "{\"ready\":true}\n");

    fx.write("source.txt", "{\"ready\":\n");
    let report = fx.update(|options| options.force = true);
    let [run] = report.runs.as_slice() else {
        panic!("{report:?}");
    };
    assert_eq!(run.status, Some(RunStatus::Failed), "{run:?}");
    assert!(
        run.message
            .as_deref()
            .unwrap()
            .starts_with("output is not well-formed: invalid JSON:"),
        "{run:?}"
    );
    assert_eq!(fx.read("output.json"), "{\"ready\":true}\n");
    let after = fx
        .project()
        .pair("output")
        .unwrap()
        .file
        .state()
        .content
        .unwrap();
    assert_eq!(after.snapshot, before.snapshot);
}

#[test]
fn concurrent_modification_is_refused() {
    let fx = Fixture::new();
    // Another `evidence` process holds the lock.
    let held = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(fx.root.join(".evidence/lock"))
        .unwrap();
    held.lock().unwrap();
    let err = fx
        .project()
        .update(&UpdateOptions {
            ..UpdateOptions::default()
        })
        .unwrap_err();
    assert!(matches!(err, evidence::Error::Locked(_)));
}

#[test]
fn production_timeout_keeps_the_previous_snapshot_and_stops_the_command() {
    let fx = Fixture::new();
    fx.write(".evidence/config.toml", "[execution]\ntimeout = '1h'\n");
    fx.write("upstream.txt", "approved output\n");
    let definition = evid(
        r#"id = "note"

[evidence]
by = "build"

[commands.build]
run = ["cp", "upstream.txt", "{output}"]
"#,
    );
    fx.write("note.txt.evid", &definition);
    let initial = fx.update(|_| {});
    assert!(!initial.has_failures(), "{initial:?}");
    let state = || fx.project().pair("note").unwrap().file.state();
    let previous = state().content.unwrap().snapshot;
    assert_eq!(fx.read("note.txt"), "approved output\n");

    fx.write(
        "note.txt.evid",
        &fx.read("note.txt.evid").replace(
            r#"run = ["cp", "upstream.txt", "{output}"]"#,
            r#"run = ["sh", "-c", 'sleep 3; printf "late output\n" > "$1"; touch "$2"', "sh", "{output}", "{root}/completed"]
timeout = "100ms""#,
        ),
    );
    let timed_out = fx.update(|opts| opts.force = true);
    assert_eq!(timed_out.runs[0].status, Some(RunStatus::Failed));
    assert_eq!(
        timed_out.runs[0].message.as_deref(),
        Some("`sh` did not finish within 100ms")
    );
    assert_eq!(fx.read("note.txt"), "approved output\n");
    assert_eq!(state().content.unwrap().snapshot, previous);
    assert!(!fx.root.join("completed").exists());
}

#[test]
fn production_passes_context_and_stdin_and_keeps_the_last_result_when_its_locator_fails() {
    use std::os::unix::fs::PermissionsExt;

    let fx = Fixture::new();
    fx.write("payload.txt", "actual input\n");
    let render = fx.write(
        "tools/render",
        r#"#!/bin/sh
set -eu
test "$1" = "$EVIDENCE_CONTEXT"
test "$2" = "$EVIDENCE_CACHE"
test "$(pwd -P)" = "$EVIDENCE_ROOT/tools"
read -r line
jq -r --arg directory "$RUN_DIRECTORY" --arg line "$line" \
    '[.id, .command, $directory, $line] | @tsv' "$1"
"#,
    );
    std::fs::set_permissions(render, std::fs::Permissions::from_mode(0o755)).unwrap();
    let definition = evid(
        r#"id = "report"

[evidence]
by = "render"

[commands.render]
run = ["./render", "{context}", "{cache}"]
cwd = "../tools"
stdin = "../payload.txt"
stdout = true
timeout = "30s"

[commands.render.env]
RUN_DIRECTORY = "{dir}"

[commands.render.reproduce]
locate.revision = ["cat", "../payload.txt"]
"#,
    );
    fx.write("reports/note.txt.evid", &definition);
    let first = fx.update(|_| {});
    assert!(!first.has_failures(), "{first:?}");
    let output = format!(
        "report\trender\t{}\tactual input\n",
        fx.root.join("reports").display()
    );
    assert_eq!(fx.read("reports/note.txt"), output);
    let state = || fx.project().pair("report").unwrap().file.state();
    let adopted = state().content.unwrap().snapshot;
    assert_eq!(state().runs["render"].locator["revision"], "actual input");

    fx.write("payload.txt", "replacement input\n");
    fx.write(
        "tools/invalid-locator.sh",
        &format!("printf '%s\\n' '{}尾部' >&2\nexit 7\n", "あ".repeat(668)),
    );
    fx.write(
        "reports/note.txt.evid",
        &fx.read("reports/note.txt.evid").replace(
            r#"locate.revision = ["cat", "../payload.txt"]"#,
            r#"locate.revision = ["sh", "invalid-locator.sh"]"#,
        ),
    );
    let failure = fx.update(|opts| opts.force = true);
    assert_eq!(failure.runs[0].status, Some(RunStatus::Failed));
    assert_eq!(
        failure.runs[0].message.as_deref().unwrap(),
        format!(
            "locator `revision`: `sh` exited with code 7: {}尾部",
            "あ".repeat(664)
        )
    );
    assert_eq!(fx.read("reports/note.txt"), output);
    assert_eq!(state().content.unwrap().snapshot, adopted);
    assert_eq!(state().runs["render"].locator["revision"], "actual input");
}

/// Evidence files can describe a subject elsewhere; outside the project it works with a warning
/// and is never deleted by `remove`.
#[test]
fn declared_subjects_live_elsewhere() {
    let fx = Fixture::new();
    fx.write("upstream.json", r#"[{"id":"CVE-1"}]"#);
    fx.write(
        "catalog/raw.evid",
        &evid(
            "id = \"raw\"\nsubject = \"../data/raw.json\"\n[evidence]\nby = \"fetch\"\n[commands.fetch]\nrun = [\"cp\", \"../upstream.json\", \"{output}\"]\n",
        ),
    );
    // A directory subject declared elsewhere: evidence files inside it are content.
    fx.write("vendor/repo/inner.json.evid", "garbage");
    fx.write(
        "catalog/repo.evid",
        &evid("id = \"repo\"\nsubject = \"../vendor/repo\"\n"),
    );
    let p = fx.project();
    assert!(p.problems().is_empty(), "{:?}", p.problems());
    assert_eq!(p.pairs().len(), 2);

    fx.update(|_| {});
    assert_eq!(fx.read("data/raw.json"), r#"[{"id":"CVE-1"}]"#);
    let p = fx.project();
    assert_eq!(
        p.find("data/raw.json").unwrap().id,
        "raw",
        "found by subject path"
    );
    assert_eq!(
        p.find("catalog/raw.evid").unwrap().id,
        "raw",
        "and by evidence file"
    );
    std::os::unix::fs::symlink(fx.root.join("catalog"), fx.root.join("catalog-link")).unwrap();
    for (target, expected) in [
        ("catalog", &["raw", "repo"][..]),
        ("catalog-link", &["raw", "repo"][..]),
        ("data", &["raw"][..]),
        ("vendor", &["repo"][..]),
        ("vendor/repo", &["repo"][..]),
        (".", &["raw", "repo"][..]),
    ] {
        let pairs = p.select(&[target.into()]).unwrap();
        let ids: Vec<_> = pairs.iter().map(|pair| pair.id.as_str()).collect();
        assert_eq!(ids, expected, "{target}");
    }
    let selected = p
        .select(&[
            "raw".into(),
            "catalog/raw.evid".into(),
            "data/raw.json".into(),
        ])
        .unwrap();
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].id, "raw");
    let nested = "vendor/repo/inner.json.evid";
    assert!(
        matches!(p.select(&[nested.into()]), Err(evidence::Error::NotFound(target)) if target == nested)
    );
    assert_eq!(p.status(p.pair("raw").unwrap()).health, Health::Ok);

    // Two evidence files cannot describe the same subject.
    fx.write(
        "other/raw-again.evid",
        &evid("id = \"again\"\nsubject = \"../data/raw.json\"\n"),
    );
    let codes: Vec<_> = fx.project().problems().iter().map(|d| d.code).collect();
    assert_eq!(codes, ["duplicate-subject"]);
    std::fs::remove_file(fx.root.join("other/raw-again.evid")).unwrap();

    // Outside the project: a warning, updates still work, remove keeps the subject.
    let elsewhere = tempfile::tempdir().unwrap();
    let outside = std::fs::canonicalize(elsewhere.path())
        .unwrap()
        .join("shared/copy.json");
    fx.write(
        "catalog/shared.evid",
        &evid(&format!(
            "id = \"shared\"\nsubject = \"{}\"\n[evidence]\nfrom = [\"raw\"]\nby = \"copy\"\n[commands.copy]\nrun = [\"cp\", \"{{input.raw}}\", \"{{output}}\"]\n",
            outside.display()
        )),
    );
    let p = fx.project();
    let warnings: Vec<_> = p
        .problems()
        .iter()
        .map(|d| (d.code, d.is_error()))
        .collect();
    assert_eq!(warnings, [("subject-outside-project", false)]);
    assert!(p.pair("shared").unwrap().outside_project);
    fx.update(|_| {});
    assert_eq!(
        std::fs::read_to_string(&outside).unwrap(),
        r#"[{"id":"CVE-1"}]"#
    );
    let removed = fx.project().remove("shared", false, false).unwrap();
    assert_eq!(removed.files, ["catalog/shared.evid"]);
    assert_eq!(
        removed.kept_outside.as_deref(),
        Some(outside.display().to_string().as_str())
    );
    assert!(outside.exists(), "never deleted outside the project");
    let versions = fx.project().version_log("shared", None, false).unwrap();
    assert!(versions[0].record.deleted);
    assert_eq!(versions[0].record.parents, [versions[1].version]);
}

#[test]
fn public_storage_follows_cycles_and_shared_dependencies() {
    let fx = Fixture::new();
    let document = |id: &str, protection: &str, sources: &[&str]| {
        fx.write(&format!("{id}.txt"), "Statement.\n");
        fx.write(
            &format!("{id}.txt.evid"),
            &evid(&format!(
                "id = {id:?}\n{protection}\n[[evidence]]\nid = 'fact'\nfrom = {sources:?}\n"
            )),
        );
    };
    document("a", "visibility = \"public\"", &["b"]);
    document("b", "visibility = \"public\"", &["a"]);
    let project = fx.project();
    assert_eq!(
        project.public_subjects(),
        std::collections::HashSet::from(["a", "b"])
    );

    for level in 0..16 {
        let parents = if level == 0 {
            ["b".into(), "a".into()]
        } else {
            [
                format!("left-{}", level - 1),
                format!("right-{}", level - 1),
            ]
        };
        for side in ["left", "right"] {
            document(
                &format!("{side}-{level}"),
                "visibility = \"public\"",
                &[&parents[0], &parents[1]],
            );
        }
    }
    assert_eq!(fx.project().public_subjects().len(), 34);
    document("b", "visibility = \"confidential\"", &["a"]);
    assert!(fx.project().public_subjects().is_empty());
}

#[cfg(feature = "yaml")]
#[test]
fn structured_selectors_track_current_values_and_preserve_fixed_citations() {
    let fx = Fixture::new();
    let original = "先頭: source\nlimits: {max: 7, min: 2}\nother: original\n";
    fx.write("sources/policy.yaml", original);
    fx.write(
        "sources.evid",
        &evid("id = 'sources'\nsubject = 'sources'\n"),
    );
    fx.write("report.tsv", "id\tpoint\tother\n1\t7\tkeep\n");
    let claim = r#"
[[evidence]]
id = "limit"
at = { tsv = "cell=2,2" }
from = [{ ref = "sources", path = "policy.yaml", at = { yaml = "/limits" } }]
"#;
    fx.write("report.tsv.evid", &evid(&format!("id = 'report'\n{claim}")));
    fx.write(
        "copy.yaml.evid",
        &evid(
            r#"id = "copy"

[evidence]
from = [{ ref = "sources", path = "policy.yaml", at = { yaml = "/limits" } }]
by = "copy"

[commands.copy]
run = ["cp", "{input.sources}", "{output}"]
"#,
        ),
    );

    assert_eq!(fx.update(|_| {}).runs[0].status, Some(RunStatus::Changed));
    assert_eq!(fx.read("copy.yaml"), original);
    let revision =
        fx.project().pair("copy").unwrap().file.state().runs["copy"].inputs["sources"].snapshot;
    fx.write("fixed.tsv", "id\tpoint\n1\t7\n");
    fx.write(
        "fixed.tsv.evid",
        &evid(&format!(
            "id = 'fixed'\n{}",
            claim.replace(
                "path = \"policy.yaml\"",
                &format!("path = \"policy.yaml\", revision = \"{revision}\"")
            ),
        )),
    );
    fx.pin(&["report", "fixed"]);
    let claim_status = |id| {
        let project = fx.project();
        project.status(project.pair(id).unwrap()).claims.remove(0)
    };
    assert_eq!(claim_status("report").lines, Some((2, 2)));
    assert_eq!(claim_status("report").health, ClaimHealth::Matched);

    fx.write(
        "sources/policy.yaml",
        "other: changed\nlimits:\n  min: 2\n  max: 7\n",
    );
    fx.write("report.tsv", "id\tpoint\tother\n1\t\"7\"\tchanged\n");
    assert_eq!(claim_status("report").health, ClaimHealth::Matched);
    assert!(fx.update(|_| {}).runs.is_empty());
    assert_eq!(fx.read("copy.yaml"), original);

    let changed = "limits: {max: 8, min: 2}\n";
    fx.write("sources/policy.yaml", changed);
    assert_eq!(claim_status("report").health, ClaimHealth::Stale);
    assert_eq!(fx.update(|_| {}).runs[0].status, Some(RunStatus::Changed));
    assert_eq!(fx.read("copy.yaml"), changed);

    fx.write("sources/policy.yaml", "renamed: {max: 8, min: 2}\n");
    assert_eq!(claim_status("report").health, ClaimHealth::Broken);
    assert_eq!(claim_status("fixed").health, ClaimHealth::Matched);
}

#[test]
fn status_reads_fresh_citations_on_each_inspection() {
    let fx = Fixture::new();
    fx.write("source.txt", "old\n");
    fx.write("source.txt.evid", &evid("id = 'source'\n"));
    for id in ["first", "second"] {
        fx.write(&format!("{id}.txt"), "report\n");
        fx.write(
            &format!("{id}.txt.evid"),
            &evid(&format!(
                "id = '{id}'\n[[evidence]]\nid = 'statement'\nfrom = ['source']\n"
            )),
        );
    }
    let mut project = fx.project();
    assert!(
        project
            .pin(&PinOptions {
                targets: vec!["first".into(), "second".into()],
                ..PinOptions::default()
            })
            .unwrap()
            .recorded
    );
    let before = project.statuses();
    assert_eq!(before[0].claims[0].health, ClaimHealth::Matched);
    assert_eq!(before[1].claims[0].health, ClaimHealth::Matched);

    fx.write("source.txt", "new\n");
    let after = project.statuses();
    assert_ne!(before[2].snapshot, after[2].snapshot);
    for report in &after[..2] {
        assert_eq!(report.claims[0].health, ClaimHealth::Stale);
        assert_eq!(report.claims[0].references[0].snapshot, after[2].snapshot);
    }
}

#[test]
fn inspection_retains_large_files_and_directory_entries_after_replacement() {
    let fx = Fixture::new();
    let large = "x".repeat(evidence_ledger::objects::CHUNK_SIZE + 1);
    fx.write("large.evid", &evid("id = \"large\"\n"));
    fx.write("large", &large);
    fx.write("tree.evid", &evid("id = \"tree\"\n"));
    fx.write("tree/sub/entry", "original");
    let project = fx.project();
    let inspection = project.inspect();
    let large_subject = inspection
        .subject("large", evidence::format::RefVersion::Current)
        .unwrap();
    let tree = inspection
        .subject("tree", evidence::format::RefVersion::Current)
        .unwrap();
    fx.write("large", "replacement");
    std::fs::remove_dir_all(fx.root.join("tree")).unwrap();
    fx.write("tree", "now a file");
    assert_eq!(large_subject.text(None).unwrap(), large);
    assert_eq!(tree.files().unwrap(), [Some("sub/entry".into())]);
    assert_eq!(tree.text(Some("sub/entry")).unwrap(), "original");
}

#[test]
fn an_upstream_edit_invalidates_a_later_command_in_the_same_update() {
    let fx = Fixture::new();
    let downstream = evid(
        "id = \"b\"\n[evidence]\nfrom = [\"a\"]\nby = \"build\"\n[commands.build]\nrun = [\"printf\", \"OLD\"]\nstdout = true\n",
    );
    fx.write("b.evid", &downstream);
    fx.write("replacement", &downstream.replace("OLD", "NEW"));
    fx.write(
        "a.evid",
        &evid(
            "id = \"a\"\n[evidence]\nby = \"build\"\n[commands.build]\nrun = [\"sh\", \"-c\", 'cp replacement b.evid && printf a']\nstdout = true\n",
        ),
    );
    let report = fx.update(|_| {});
    assert!(
        report
            .runs
            .iter()
            .any(|r| r.id == "b" && r.status == Some(RunStatus::Failed)),
        "{report:?}"
    );
    assert!(!fx.root.join("b").exists());
}

#[test]
fn a_restored_result_and_a_comparison_of_two_executions_have_distinct_observations() {
    use evidence::format::SubjectObservation::{
        Executed, RerunDiffered, RerunMatched, RestoredPlain,
    };
    let fx = Fixture::new();
    fx.write(
        "value.txt.evid",
        &evid(
            "id = 'value'\nvisibility = 'public'\n[evidence]\nby = 'read'\n[commands.read]\nrun = ['cat', 'source.txt']\nstdout = true\n",
        ),
    );
    fx.write("source.txt", "one");
    let observation = || {
        let project = fx.project();
        project.status(project.find("value").unwrap()).observation
    };
    assert!(!fx.update(|_| {}).has_failures());
    assert_eq!(observation(), Some(Executed));
    assert!(!fx.update(|opts| opts.force = true).has_failures());
    assert_eq!(observation(), Some(RerunMatched));
    fx.write("source.txt", "two");
    assert!(!fx.update(|opts| opts.force = true).has_failures());
    assert_eq!(observation(), Some(RerunDiffered));
    std::fs::remove_file(fx.root.join("value.txt")).unwrap();
    assert!(!fx.update(|_| {}).has_failures());
    assert_eq!(observation(), Some(RestoredPlain));
}
