//! Compare the public API to the cases computed in formal/core.
//! Each row starts in a fresh project. Reopen between actions to exercise persistence.
#![cfg(test)]
#![cfg(unix)]

mod support;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;

use evidence::format::ObjectId;
use evidence::{ClaimState, RecordKind, Reproducibility, RunStatus, SyncOptions, UpdateOptions};
use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed, TestRunner};
use support::Repo;

// span:comparison
const CASES: &str = include_str!("data/core-cases.tsv");

fn rows(group: &str) -> impl Iterator<Item = [&'static str; 4]> {
    CASES.lines().filter_map(move |line| {
        let fields: Vec<_> = line.split('\t').collect();
        let [name, x, y, op, expected] = fields[..] else {
            panic!("malformed case {line:?}");
        };
        (name == group).then_some([x, y, op, expected])
    })
}

/// The CI driver requires a new directory and checks every executed row.
fn report_file(group: &str) -> Option<File> {
    std::env::var_os("EVIDENCE_CORE_REPORT_DIR")
        .map(|dir| File::create_new(PathBuf::from(dir).join(format!("{group}.jsonl"))).unwrap())
}

fn compare(group: &str, observe: fn(&str, &str, &str) -> String) {
    let mut report = report_file(group);
    let mut seen = BTreeSet::new();
    let mut disagreements = Vec::new();
    for [x, y, op, expected] in rows(group) {
        let key = [group, x, y, op];
        assert!(seen.insert(key), "duplicate case {key:?}");
        let actual = observe(x, y, op);
        if let Some(file) = &mut report {
            let row = serde_json::json!({"case": key, "expected": expected, "actual": actual});
            writeln!(file, "{row}").unwrap();
        }
        if actual != expected {
            disagreements.push((key, expected, actual));
        }
    }
    assert!(!seen.is_empty(), "no cases for {group}");
    assert!(disagreements.is_empty(), "{disagreements:?}");
}

impl Repo {
    fn public(&self, file: &str, id: &str, body: &str) {
        self.define(file, id, &format!("visibility = \"public\"\n{body}"));
    }

    fn last(&self) -> evidence::LogEntry {
        self.open().version_log("out", None, false).unwrap()[0].clone()
    }

    fn verdict(&self) -> &'static str {
        let before = self.last();
        let state = self.open().get("out").unwrap().state();
        let report = self.open().reproduce(&["out".into()]).unwrap();
        assert_eq!(self.last().version, before.version);
        assert_eq!(self.open().get("out").unwrap().state(), state);
        let [result] = report.results.as_slice() else {
            panic!("{report:?}")
        };
        assert_eq!(result.id, "out");
        match &result.status {
            Reproducibility::Reproduced { snapshot } => {
                assert_eq!(*snapshot, state.content.unwrap().snapshot);
                "reproduced"
            }
            Reproducibility::Mismatch { .. } => "mismatch",
            Reproducibility::NonReproducible { .. } => "non_reproducible",
        }
    }
}
// /span:comparison

// span:history
const RECIPES: [&str; 4] = ["A", "B", "C", "X"];

fn value(recipe: &str) -> &'static str {
    match recipe {
        "A" | "C" | "X" => "A",
        "B" => "B",
        _ => panic!("unknown method {recipe}"),
    }
}

fn declaration(recipe: &str) -> String {
    let name = if recipe == "C" { "other" } else { "make" };
    let acquire = if recipe == "X" {
        "[commands.make.reproduce]\nlocate = {}"
    } else {
        ""
    };
    format!(
        r#"[evidence]
by = "{name}"
[commands.{name}]
run = ["sh", "-c", "test ! -e fail && printf {}"]
stdout = true
{acquire}"#,
        value(recipe)
    )
}

struct History {
    repo: Repo,
    saved: BTreeMap<String, evidence::LogEntry>,
}

impl History {
    fn new(recipes: &[&str]) -> Self {
        let mut h = Self {
            repo: Repo::new(),
            saved: BTreeMap::new(),
        };
        for &recipe in recipes {
            h.declare(recipe);
            h.execute(false);
            let record = h.repo.last();
            assert_eq!(record.record.kind, RecordKind::Run);
            assert_eq!(h.repo.read("out.txt"), value(recipe));
            h.saved.entry(recipe.to_owned()).or_insert(record);
        }
        h
    }

    fn declare(&self, recipe: &str) {
        self.repo.public("out.txt", "out", &declaration(recipe));
    }

    fn execute(&self, fail: bool) {
        if fail {
            self.repo.write("fail", "");
        }
        let result = self.repo.run(&UpdateOptions {
            targets: vec!["out".into()],
            ..Default::default()
        });
        if fail {
            fs::remove_file(self.repo.0.path().join("fail")).unwrap();
        }
        assert_eq!(result.runs.len(), 1, "{result:?}");
        assert_eq!(
            result.runs[0].status == Some(RunStatus::Failed),
            fail,
            "{result:?}"
        );
    }

    fn apply(&self, recipe: &str, op: &str) -> String {
        let before = self.repo.last();
        let saved = &self.saved[recipe];
        match op {
            "revert" => {
                // Discard an unrecorded declaration before invoking the clean-worktree API.
                self.repo.write("out.txt.evid", &before.record.definition);
                self.repo
                    .open()
                    .revert_version("out", Some(&saved.version.to_string()))
                    .unwrap();
                let current = self.repo.last();
                assert_eq!(current.record.kind, RecordKind::Revert);
                assert_eq!(current.record.parents, vec![before.version]);
            }
            "edit" => {
                self.declare(recipe);
                assert_eq!(self.repo.last().version, before.version);
            }
            "run" | "failure" => {
                self.declare(recipe);
                self.execute(op == "failure");
            }
            _ => panic!("unknown operation {op}"),
        }
        assert_eq!(self.repo.read("out.txt.evid"), saved.record.definition);
        let state = self.repo.open().get("out").unwrap().state();
        let content = state.content.unwrap();
        let command = content.command.as_ref().unwrap();
        let run = &state.runs[command];
        let execution = run.execution.as_ref().unwrap();
        assert_eq!(execution.command, *command);
        assert_eq!(run.subject, Some(content.snapshot));
        let producer = self
            .saved
            .iter()
            .find_map(|(name, e)| {
                (e.record.definition_revision() == Some(execution.definition))
                    .then_some(name.as_str())
            })
            .unwrap();
        assert_eq!(self.repo.read("out.txt"), value(producer));
        assert_eq!(content.snapshot, ObjectId::of(value(producer).as_bytes()));
        format!("{producer}/{}", self.repo.verdict())
    }
}

#[test]
fn history() {
    compare("history", |first, second, op| {
        History::new(&[first, second]).apply(first, op)
    });
}
// /span:history

// span:identity
#[test]
fn identity() {
    compare("identity", |start, finish, op| {
        assert_eq!(op, "-");
        let repo = Repo::new();
        repo.write("blob", "cas-fs-tree 1\n");
        repo.write("other", "different\n");
        repo.write("mode", start);
        repo.public("out","out",r#"[evidence]
by = "make"
[commands.make]
run = ["sh", "-c", 'case "$(cat mode)" in tree) mkdir "$1" ;; blob) cp blob "$1" ;; other) cp other "$1" ;; *) exit 2 ;; esac', "make", "{output}"]"#);
        let report = repo.update();
        assert!(!report.has_failures(), "{report:?}");
        let record = repo.open().get("out").unwrap().state().content.unwrap();
        assert_eq!(record.directory, start == "tree");
        let bytes = if start == "other" {
            "different\n"
        } else {
            "cas-fs-tree 1\n"
        };
        assert_eq!(record.snapshot, ObjectId::of(bytes.as_bytes()));
        repo.write("mode", finish);
        let observation = repo.verdict();
        assert_eq!(repo.0.path().join("out").is_dir(), start == "tree");
        observation.into()
    });
}
// /span:identity

// span:citation
fn claim(repo: &Repo) -> evidence::ClaimStatus {
    let p = repo.open();
    let mut status = p.status(p.get("note").unwrap());
    assert_eq!(status.claims.len(), 1);
    status.claims.pop().unwrap()
}

#[test]
fn citation() {
    compare("citation", |pos, change, op| {
        assert_eq!(op, "-");
        let repo = Repo::new();
        let i = pos.parse::<usize>().unwrap();
        let inputs = [("s0", "one", "old0"), ("s1", "two", "old1")];
        for (file, id, bytes) in inputs {
            repo.public(file, id, "");
            repo.write(file, bytes);
        }
        repo.write("note.md", "Two sources.\n");
        repo.public(
            "note.md",
            "note",
            "[evidence]\nid = \"fact\"\nfrom = [\"./s0\", \"./s1\"]",
        );
        repo.pin("note");
        let old = claim(&repo);
        assert_eq!(old.state, ClaimState::Matched);
        assert_eq!(old.references.len(), inputs.len());
        for (r, (_, id, bytes)) in old.references.iter().zip(inputs) {
            assert_eq!(r.id, id);
            assert_eq!(r.pinned_snapshot, Some(ObjectId::of(bytes.as_bytes())));
        }
        let (file, id, _) = inputs[i];
        assert!(matches!(
            change,
            "keep" | "change" | "rebind" | "change-rebind"
        ));
        let changed = change.starts_with("change");
        let rebound = change.ends_with("rebind");
        if changed {
            repo.write(file, "new");
            assert_eq!(claim(&repo).state, ClaimState::Stale);
        }
        if rebound {
            repo.public(file, "replacement", "");
        }
        assert!(repo.open().problems().is_empty());
        let now = claim(&repo);
        assert_eq!(now.references.len(), inputs.len());
        let target = &now.references[i];
        assert_eq!(target.id, if rebound { "replacement" } else { id });
        assert_eq!(target.snapshot != old.references[i].snapshot, changed);
        assert_eq!(now.references[1 - i], old.references[1 - i]);
        assert_eq!(now.pinned_at, old.pinned_at);
        now.state.to_string()
    });
}
// /span:citation

// span:judgment
#[test]
fn judgment() {
    compare("judgment", |action, y, op| {
        assert_eq!((y, op), ("-", "-"));
        let repo = Repo::new();
        repo.public("a", "source", "");
        repo.write("a", "a");
        repo.public(
            "note.md",
            "note",
            r#"[evidence]
id = "fact"
from = ["source", { query = "MATCH (c:Claim)-[:CITES]->(:Evidence {id: 'source'}) RETURN c" }]"#,
        );
        repo.write("note.md", "One source.");
        let cite = "[evidence]\nid = \"other\"\nfrom = \"source\"";
        repo.public("b", "b", cite);
        repo.write("b", "b");
        if action != "unpinned" {
            repo.pin("note");
            assert_eq!(claim(&repo).state, ClaimState::Matched);
        }
        match action {
            "add" | "add-edit" => {
                repo.public("c", "c", cite);
                repo.write("c", "c");
            }
            "remove" => repo.public("b", "b", ""),
            "missing" => fs::remove_file(repo.0.path().join("a")).unwrap(),
            "keep" | "unpinned" | "edit" => (),
            _ => panic!("unknown action {action}"),
        }
        if action.ends_with("edit") {
            repo.write("note.md", "Edited.");
        }
        claim(&repo).state.to_string()
    });
}
// /span:judgment

// span:candidate
#[test]
fn candidate() {
    compare("candidate", |action, y, op| {
        assert_eq!((y, op), ("-", "-"));
        let repo = Repo::new();
        let contract = r#"{"type":"integer"}"#;
        repo.write("contract.json", contract);
        repo.write("next.json", r#"{"type":"string"}"#);
        repo.public(
            "out.json",
            "out",
            "[evidence]\nby = \"make\"\n[commands.make]\nrun = [\"printf\", \"1\"]\nstdout = true",
        );
        assert!(!repo.update().has_failures());
        let before = repo.open().get("out").unwrap().state();
        let (run, verify) = match action {
            "valid" => ("printf 2", "true"),
            "schema" => ("cp next.json contract.json && printf 2", "true"),
            "ref" => {
                repo.write("contract.json", r#"{"$ref":"./part.json"}"#);
                repo.write("part.json", contract);
                ("cp next.json part.json && printf 2", "true")
            }
            "definition" => ("echo >> out.json.evid && printf 2", "true"),
            "invalid" => ("printf null", "true"),
            "execution" => ("exit 1", "true"),
            "verify" => ("printf 2", "exit 1"),
            "replace" => ("printf 2", "printf 3 > \"$1\""),
            _ => panic!("unknown action {action}"),
        };
        repo.public(
            "out.json",
            "out",
            &format!(
                r#"schema = "./contract.json"
[evidence]
by = "make"
[commands.make]
run = ["sh", "-c", '{run}']
stdout = true
[commands.make.verify]
run = ["sh", "-c", '{verify}', "verify", "{{output}}"]"#
            ),
        );
        let result = repo.update();
        assert_eq!(result.runs.len(), 1, "{action}: {result:?}");
        if action == "ref" || action == "schema" {
            assert_eq!(
                repo.read(if action == "ref" {
                    "part.json"
                } else {
                    "contract.json"
                }),
                repo.read("next.json")
            );
        }
        let after = repo.open().get("out").unwrap().state();
        if result.has_failures() {
            assert_eq!(before.content, after.content);
            assert_eq!(before.runs, after.runs);
            assert_eq!(repo.read("out.json"), "1");
            assert_eq!(repo.verdict(), "reproduced");
            "preserved".into()
        } else {
            assert_ne!(before.content, after.content);
            assert_eq!(repo.read("out.json"), "2");
            "adopted".into()
        }
    });
}
// /span:candidate

// span:context
#[test]
fn context() {
    compare("context", |change, y, op| {
        assert_eq!((y, op), ("-", "-"));
        let repo = Repo::new();
        repo.public("input.txt", "first", "");
        repo.write("input.txt", "before");
        repo.public(
            "out",
            "out",
            r#"[evidence]
by = "make"
from = "./input.txt"
[commands.make]
run = ["sh", "-c", 'jq -r ".inputs[0].id" "$1" && cat "$2"', "make", "{context}", "{input}"]
stdout = true"#,
        );
        let result = repo.update();
        assert!(!result.has_failures(), "{result:?}");
        assert_eq!(repo.read("out"), "first\nbefore");
        assert!(matches!(change, "keep" | "id" | "bytes" | "both"));
        if matches!(change, "id" | "both") {
            repo.public("input.txt", "second", "");
        }
        if matches!(change, "bytes" | "both") {
            repo.write("input.txt", "after");
        }
        let project = repo.open();
        let health = project.status(project.get("out").unwrap()).currency;
        format!("{health}/{}", repo.verdict())
    });
}
// /span:context

// span:propagation
#[test]
fn propagation() {
    compare("propagation", |selection, change, scope| {
        let repo = Repo::new();
        repo.public("source", "source", "");
        repo.write("source", "header\nv1\n");
        repo.public(
            "copy",
            "copy",
            r#"[evidence]
by = "copy"
from = "source"
[commands.copy]
run = ["cp", "{input}", "{output}"]"#,
        );
        assert!(!repo.update().has_failures());
        let hash = ObjectId::of(repo.read("copy").as_bytes());
        let reference = match selection {
            "whole" => "\"copy\"".to_owned(),
            "lines" => "\"./copy#lines:1\"".to_owned(),
            "fixed" => {
                format!(r#"[{{ ref = "copy", revision = "{hash}", at = {{ lines = "1" }} }}]"#)
            }
            _ => panic!("unknown selection {selection}"),
        };
        repo.public(
            "header",
            "header",
            &format!(
                r#"[evidence]
by = "select"
from = {reference}
[commands.select]
run = ["head", "-n", "1", "{{input}}"]
stdout = true"#
            ),
        );
        let first = repo.update();
        assert!(!first.has_failures(), "{selection}: {first:?}");
        assert_eq!(repo.read("header"), "header\n");
        repo.write(
            "source",
            match change {
                "inside" => "changed\nv1\n",
                "outside" => "header\nv2\n",
                _ => panic!("unknown change {change}"),
            },
        );
        let result = repo.run(&UpdateOptions {
            targets: match scope {
                "all" => vec![],
                "target" | "dry" | "isolated" => vec!["copy".into()],
                "named" => vec!["copy".into(), "header".into()],
                _ => panic!("unknown scope {scope}"),
            },
            dry_run: scope == "dry",
            isolated: scope == "isolated",
            ..Default::default()
        });
        assert!(
            !result.has_failures(),
            "{selection} {change} {scope}: {result:?}"
        );
        let ids: Vec<_> = result.runs.iter().map(|r| r.id.as_str()).collect();
        assert!(ids.contains(&"copy"), "{result:?}");
        assert_eq!(result.dry_run, scope == "dry");
        let ran = ids.contains(&"header");
        if ran && selection != "fixed" {
            assert_eq!(ids, ["copy", "header"]);
        }
        let changed = ran && !result.dry_run && change == "inside" && selection != "fixed";
        assert_eq!(
            repo.read("header"),
            if changed { "changed\n" } else { "header\n" }
        );
        if ran { "run" } else { "skip" }.into()
    });
}
// /span:propagation

// span:planning
#[test]
fn planning() {
    compare("planning", |shape, jobs, op| {
        assert_eq!(op, "-");
        let repo = Repo::new();
        let make = |id: &str, from: &str, args: &str| {
            repo.public(
                id,
                id,
                &format!(
                    r#"[evidence]
by = "make"
{from}
[commands.make]
run = [{args}]
stdout = true"#
                ),
            );
        };
        let leaf = |id| make(id, "", &format!("\"printf\", \"{id}\""));
        match shape {
            "empty" => (),
            "single" => leaf("a"),
            "self" => {
                make("a", "from = \"./a\"", "\"cat\", \"{input}\"");
                leaf("independent");
            }
            "pair" => {
                make("a", "from = \"b\"", "\"cat\", \"{input}\"");
                make("b", "from = \"a\"", "\"cat\", \"{input}\"");
                leaf("independent");
            }
            "fixed" => {
                leaf("a");
                assert!(!repo.update().has_failures());
                let hash = ObjectId::of(repo.read("a").as_bytes());
                make(
                    "a",
                    &format!(r#"from = [{{ ref = "a", revision = "{hash}" }}]"#),
                    "\"cat\", \"{input}\"",
                );
            }
            "previous" => {
                leaf("a");
                assert!(!repo.update().has_failures());
                make("a", "", "\"cat\", \"{subject}\"");
            }
            "fork" => {
                leaf("b");
                leaf("c");
                make(
                    "a",
                    "from = [\"b\", \"c\"]",
                    "\"cat\", \"{input.b}\", \"{input.c}\"",
                );
            }
            _ => panic!("unknown shape {shape}"),
        }
        let mut project = repo.open();
        assert_eq!(
            project.problems().iter().any(|p| p.code == "self-input"),
            shape == "self"
        );
        let result = project.update_with_sync(
            &UpdateOptions {
                jobs: Some(jobs.parse().unwrap()),
                ..Default::default()
            },
            &SyncOptions {
                offline: true,
                ..Default::default()
            },
        );
        match result {
            Err(evidence::Error::Cycle(_)) => {
                assert!(!repo.0.path().join("independent").exists());
                assert!(!repo.0.path().join("a").exists());
                "cycle".into()
            }
            Ok(report) => {
                assert!(!report.has_failures(), "{shape}: {report:?}");
                let ids: BTreeSet<_> = report.runs.iter().map(|r| &r.id).collect();
                assert_eq!(ids.len(), report.runs.len());
                if shape == "fork" {
                    assert_eq!(repo.read("a"), "bc");
                    assert_eq!(report.runs.last().unwrap().id, "a");
                }
                if matches!(shape, "previous" | "fixed") {
                    assert_eq!(repo.read("a"), "a");
                    let report = repo.open().reproduce(&["a".into()]).unwrap();
                    assert!(report.all_reproduced(), "{shape}: {report:?}");
                }
                report.runs.len().to_string()
            }
            Err(e) => panic!("{shape}: {e}"),
        }
    });
}
// /span:planning

// span:sequences
/// Compose Lean's transition rows. Previous answers, never Rust's current
/// state, select the next expected transition.
#[test]
fn sequences() {
    use std::cell::RefCell;

    let options = |key, default| std::env::var(key).map_or(default, |n| n.parse::<u32>().unwrap());
    let cases = options("EVIDENCE_CORE_CASES", 8);
    let bound = options("EVIDENCE_CORE_LENGTH", 6);
    let seed = options("EVIDENCE_CORE_SEED", 0xE71D);
    assert!(cases > 0 && bound > 0);
    let table: BTreeMap<_, _> = rows("history")
        .map(|[target, current, op, expected]| ((target, current, op), expected))
        .collect();
    let actions = ["edit", "failure", "revert", "run"];
    assert_eq!(table.len(), RECIPES.len().pow(2) * actions.len());
    let steps = prop::collection::vec(
        (
            prop::sample::select(RECIPES.to_vec()),
            prop::sample::select(actions.to_vec()),
        ),
        1..=bound as usize,
    );
    let mut runner = TestRunner::new(Config {
        cases,
        rng_seed: RngSeed::Fixed(u64::from(seed)),
        failure_persistence: None,
        ..Config::default()
    });
    let report = RefCell::new(report_file("sequences"));
    let outcome = runner.run(&steps, |ops| {
        let h = History::new(&RECIPES);
        let mut current = *RECIPES.last().unwrap();
        let mut results = Vec::new();
        for (target, op) in &ops {
            let expected = table[&(*target, current, *op)];
            let actual = h.apply(target, op);
            results.push(serde_json::json!({
                "case": ["history", target, current, op], "expected": expected, "actual": actual
            }));
            if actual != expected {
                break;
            }
            current = expected.split_once('/').unwrap().0;
        }
        if let Some(file) = &mut *report.borrow_mut() {
            let row =
                serde_json::json!({"seed":seed, "limit":bound, "actions":ops, "results":results});
            writeln!(file, "{row}").unwrap();
        }
        let last = results.last().unwrap();
        prop_assert_eq!(&last["actual"], &last["expected"], "after {:?}", ops);
        Ok(())
    });
    if let Err(error) = outcome {
        if let Some(file) = &mut *report.borrow_mut() {
            let row = serde_json::json!({"seed":seed, "limit":bound, "failure":error.to_string()});
            writeln!(file, "{row}").unwrap();
        }
        panic!("seed {seed}, max length {bound}, {error}");
    }
}
// /span:sequences

// span:batch
#[test]
fn batch() {
    compare("batch", |which, y, op| {
        assert_eq!((y, op), ("-", "-"));
        let repo = Repo::new();
        for name in ["a", "b"] {
            repo.write(name, "before");
            repo.public(name, name, "");
        }
        repo.write("first", "first");
        repo.public("first", "first", "[evidence]\nid = \"fact\"\nfrom = \"a\"");
        repo.public(
            "second",
            "second",
            r#"[[evidence]]
by = "make"
[[evidence]]
id = "fact"
from = "b"
[commands.make]
run = ["printf", "second"]
stdout = true"#,
        );
        assert!(!repo.update().has_failures());
        let ids = ["first", "second"];
        let pin = |opts: &[&str]| {
            repo.open()
                .pin_with_sync(
                    &evidence::PinOptions {
                        targets: opts.iter().map(|s| (*s).into()).collect(),
                        ..Default::default()
                    },
                    true,
                )
                .unwrap()
        };
        assert!(pin(&ids).recorded);
        let pins = || ids.map(|id| repo.open().get(id).unwrap().state().pins["fact"].clone());
        let before = pins();
        repo.write("a", "after");
        repo.write("b", "after");
        match which {
            "both" | "first" => (),
            "missing" => fs::remove_file(repo.0.path().join("b")).unwrap(),
            "modified" => repo.write("second", "user edit"),
            _ => panic!("unknown request {which}"),
        }
        let result = pin(if which == "first" { &ids[..1] } else { &ids });
        let after = pins();
        assert_eq!(result.has_failures(), !result.recorded);
        assert_eq!(result.recorded, before != after, "{result:?}");
        if which == "modified" {
            assert_eq!(repo.read("second"), "user edit");
        }
        [0, 1]
            .map(|i| {
                if before[i] == after[i] {
                    "old"
                } else {
                    assert_eq!(after[i].evidence[0].snapshot, ObjectId::of(b"after"));
                    "new"
                }
            })
            .join("/")
    });
}
// /span:batch

// span:schedule
#[test]
fn schedule() {
    compare("schedule", |time, scope, initial| {
        let repo = Repo::new();
        repo.public(
            "out",
            "out",
            r#"[evidence]
by = "read"
[commands.read]
run = ["cat", "value"]
stdout = true
[commands.read.refresh]
interval = "10s""#,
        );
        assert!(matches!(initial, "failure" | "success"));
        if initial == "success" {
            repo.write("value", "old");
        }
        let update = |seconds: i64, options: &UpdateOptions| {
            repo.open()
                .at(jiff::Timestamp::from_second(1_700_000_000 + seconds).unwrap())
                .update_with_sync(
                    options,
                    &SyncOptions {
                        offline: true,
                        ..Default::default()
                    },
                )
                .unwrap()
        };
        let before = update(0, &UpdateOptions::default());
        assert_eq!(before.runs.len(), 1);
        assert_eq!(before.has_failures(), initial == "failure", "{before:?}");
        repo.write("value", "new");
        let seconds = match time {
            "before" => 9,
            "at" => 10,
            "after" => 11,
            _ => panic!(),
        };
        assert!(matches!(scope, "plain" | "named" | "force"));
        let next = update(
            seconds,
            &UpdateOptions {
                force: scope == "force",
                targets: if scope == "named" {
                    vec!["out".into()]
                } else {
                    vec![]
                },
                ..Default::default()
            },
        );
        if next.runs.is_empty() {
            assert_eq!(repo.0.path().join("out").exists(), initial == "success");
            "skip".into()
        } else {
            assert_eq!(next.runs.len(), 1);
            assert_eq!(repo.read("out"), "new");
            "run".into()
        }
    });
}
// /span:schedule

// span:report
#[test]
fn report() {
    compare("report", |visibility, y, op| {
        assert_eq!((y, op), ("-", "-"));
        let repo = Repo::new();
        let input = match visibility {
            "public" | "unknown" => "public",
            "private" => "confidential",
            _ => panic!(),
        };
        repo.define("data", "data", &format!("visibility = \"{input}\""));
        repo.write("data", "one");
        repo.public(
            "note",
            "note",
            "[evidence]\nid = \"fact\"\nfrom = \"./note\"",
        );
        repo.write("note", "content");
        repo.pin("note");
        repo.write("note", "edit");
        let before = claim(&repo);
        assert_eq!(before.state, ClaimState::Stale);
        let mut project = repo.open();
        let object = project
            .record(|tx| {
                let mut version = tx.freeze_subject("data")?;
                if visibility == "unknown" {
                    version.storage = None;
                }
                tx.record_derived(
                    "review",
                    BTreeSet::from(["note".to_string()]),
                    b"observation",
                    vec![version],
                )
            })
            .unwrap();
        let output = project.derived_records("note", "review").unwrap();
        assert_eq!(output.len(), 1);
        assert_eq!(output[0].object, object);
        assert_eq!(before, claim(&repo));
        let linked = project
            .version_log("note", None, false)
            .unwrap()
            .iter()
            .any(|e| e.record.derived.contains_key("review"));
        assert_eq!(
            linked,
            object.storage == Some(evidence::SnapshotStorage::Plain)
        );
        if linked { "public" } else { "local" }.into()
    });
}
// /span:report

// span:policy
#[test]
fn policy() {
    compare("policy", |role, storage, op| {
        assert_eq!(op, "-");
        let repo = Repo::new();
        let policy = match storage {
            "public" => "public",
            "private" => "confidential",
            _ => panic!(),
        };
        if role == "previous" {
            repo.define("out", "out", &format!("visibility = \"{policy}\"\n[evidence]\nby = \"make\"\n[commands.make]\nrun = [\"printf\", \"one\"]\nstdout = true"));
            assert!(!repo.update().has_failures());
        } else {
            repo.write("source", "one");
            repo.define("source", "source", &format!("visibility = \"{policy}\""));
        }
        let (refs, command) = match role {
            "previous" => ("", "[\"cat\", \"{subject}\"]"),
            "input" => ("from = \"source\"", "[\"cat\", \"{input}\"]"),
            "citation" => (
                "[[evidence]]\nid = \"fact\"\nfrom = \"source\"",
                "[\"printf\", \"two\"]",
            ),
            _ => panic!(),
        };
        repo.public("out","out",&format!("[[evidence]]\nby = \"make\"\n{refs}\n[commands.make]\nrun = {command}\nstdout = true"));
        let result = repo.run(&UpdateOptions {
            force: true,
            ..Default::default()
        });
        assert_eq!(result.runs.len(), 1, "{result:?}");
        let state = repo.open().get("out").unwrap().state();
        if result.has_failures() {
            assert_eq!(result.runs[0].status, Some(RunStatus::Failed));
            assert!(
                state
                    .content
                    .is_none_or(|c| c.storage == evidence::SnapshotStorage::Encrypted)
            );
            "refused".into()
        } else {
            assert_eq!(
                state.content.unwrap().storage,
                evidence::SnapshotStorage::Plain
            );
            "published".into()
        }
    });
}
// /span:policy

// span:template
#[test]
fn template() {
    compare("template", |op, y, z| {
        assert_eq!((y, z), ("-", "-"));
        let repo = Repo::new();
        repo.public("source.json", "source", "");
        repo.public(
            "items.json",
            "items",
            r#"[evidence]
by = "copy"
from = "source"
[commands.copy]
run = ["cat", "{input}"]
stdout = true"#,
        );
        repo.public(
            "notes",
            "${/alias}",
            r#"subject = "${/path}.txt"
[each]
from = "items"
key = "/key"
[evidence]
by = "write"
[commands.write]
run = ["printf", "${/alias}"]
stdout = true"#,
        );
        let item = |k, alias, path| serde_json::json!({"key":k,"alias":alias,"path":path});
        let a = item("one", "a", "a");
        let b = item("two", "b", "b");
        repo.write("source.json", &serde_json::json!([a]).to_string());
        let first = repo.update();
        assert!(!first.has_failures(), "{first:?}");
        let id = repo.open().get("a").unwrap().id.clone();
        let previous = repo.read("items.json");
        let members = match op {
            "empty" => vec![],
            "add" => vec![a, b],
            "duplicate-key" => vec![a, item("one", "b", "b")],
            "duplicate-path" => vec![a, item("two", "b", "a")],
            "duplicate-alias" => vec![a, item("two", "a", "b")],
            "invalid" => vec![b, item("one", "!bad", "a")],
            _ => panic!(),
        };
        repo.write("source.json", &serde_json::to_string(&members).unwrap());
        let result = repo.update();
        let project = repo.open();
        let count = project
            .knowledge()
            .iter()
            .filter(|p| p.derivation().is_some())
            .count();
        if let Some(member) = project.get("a") {
            assert_eq!(member.id, id);
        }
        if result.has_failures() {
            assert_eq!(repo.read("items.json"), previous);
            assert_eq!(project.get("a").unwrap().id, id);
            assert!(!repo.0.path().join("b.txt").exists());
            format!("rejected/{count}")
        } else {
            assert_eq!(repo.read("items.json"), repo.read("source.json"));
            format!("accepted/{count}")
        }
    });
}
// /span:template

// span:slots
#[test]
fn slots() {
    compare("slots", |encoding, action, op| {
        assert_eq!(op, "-");
        let repo = Repo::new();
        repo.public("source@host", "source", "");
        repo.write("source@host", "one\ntwo\n");
        repo.write("note", "Two parts of one source.");
        repo.public(
            "note",
            "note",
            r#"[evidence]
id = "fact"
from = [
  { ref = "./source@host", at = "lines:1" },
  { ref = "./source@host", at = "lines:2" },
]"#,
        );
        repo.pin("note");
        assert_eq!(claim(&repo).state, ClaimState::Matched);
        if action == "change" {
            repo.write("source@host", "one\nchanged\n");
        } else {
            assert_eq!(action, "keep");
        }
        let p = repo.open();
        let mut note = p.get("note").unwrap().clone();
        let mut encoded = serde_json::to_value(note.state()).unwrap();
        let targets = encoded["pins"]["fact"]["evidence"].as_array_mut().unwrap();
        assert_eq!(targets.len(), 2);
        assert_ne!(targets[0]["key"], targets[1]["key"]);
        assert_eq!(targets[0]["target_id"], targets[1]["target_id"]);
        match encoding {
            "complete" => (),
            "legacy" => {
                let refs = note.definition.claim("fact").unwrap().from.refs();
                for (target, reference) in targets.iter_mut().zip(refs) {
                    assert_ne!(target["key"], reference.to_string());
                    target["key"] = serde_json::Value::String(reference.to_string());
                    target.as_object_mut().unwrap().remove("target_id");
                }
            }
            "short" => targets.truncate(1),
            "swapped" => targets.swap(0, 1),
            "repeated" => targets[1] = targets[0].clone(),
            "empty" => targets.clear(),
            _ => panic!("unknown encoding {encoding}"),
        }
        // Inspect a decoded historical pin without changing the actual project.
        note.state = Some(serde_json::from_value(encoded).unwrap());
        let status = p.status(&note);
        assert_eq!(status.claims[0].references.len(), 2);
        status.claims[0].state.to_string()
    });
}
// /span:slots

// span:writer
#[test]
fn writer() {
    compare("writer", |fact, y, op| {
        assert_eq!((y, op), ("-", "-"));
        let repo = Repo::new();
        repo.public("out", "out", &declaration("A"));
        assert!(!repo.update().has_failures());
        let p = repo.open();
        let mut out = p.get("out").unwrap().clone();
        assert_eq!(p.status(&out).currency, evidence::Currency::Ok);
        let mut encoded = serde_json::to_value(out.state()).unwrap();
        let run = encoded["runs"]["make"].as_object_mut().unwrap();
        match fact {
            "same" => (),
            "legacy" => {
                run.remove("execution");
                run.remove("run");
            }
            "restored" => {
                run.remove("run");
            }
            "command" => run.get_mut("execution").unwrap()["command"] = "other".into(),
            "kind" => run.get_mut("execution").unwrap()["directory"] = true.into(),
            "run" => run["run"] = "different".into(),
            "digest" => run["subject"] = serde_json::json!(ObjectId::of(b"other")),
            "storage" => {
                run["subject_storage"] = serde_json::json!(evidence::SnapshotStorage::Encrypted);
            }
            _ => panic!("unknown writer fact {fact}"),
        }
        out.state = Some(serde_json::from_value(encoded).unwrap());
        p.status(&out).currency.to_string()
    });
}
// /span:writer

// span:observation
#[test]
fn observation() {
    compare("observation", |basis, result, op| {
        assert_eq!(op, "-");
        let repo = Repo::new();
        let declare = |command| {
            let input = match basis {
                "input" => "from = \"source\"",
                "same" | "method" | "previous" => "",
                _ => panic!("unknown basis {basis}"),
            };
            let context = if basis == "previous" {
                r#", "{subject}""#
            } else {
                ""
            };
            repo.public(
                "out",
                "out",
                &format!(
                    r#"[evidence]
by = "{command}"
{input}
[commands.{command}]
run = ["sh", "-c", "cat value", "read"{context}]
stdout = true"#
                ),
            );
        };
        if basis == "input" {
            repo.write("input", "first");
            repo.public("input", "source", "");
        }
        declare("make");
        repo.write("value", "original");
        assert!(!repo.update().has_failures());
        let first = repo.open().get("out").unwrap().state();
        assert_eq!(
            first.observation,
            Some(evidence::SubjectObservation::Executed)
        );
        if basis == "method" {
            declare("renamed");
        }
        if basis == "input" {
            repo.write("input", "second");
        }
        match result {
            "same" => (),
            "different" => repo.write("value", "different"),
            _ => panic!("unknown result {result}"),
        }
        let update = repo.run(&UpdateOptions {
            targets: vec!["out".into()],
            ..Default::default()
        });
        assert_eq!(update.runs.len(), 1);
        assert!(!update.has_failures(), "{update:?}");
        let last = repo.open().get("out").unwrap().state();
        assert_ne!(first.content.unwrap().run, last.content.unwrap().run);
        let verdict = match last.observation.unwrap() {
            evidence::SubjectObservation::Executed => "executed",
            evidence::SubjectObservation::RerunMatched => "matched",
            evidence::SubjectObservation::RerunDiffered => "differed",
            other => panic!("unexpected observation {other:?}"),
        };
        format!("{verdict}/{}", update.runs[0].status.unwrap())
    });
}
// /span:observation

// span:readoption
#[test]
fn readoption() {
    compare("readoption", |policy, review, current| {
        let repo = Repo::new();
        repo.write("source", "support");
        repo.define("source", "source", &format!("visibility = \"{policy}\""));
        repo.pin("source");
        let produce = |recipe, pin| {
            repo.define(
                "out",
                "out",
                &format!(
                    r#"visibility = "{policy}"
[[evidence]]
by = "write"
[[evidence]]
id = "checked"
from = "source"
[commands.write]
run = ["printf", "{recipe}"]
stdout = true"#
                ),
            );
            assert!(!repo.update().has_failures());
            assert_eq!(repo.read("out"), recipe);
            if pin {
                repo.pin("out");
            }
            repo.last()
        };
        let reviewed = match review {
            "reviewed" => true,
            "unreviewed" => false,
            _ => panic!("unknown review {review}"),
        };
        let first = produce("A", reviewed);
        let latest = produce("B", true);
        assert_ne!(first.version, latest.version);
        repo.open()
            .revert_version("out", Some(&first.version.to_string()))
            .unwrap();
        assert_eq!(repo.last().record.parents, [latest.version]);
        match current {
            "original" => (),
            "changed" => repo.write("source", "changed"),
            "missing" => fs::remove_file(repo.0.path().join("source")).unwrap(),
            _ => panic!("unknown source {current}"),
        }
        let project = repo.open();
        let out = project.get("out").unwrap();
        let state = out.state();
        let execution = state.runs["write"].execution.as_ref().unwrap();
        assert_eq!(
            Some(execution.definition),
            first.record.definition_revision()
        );
        let pin = if let Some(pin) = state.pins.get("checked") {
            assert_eq!(pin.content.snapshot, ObjectId::of(b"A"));
            "pinned"
        } else {
            "absent"
        };
        let status = project.status(out);
        assert_eq!(status.claims.len(), 1);
        format!("{}/{pin}/{}", repo.read("out"), status.claims[0].state)
    });
}
// /span:readoption
