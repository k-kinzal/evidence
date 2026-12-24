//! Core scenarios covering freshness, execution and reproduction.
//! Run `cargo test -p evidence --test core_regressions` from the workspace root.
#![cfg(test)]
#![cfg(unix)]

mod support;

use std::fs;

use evidence::{ClaimState, Currency, RunStatus, SyncOptions, UpdateOptions};
use support::Repo;

impl Repo {
    fn claim_state(&self, id: &str) -> ClaimState {
        let project = self.open();
        let status = project.status(project.get(id).unwrap());
        assert_eq!(status.claims.len(), 1);
        status.claims[0].state
    }
}

#[test]
fn a_rebound_path_does_not_hide_a_change_to_cited_content() {
    let repo = Repo::new();
    repo.write("source.txt", "old\n");
    repo.define("source.txt", "original", "");
    repo.write("note.md", "Based on old.\n");
    repo.define(
        "note.md",
        "note",
        r#"
[[evidence]]
id = "fact"
from = "./source.txt"
"#,
    );
    repo.pin("note");
    assert_eq!(repo.claim_state("note"), ClaimState::Matched);
    repo.write("source.txt", "new\n");
    assert_eq!(repo.claim_state("note"), ClaimState::Stale);
    repo.define("source.txt", "replacement", "");
    let project = repo.open();
    assert!(project.problems().is_empty(), "{:?}", project.problems());
    assert!(project.get("replacement").is_some());
    assert_eq!(repo.claim_state("note"), ClaimState::Stale);
    assert!(!repo.update().has_failures());
    assert_eq!(repo.claim_state("note"), ClaimState::Stale);
    repo.pin("note");
    assert_eq!(repo.claim_state("note"), ClaimState::Matched);
}

#[test]
fn reproduction_after_revert_uses_the_adopted_method() {
    let repo = Repo::new();
    let produce = |text: &str| {
        repo.define(
            "out.txt",
            "out",
            &format!(
                r#"
[evidence]
by = "make"
[commands.make]
run = ["printf", "{text}"]
stdout = true
"#
            ),
        );
        assert!(!repo.update().has_failures());
        assert_eq!(repo.read("out.txt"), text);
        let report = repo.open().reproduce(&["out".into()]).unwrap();
        assert!(report.all_reproduced(), "{report:?}");
    };
    produce("A");
    let initial = repo.open().version_log("out", None, false).unwrap()[0]
        .version
        .to_string();
    let initial_definition = repo.read("out.txt.evid");
    produce("B");
    repo.open().revert_version("out", Some(&initial)).unwrap();
    assert_eq!(repo.read("out.txt"), "A");
    assert_eq!(repo.read("out.txt.evid"), initial_definition);
    let project = repo.open();
    assert_eq!(
        project.status(project.get("out").unwrap()).currency,
        Currency::Ok
    );
    let report = project.reproduce(&["out".into()]).unwrap();
    assert!(report.all_reproduced(), "{report:?}");
}

#[test]
fn a_new_schema_is_never_credited_for_validation_under_the_old_schema() {
    let repo = Repo::new();
    repo.write("contract.json", r#"{"type":"integer"}"#);
    repo.write("next.json", r#"{"type":"string"}"#);
    // Deterministically edit the contract after preparation and before validation.
    repo.define(
        "out.json",
        "out",
        r#"
schema = "./contract.json"
[evidence]
by = "make"
[commands.make]
run = ["sh", "-c", "cp next.json contract.json && printf 2"]
stdout = true
"#,
    );
    let report = repo.update();
    assert_eq!(repo.read("contract.json"), r#"{"type":"string"}"#);
    assert_eq!(report.runs.len(), 1);
    if report.runs[0].status == Some(RunStatus::Failed) {
        assert!(!repo.0.path().join("out.json").exists());
    } else {
        // If the captured contract was used, the new contract must invalidate the run.
        let project = repo.open();
        let status = project.status(project.get("out").unwrap());
        assert!(
            status.commands[0]
                .reasons
                .iter()
                .any(|r| r.code == "command-changed"),
            "the adopted fingerprint incorrectly matches the new contract: {status:?}"
        );
        assert!(repo.update().has_failures());
    }
}

#[test]
fn an_unselected_change_in_a_generated_input_does_not_trigger_a_run() {
    let repo = Repo::new();
    repo.define("source.txt", "source", "");
    repo.write("source.txt", "header\n1\n");
    repo.define(
        "copy.txt",
        "copy",
        r#"
[evidence]
by = "copy"
from = "source"
[commands.copy]
run = ["cp", "{input}", "{output}"]
"#,
    );
    repo.define(
        "header.txt",
        "header",
        r#"
[evidence]
by = "select"
from = "./copy.txt#lines:1"
[commands.select]
run = ["head", "-n", "1", "{input}"]
stdout = true
"#,
    );
    let initial = repo.update();
    assert!(!initial.needs_attention(), "{initial:?}");
    assert_eq!(repo.read("header.txt"), "header\n");
    repo.write("source.txt", "header\n2\n");
    let report = repo.update();
    assert!(!report.needs_attention(), "{report:?}");
    let ids: Vec<_> = report.runs.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["copy"]);
    repo.write("source.txt", "changed\n2\n");
    let report = repo.update();
    assert!(!report.needs_attention(), "{report:?}");
    assert_eq!(repo.read("header.txt"), "changed\n");
}

#[test]
fn a_file_and_a_directory_are_different_reproduction_results() {
    let repo = Repo::new();
    // The canonical representation of an empty directory is also legal file content.
    repo.write("listing.txt", "cas-fs-tree 1\n");
    repo.define("out", "out", r#"
[evidence]
by = "make"
[commands.make]
run = ["sh", "-c", 'if test -e use-file; then cp listing.txt "$1"; else mkdir "$1"; fi', "make", "{output}"]
"#);
    let initial = repo.update();
    assert!(!initial.needs_attention(), "{initial:?}");
    assert!(repo.0.path().join("out").is_dir());
    let project = repo.open();
    let targets = ["out".to_owned()];
    assert!(project.reproduce(&targets).unwrap().all_reproduced());
    repo.write("use-file", "");
    let report = repo.open().reproduce(&targets).unwrap();
    assert!(report.has_mismatches(), "{report:?}");
}

#[test]
fn a_current_self_input_is_a_cycle_and_stops_execution() {
    let repo = Repo::new();
    repo.define(
        "loop.txt",
        "loop",
        r#"
[evidence]
from = "./loop.txt"
by = "copy"
[commands.copy]
run = ["cp", "{input}", "{output}"]
"#,
    );
    repo.define(
        "independent.txt",
        "independent",
        r#"
[evidence]
by = "make"
[commands.make]
run = ["printf", "independent"]
stdout = true
"#,
    );
    let mut project = repo.open();
    assert!(project.problems().iter().any(|p| p.code == "self-input"));
    let result = project.update_with_sync(
        &UpdateOptions::default(),
        &SyncOptions {
            offline: true,
            ..SyncOptions::default()
        },
    );
    assert!(
        !repo.0.path().join("independent.txt").exists(),
        "{result:?}"
    );
    assert!(
        matches!(result, Err(evidence::Error::Cycle(_))),
        "{result:?}"
    );
}

#[test]
fn reproduction_uses_the_recorded_input_id_after_the_path_is_rebound() {
    let repo = Repo::new();
    repo.write("source.txt", "same bytes\n");
    repo.define("source.txt", "original", "");
    repo.define(
        "seen.txt",
        "seen",
        r#"
[evidence]
by = "make"
from = "./source.txt"
[commands.make]
run = ["jq", "-r", ".inputs[0].id", "{context}"]
stdout = true
"#,
    );
    let initial = repo.update();
    assert!(!initial.needs_attention(), "{initial:?}");
    assert_eq!(repo.read("seen.txt"), "original\n");
    let targets = ["seen".to_owned()];
    assert!(repo.open().reproduce(&targets).unwrap().all_reproduced());
    repo.define("source.txt", "replacement", "");
    let project = repo.open();
    assert_eq!(
        project.status(project.get("seen").unwrap()).currency,
        Currency::Stale
    );
    let report = project.reproduce(&targets).unwrap();
    assert!(report.all_reproduced(), "{report:?}");
}

#[test]
fn a_change_of_input_kind_invalidates_both_claims_and_commands() {
    let repo = Repo::new();
    let source = repo.0.path().join("source");
    fs::create_dir(&source).unwrap();
    repo.define("source", "source", "");
    repo.write("note.md", "Source is a directory.\n");
    repo.define(
        "note.md",
        "note",
        r#"
[[evidence]]
id = "kind"
from = "./source"
"#,
    );
    repo.define(
        "kind.txt",
        "consumer",
        r#"
[evidence]
by = "inspect"
from = "./source"
[commands.inspect]
run = ["sh", "-c", 'if test -d "$1"; then printf dir; else printf file; fi', "inspect", "{input}"]
stdout = true
"#,
    );
    assert!(!repo.update().has_failures());
    repo.pin("note");
    let states = || {
        let project = repo.open();
        let consumer = project.status(project.get("consumer").unwrap());
        (repo.claim_state("note"), consumer.currency)
    };
    assert_eq!(states(), (ClaimState::Matched, Currency::Ok));
    assert_eq!(repo.read("kind.txt"), "dir");
    fs::remove_dir(&source).unwrap();
    repo.write("source", "cas-fs-tree 1\n");
    assert_eq!(states(), (ClaimState::Stale, Currency::Stale));
    assert!(!repo.update().has_failures());
    assert_eq!(repo.read("kind.txt"), "file");
    assert_eq!(states(), (ClaimState::Stale, Currency::Ok));
}

#[test]
fn changing_only_the_kind_on_disk_is_a_manual_modification() {
    let repo = Repo::new();
    repo.define(
        "out",
        "out",
        r#"
[evidence]
by = "mkdir"
[commands.mkdir]
run = ["mkdir", "{output}"]
"#,
    );
    let currency = || {
        let project = repo.open();
        project.status(project.get("out").unwrap()).currency
    };
    assert!(!repo.update().has_failures());
    assert_eq!(currency(), Currency::Ok);
    let path = repo.0.path().join("out");
    fs::remove_dir(&path).unwrap();
    repo.write("out", "cas-fs-tree 1\n");
    assert_eq!(currency(), Currency::Modified);
    assert!(!repo.update().has_failures());
    assert!(path.is_dir());
    assert_eq!(currency(), Currency::Ok);
}

#[test]
fn reverting_to_a_method_without_reacquisition_must_not_report_success() {
    let repo = Repo::new();
    let targets = ["out".to_owned()];
    let produce = |lifecycle: &str| {
        repo.define(
            "out.txt",
            "out",
            &format!(
                r#"
[evidence]
by = "make"
[commands.make]
run = ["printf", "A"]
stdout = true
{lifecycle}
"#
            ),
        );
        assert!(!repo.update().has_failures());
        assert_eq!(repo.read("out.txt"), "A");
    };
    let assert_unavailable = || {
        let report = repo.open().reproduce(&targets).unwrap();
        assert!(
            matches!(
                report.results[0].status,
                evidence::Reproducibility::NonReproducible { .. }
            ),
            "{report:?}"
        );
    };
    let acquisition = "[commands.make.reproduce]\nlocate = {}";
    produce(acquisition);
    assert_unavailable();
    let initial = repo.open().version_log("out", None, false).unwrap()[0]
        .version
        .to_string();
    let definition = repo.read("out.txt.evid");
    produce("");
    assert!(repo.open().reproduce(&targets).unwrap().all_reproduced());
    repo.open().revert_version("out", Some(&initial)).unwrap();
    assert_eq!(repo.read("out.txt.evid"), definition);
    assert_eq!(repo.read("out.txt"), "A");
    assert_unavailable();
}

// span:history
fn public_checkout(repo: &Repo, files: &[&str]) -> Repo {
    let checkout = Repo::new();
    for file in files {
        checkout.write(file, &repo.read(file));
    }
    for dir in [
        "distributed/records",
        "distributed/heads",
        "distributed/branches",
        "objects/public",
    ] {
        let path = repo.0.path().join(".evidence").join(dir);
        if path.exists() {
            let to = checkout.0.path().join(".evidence").join(dir);
            fs::create_dir_all(&to).unwrap();
            assert!(
                std::process::Command::new("cp")
                    .arg("-R")
                    .arg(path.join("."))
                    .arg(to)
                    .status()
                    .unwrap()
                    .success()
            );
        }
    }
    checkout
}

#[test]
fn a_pin_carries_the_adopted_execution_even_when_the_new_definition_drops_its_input() {
    let repo = Repo::new();
    repo.write("source", "first");
    repo.define("source", "source", "visibility = \"public\"");
    repo.write("basis", "claim");
    repo.define("basis", "basis", "visibility = \"public\"");
    repo.pin("source");
    repo.pin("basis");
    repo.define(
        "out",
        "out",
        r#"visibility = "public"
[evidence]
by = "make"
from = "source"
[commands.make]
run = ["cat", "{input}"]
stdout = true"#,
    );
    assert!(!repo.update().has_failures());
    let old = repo.open().get("out").unwrap().state().runs["make"]
        .execution
        .clone()
        .unwrap();
    repo.define(
        "out",
        "out",
        r#"visibility = "public"
[[evidence]]
by = "renamed"
[[evidence]]
id = "fact"
from = "basis"
[commands.renamed]
run = ["printf", "second"]
stdout = true"#,
    );
    let project = repo.open();
    assert!(project.problems().is_empty(), "{:?}", project.problems());
    let out = project.get("out").unwrap();
    assert!(out.state().content.is_some(), "{:?}", out.state());
    repo.pin("out");
    assert_eq!(repo.read("out"), "first");
    let check = |repo: &Repo| {
        let p = repo.open();
        let last = &p.version_log("out", None, false).unwrap()[0].record;
        assert_eq!(last.kind, evidence::RecordKind::Pin);
        assert!(last.dependencies.contains("source") && last.dependencies.contains("basis"));
        assert_ne!(Some(old.definition), last.definition_revision());
        let report = p.reproduce(&["out".into()]).unwrap();
        assert!(report.all_reproduced(), "{report:?}");
        assert_eq!(report.results[0].command.as_deref(), Some("make"));
    };
    check(&repo);
    let fresh = public_checkout(&repo, &["source.evid", "basis.evid", "out.evid"]);
    let report = fresh.update();
    assert!(
        !report.has_failures() && report.runs.is_empty(),
        "{report:?}"
    );
    assert_eq!(fresh.read("out"), "first");
    assert!(
        fresh
            .open()
            .get("out")
            .unwrap()
            .state()
            .content
            .unwrap()
            .run
            .is_none()
    );
    check(&fresh);
}

#[test]
fn the_prior_subject_and_prior_input_are_available_in_disposable_storage() {
    let repo = Repo::new();
    repo.write("data", "a");
    repo.define("data", "data", "visibility = \"public\"");
    repo.pin("data");
    repo.define(
        "out",
        "out",
        r#"visibility = "public"
[evidence]
by = "make"
from = "data"
[commands.make]
run = ["sh", "-c", 'if test -f "$1"; then cat "$1"; fi; cat "$2"', "make", "{subject}", "{input}"]
stdout = true"#,
    );
    assert!(!repo.update().has_failures());
    repo.write("data", "b");
    repo.pin("data");
    assert!(!repo.update().has_failures());
    let saved = repo.open().version_log("out", None, false).unwrap()[0].version;
    assert_eq!(repo.read("out"), "ab");
    repo.write("data", "c");
    repo.pin("data");
    assert!(!repo.update().has_failures());
    assert_eq!(repo.read("out"), "abc");
    repo.open()
        .revert_version("out", Some(&saved.to_string()))
        .unwrap();
    let restored = public_checkout(&repo, &["data.evid", "out.evid"]);
    let report = restored.update();
    assert!(
        !report.has_failures() && report.runs.is_empty(),
        "{report:?}"
    );
    assert_eq!(restored.read("data"), "c");
    assert_eq!(restored.read("out"), "ab");
    let p = restored.open();
    let before = p.get("out").unwrap().state();
    let report = p.reproduce(&["out".into()]).unwrap();
    assert!(report.all_reproduced(), "{report:?}");
    assert_eq!(restored.open().get("out").unwrap().state(), before);
    assert_eq!(restored.read("out"), "ab");
}

#[test]
fn reverting_to_a_run_on_another_branch_does_not_use_the_displaced_method() {
    let repo = Repo::new();
    let produce = |value| {
        repo.define("out", "out", &format!("visibility = \"public\"\n[evidence]\nby = \"make\"\n[commands.make]\nrun = [\"printf\", \"{value}\"]\nstdout = true"));
        assert!(!repo.update().has_failures());
        repo.open().version_log("out", None, false).unwrap()[0].version
    };
    produce("one");
    repo.open().change_branch("alternative", false).unwrap();
    repo.open().switch_branch("alternative").unwrap();
    let saved = produce("two");
    repo.open().switch_branch("main").unwrap();
    let displaced = produce("three");
    repo.open()
        .revert_version("out", Some(&saved.to_string()))
        .unwrap();
    assert_eq!(repo.read("out"), "two");
    let p = repo.open();
    let log = p.version_log("out", None, false).unwrap();
    assert_eq!(log[0].record.parents, [displaced]);
    let report = p.reproduce(&["out".into()]).unwrap();
    assert!(report.all_reproduced(), "{report:?}");
}
// /span:history

// span:typed
#[test]
fn verify_cannot_swap_a_file_for_a_tree_of_the_same_digest() {
    let repo = Repo::new();
    repo.write("listing", "cas-fs-tree 1\n");
    repo.define(
        "out",
        "out",
        r#"[evidence]
by = "make"
[commands.make]
run = ["cp", "listing", "{output}"]
[commands.make.verify]
run = ["sh", "-c", 'rm "$1" && mkdir "$1"', "verify", "{output}"]"#,
    );
    let report = repo.update();
    assert_eq!(report.runs[0].status, Some(RunStatus::Failed), "{report:?}");
    assert!(!repo.0.path().join("out").exists());
    assert!(repo.open().get("out").unwrap().state().content.is_none());
}

#[test]
fn a_file_selection_cannot_be_satisfied_by_a_subdirectory() {
    let repo = Repo::new();
    fs::create_dir(repo.0.path().join("root")).unwrap();
    repo.write("root/item", "cas-fs-tree 1\n");
    repo.define("root", "root", "");
    repo.write("note", "about item");
    repo.define(
        "note",
        "note",
        r#"[evidence]
from = "root:item""#,
    );
    repo.pin("note");
    assert_eq!(repo.claim_state("note"), ClaimState::Matched);
    let item = repo.0.path().join("root/item");
    fs::remove_file(&item).unwrap();
    fs::create_dir(item).unwrap();
    assert_eq!(repo.claim_state("note"), ClaimState::Broken);
    let report = repo
        .open()
        .pin_with_sync(
            &evidence::PinOptions {
                targets: vec!["note".into()],
                ..Default::default()
            },
            true,
        )
        .unwrap();
    assert!(report.has_failures() && !report.recorded, "{report:?}");
}
// /span:typed

// span:typed-history
#[test]
fn a_kind_change_with_an_equal_digest_is_a_local_edit_when_switching_branches() {
    let repo = Repo::new();
    repo.define("source", "source", "visibility = \"public\"");
    repo.write("source", "original\n");
    repo.pin("source");
    repo.open().change_branch("topic", false).unwrap();
    repo.open().switch_branch("topic").unwrap();
    repo.write("source", "cas-fs-tree 1\n");
    repo.pin("source");
    let path = repo.0.path().join("source");
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    let switched = repo.open().switch_branch("main");
    assert!(
        matches!(switched, Err(evidence::Error::Conflict(_))),
        "{switched:?}"
    );
    assert!(path.is_dir());
    fs::remove_dir(&path).unwrap();
    repo.write("source", "cas-fs-tree 1\n");
    repo.open().switch_branch("main").unwrap();
    assert_eq!(repo.read("source"), "original\n");
}

#[test]
fn an_ambiguous_fixed_digest_never_takes_its_kind_from_the_current_target() {
    let repo = Repo::new();
    let produce = |method: &str| {
        repo.define(
            "source",
            "source",
            &format!(
                r#"visibility = "public"
[evidence]
by = "make"
[commands.make]
run = [{method}, "{{output}}"]"#
            ),
        );
        let report = repo.update();
        assert!(!report.has_failures(), "{report:?}");
    };
    repo.write("blob", "cas-fs-tree 1\n");
    produce(r#""cp", "blob""#);
    let snapshot = evidence_ledger::objects::ObjectId::of(b"cas-fs-tree 1\n");
    repo.write("note", "cites a file\n");
    repo.define(
        "note",
        "note",
        &format!(
            r#"[[evidence]]
from = [{{ref = "source", revision = "{snapshot}"}}]"#
        ),
    );
    repo.pin("note");
    assert_eq!(repo.claim_state("note"), ClaimState::Matched);
    produce(r#""mkdir""#);
    assert_eq!(repo.claim_state("note"), ClaimState::Broken);
}
// /span:typed-history

// span:local-execution
#[test]
fn a_local_revert_preserves_the_exact_observation_across_reopening_and_readoption() {
    let repo = Repo::new();
    let generate = |v: &str| {
        repo.define(
            "out",
            "out",
            &format!(
                r#"visibility = "local"
[evidence]
by = "fetch"
[commands.fetch]
run = ["printf", "{v}"]
stdout = true"#
            ),
        );
        let report = repo.update();
        assert!(!report.has_failures(), "{report:?}");
        repo.open().version_log("out", None, false).unwrap()[0].version
    };
    let first = generate("first");
    let state = || repo.open().get("out").unwrap().state();
    let expected = state().runs["fetch"].clone();
    let check = |version: evidence_ledger::objects::ObjectId| {
        repo.open()
            .revert_version("out", Some(&version.to_string()))
            .unwrap();
        assert_eq!(repo.read("out"), "first");
        assert_eq!(state().runs.get("fetch"), Some(&expected));
        let report = repo.open().reproduce(&["out".into()]).unwrap();
        assert!(report.all_reproduced(), "{report:?}");
        repo.open().version_log("out", None, false).unwrap()[0].version
    };
    generate("second");
    let reverted = check(first);
    generate("third");
    check(reverted);
}

#[test]
fn a_reverted_acquisition_uses_the_locator_from_the_selected_execution() {
    let repo = Repo::new();
    let fetch = |v: &str| {
        repo.write(v, v);
        repo.define(
            "out",
            "out",
            &format!(
                r#"visibility = "public"
[evidence]
by = "fetch"
[commands.fetch]
run = ["cp", "{v}", "{{output}}"]
[commands.fetch.reproduce]
locate = {{ src = "{v}" }}
run = ["cp", "{{locate.src}}", "{{output}}"]"#
            ),
        );
        let report = repo.update();
        assert!(!report.has_failures(), "{report:?}");
        repo.open().version_log("out", None, false).unwrap()[0].version
    };
    let first = fetch("upstream-v1");
    fetch("upstream-v2");
    repo.open()
        .revert_version("out", Some(&first.to_string()))
        .unwrap();
    assert_eq!(repo.read("out"), "upstream-v1");
    let verdict = || repo.open().reproduce(&["out".into()]).unwrap();
    let report = verdict();
    assert!(report.all_reproduced(), "{report:?}");
    repo.write("upstream-v1", "changed");
    assert!(matches!(
        verdict().results[0].status,
        evidence::Reproducibility::Mismatch { .. }
    ));
    assert_eq!(repo.read("out"), "upstream-v1");
}

#[test]
fn restoring_a_local_execution_recovers_the_judgment_of_that_version() {
    let repo = Repo::new();
    repo.write("source", "support");
    repo.define("source", "source", "visibility = \"local\"");
    let publish = |text: &str| {
        repo.define(
            "out",
            "out",
            &format!(
                r#"visibility = "local"
[[evidence]]
by = "write"
[[evidence]]
id = "checked"
from = "source"
[commands.write]
run = ["printf", "{text}"]
stdout = true"#
            ),
        );
        assert!(!repo.update().has_failures());
        repo.pin("out");
        assert_eq!(repo.claim_state("out"), ClaimState::Matched);
        let p = repo.open();
        let version = p.version_log("out", None, false).unwrap()[0].version;
        let state = p.get("out").unwrap().state();
        (version, state.pins["checked"].clone())
    };
    let (first, original) = publish("first");
    repo.write("source", "replacement");
    let (_, newer) = publish("second");
    assert_ne!(original.content, newer.content);
    repo.open().prune_store(false).unwrap();
    repo.open()
        .revert_version("out", Some(&first.to_string()))
        .unwrap();
    assert_eq!(repo.read("out"), "first");
    let p = repo.open();
    let knowledge = p.get("out").unwrap();
    let status = p.status(knowledge);
    assert_eq!(status.claims[0].state, ClaimState::Stale);
    assert_eq!(knowledge.state().pins["checked"], original);
    let reader = p.inspect();
    let views = reader.citations(&status.claims[0], false);
    let confirmed = views[0].confirmed.as_ref().unwrap();
    assert_eq!(confirmed.as_deref(), Some("support"));
    repo.write("source", "support");
    assert_eq!(repo.claim_state("out"), ClaimState::Matched);
}
// /span:local-execution

#[test]
fn a_public_run_shares_its_lineage_and_its_marks_narrow_after_checkout() {
    let repo = Repo::new();
    repo.write("source", "guess\nfact\n");
    repo.define(
        "source",
        "source",
        r#"visibility = "public"
[[evidence]]
id = "m"
at = "lines:1"
unreliable = "estimate""#,
    );
    repo.pin("source");
    repo.define(
        "out",
        "out",
        r#"visibility = "public"
[evidence]
by = "make"
from = "source"
[commands.make]
run = ["sh", "-c", """cat "$0" > "$1"
echo '{{"version":1,"complete":["source"]}}' > "$2"
echo '{{"at":"lines:1","from":["source#lines:1"]}}' >> "$2"
echo '{{"at":"lines:2","from":["source#lines:2"]}}' >> "$2"
""", "{input}", "{output}", "{lineage}"]"#,
    );
    let report = repo.update();
    assert!(!report.has_failures(), "{report:?}");
    let recorded = |repo: &Repo| {
        let project = repo.open();
        let out = project.get("out").unwrap();
        let status = project.status(out);
        assert_eq!(status.currency, Currency::Ok, "{status:?}");
        let grounds = &status.commands[0].unreliable_grounds;
        assert_eq!(grounds.len(), 1);
        assert_eq!(grounds[0].lines[0].to_string(), "1");
        out.state().runs["make"].lineage.clone().unwrap()
    };
    let lineage = recorded(&repo);
    assert_eq!(lineage.links.len(), 2);

    let checkout = public_checkout(&repo, &["source.evid", "out.evid"]);
    let report = checkout.update();
    assert!(report.runs.is_empty(), "{report:?}");
    assert_eq!(checkout.read("out"), "guess\nfact\n");
    assert_eq!(recorded(&checkout), lineage);
}

// span:legacy
#[test]
fn earlier_public_runs_keep_their_address_and_reproduce_after_checkout() {
    use evidence_ledger::{
        Ledger, ObjectId, Record as _, SharedObjects, canonical_json, decode_record, encode_record,
    };

    let repo = Repo::new();
    repo.write("source", "first");
    repo.define("source", "source", "visibility = \"public\"");
    repo.pin("source");
    repo.define(
        "out",
        "out",
        r#"visibility = "public"
[evidence]
by = "make"
from = "source"
[commands.make]
run = ["cat", "{input}"]
stdout = true"#,
    );
    assert!(!repo.update().has_failures());
    let project = repo.open();
    let log = project.version_log("out", None, false).unwrap();
    let mut legacy = serde_json::to_value(&log[0].record).unwrap();
    let run = &mut legacy["adoption"]["content"]["run"];
    assert!(run.as_object_mut().unwrap().remove("execution").is_some());
    assert_eq!(
        run["inputs"]["source"]
            .as_object_mut()
            .unwrap()
            .remove("file_name"),
        Some(serde_json::json!("source"))
    );

    // Both shapes have been published. Each must retain its own canonical bytes.
    let mut flat = legacy.clone();
    let adoption = flat["adoption"].as_object_mut().unwrap();
    let content = adoption.remove("content").unwrap();
    adoption.insert("plain".into(), content["snapshot"].clone());
    adoption.insert("public_run".into(), content["run"].clone());
    let source = Ledger::<evidence::Record>::at(repo.0.path().join(".evidence/distributed"));
    let objects = SharedObjects::at(repo.0.path().join(".evidence/objects"));
    let history = source.records().unwrap();
    for wire in [legacy, flat] {
        let bytes = canonical_json(&wire).unwrap();
        let id = ObjectId::of(&bytes);
        let record = decode_record::<evidence::Record>(id, &bytes).unwrap();
        assert_eq!(encode_record(&record).unwrap(), bytes);
        // Omit the modern run entirely. A second tip would be a concurrent
        // execution, and a lookup could accidentally use its newer observation.
        let fresh = Repo::new();
        for file in ["source.evid", "out.evid"] {
            fresh.write(file, &repo.read(file));
        }
        let ledger = Ledger::at(fresh.0.path().join(".evidence/distributed"));
        let destination = SharedObjects::at(fresh.0.path().join(".evidence/objects"));
        for hash in history.parent_first() {
            let entry = &history[&hash];
            if hash != log[0].version {
                assert_eq!(ledger.save(entry).unwrap(), hash);
            }
            assert!(
                destination
                    .copy_from(entry.objects(), |p| objects.read(p))
                    .unwrap()
            );
        }
        let input = source.accepted_head("main", "source").unwrap().unwrap();
        ledger.save_head("main", "source", input).unwrap();
        assert_eq!(ledger.save(&record).unwrap(), id);
        ledger.save_head("main", "out", id).unwrap();
        let result = fresh.update();
        assert!(
            !result.has_failures() && result.runs.is_empty(),
            "{result:?}"
        );
        assert_eq!(fresh.read("out"), "first");
        let restored = fresh.open();
        let state = restored.get("out").unwrap().state();
        assert!(state.runs["make"].execution.is_none());
        assert!(state.runs["make"].inputs["source"].file_name.is_none());
        // A same-name edit would produce different bytes. Only the old
        // observation and its corroborating fingerprint can identify the method.
        let edited = record
            .definition
            .replace(r#"["cat", "{input}"]"#, r#"["printf", "other"]"#);
        assert_ne!(edited, record.definition);
        fresh.write("out.evid", &edited);
        let report = fresh.open().reproduce(&["out".into()]).unwrap();
        assert!(report.all_reproduced(), "{report:?}");
        assert_eq!(fresh.read("out.evid"), edited);
        assert_eq!(ledger.accepted_head("main", "out").unwrap(), Some(id));
    }
}
// /span:legacy
