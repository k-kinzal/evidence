//! Fast, broad in-process contract suite exercising the core lifecycle end-to-end
//! without spawning CLI subprocesses or waiting on wall-clock sleeps.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use evidence::SyncOptions;
use evidence::format::{EVID_SCHEMA_URL, Format, RefVersion, VisibilityPolicy};
use evidence::{Currency, PinOptions, Project, Reproducibility, UpdateOptions};

struct Repo {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Repo {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        Project::init(&root).unwrap();
        Self { _dir: dir, root }
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
    }

    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.root.join(rel)).unwrap()
    }

    fn open(&self) -> Project {
        Project::open(&self.root).unwrap()
    }
}

fn copy_dir_recursive(src: &std::path::Path, dst: &std::path::Path) {
    if !src.exists() {
        return;
    }
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if name == "local" {
            continue;
        }
        let target = dst.join(name);
        if entry.file_type().unwrap().is_dir() {
            copy_dir_recursive(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn end_to_end_graph_freshness_update_pin_branch_merge_and_confidential_sync() {
    // 1. Editable source + produced derivative + authored document with manual citations
    let author = Repo::new();
    author.write("source.txt", "alpha\n");
    author.write(
        "source.txt.evid",
        &format!("\"$schema\" = \"{EVID_SCHEMA_URL}\"\nid = \"source\"\nvisibility = \"public\"\n"),
    );
    author.write(
        "derived.txt.evid",
        &format!(
            "\"$schema\" = \"{EVID_SCHEMA_URL}\"\n\
id = \"derived\"\n\
visibility = \"public\"\n\
\n\
[evidence]\n\
from = [\"source\"]\n\
by = \"copy\"\n\
\n\
[commands.copy]\n\
run = [\"cp\", \"{{input.source}}\", \"{{output}}\"]\n"
        ),
    );
    author.write("note.md", "# Summary\nBased on alpha.\n");
    author.write(
        "note.md.evid",
        &format!(
            "\"$schema\" = \"{EVID_SCHEMA_URL}\"\n\
id = \"note\"\n\
visibility = \"public\"\n\
\n\
[[evidence]]\n\
id = \"c1\"\n\
at = \"lines:2\"\n\
from = [\"derived\"]\n"
        ),
    );

    let report = author.open().update(&UpdateOptions::default()).unwrap();
    assert!(!report.has_failures(), "{report:?}");
    assert_eq!(author.read("derived.txt"), "alpha\n");

    // Manual entry is unpinned -> stale; after pinning -> ok
    let p = author.open();
    assert_eq!(p.status(p.get("note").unwrap()).currency, Currency::Stale);
    author
        .open()
        .pin(&PinOptions {
            targets: vec!["note".into()],
            by: Some("tester".into()),
            dry_run: false,
        })
        .unwrap();
    let p = author.open();
    assert_eq!(p.status(p.get("note").unwrap()).currency, Currency::Ok);

    // 2. Ground changes propagate through graph: source -> derived -> note
    author.write("source.txt", "beta\n");
    let p = author.open();
    assert_eq!(
        p.status(p.get("derived").unwrap()).currency,
        Currency::Stale
    );
    let report = author.open().update(&UpdateOptions::default()).unwrap();
    assert!(!report.has_failures(), "{report:?}");
    assert_eq!(author.read("derived.txt"), "beta\n");
    let p = author.open();
    assert_eq!(p.status(p.get("note").unwrap()).currency, Currency::Stale);

    // 2b. Knowledge Reproducibility: re-execute derived command in isolation & verify content ID
    let empty_report = evidence::ReproductionReport::default();
    assert!(!empty_report.has_mismatches());
    assert!(!empty_report.all_reproduced());
    let repro = author
        .open()
        .reproduce(&["derived".into(), "source".into()])
        .unwrap();
    assert_eq!(repro.results.len(), 2);
    assert!(!repro.has_mismatches());
    assert!(!repro.all_reproduced());
    assert!(
        matches!(repro.results[0].status, Reproducibility::Reproduced { .. }),
        "{repro:?}"
    );
    assert!(
        matches!(
            repro.results[1].status,
            Reproducibility::NonReproducible { .. }
        ),
        "{repro:?}"
    );

    // 3. Branching, concurrent edit, merge conflict & resolution
    author
        .open()
        .pin(&PinOptions {
            targets: vec!["source".into()],
            by: Some("tester".into()),
            dry_run: false,
        })
        .unwrap();
    author.open().change_branch("topic", false).unwrap();
    author.open().switch_branch("topic").unwrap();
    author.write("source.txt", "topic-edit\n");
    author
        .open()
        .pin(&PinOptions {
            targets: vec!["source".into()],
            by: Some("tester".into()),
            dry_run: false,
        })
        .unwrap();

    author.open().switch_branch("main").unwrap();
    author.write("source.txt", "main-edit\n");
    author
        .open()
        .pin(&PinOptions {
            targets: vec!["source".into()],
            by: Some("tester".into()),
            dry_run: false,
        })
        .unwrap();
    let issues = author.open().merge_branch("topic").unwrap();
    assert!(!issues.is_empty(), "concurrent edits should conflict");
    let resolved = author
        .open()
        .resolve_version("source", Some("theirs"))
        .unwrap();
    assert!(resolved.is_some());
    assert_eq!(author.read("source.txt"), "topic-edit\n");

    // 4. Confidential propagation & dual-wrap envelope encryption across peers
    let secret_bytes = "classified-high-entropy-input-material-0123456789\n";
    let upstream = tempfile::tempdir().unwrap();
    let upstream_secret = upstream.path().join("secret.txt");
    fs::write(&upstream_secret, secret_bytes).unwrap();
    author.write(
        "secret.txt.evid",
        &format!(
            "\"$schema\" = \"{EVID_SCHEMA_URL}\"\n\
id = \"secret\"\n\
visibility = \"confidential\"\n\
\n\
[evidence]\n\
by = \"fetch\"\n\
\n\
[commands.fetch]\n\
run = [\"cp\", {:?}, \"{{output}}\"]\n\
\n\
[commands.fetch.reproduce]\n\
locate = {{}}\n",
            upstream_secret.to_str().unwrap()
        ),
    );
    author.write(
        "report.txt.evid",
        &format!(
            "\"$schema\" = \"{EVID_SCHEMA_URL}\"\n\
id = \"report\"\n\
\n\
[evidence]\n\
from = [\"secret\"]\n\
by = \"summarize\"\n\
\n\
[commands.summarize]\n\
run = [\"sh\", \"-c\", \"cp \\\"$1\\\" \\\"$2\\\" && touch \\\"$3\\\"\", \"sh\", \"{{input.secret}}\", \"{{output}}\", \"{{root}}/report-ran\"]\n"
        ),
    );
    let report = author.open().update(&UpdateOptions::default()).unwrap();
    assert!(!report.has_failures(), "{report:?}");
    assert_eq!(author.read("report.txt"), secret_bytes);
    assert!(author.root.join("report-ran").exists());

    // 5. Evaluation/derived record transaction using Core-vocabulary span selection & evaluation API
    let mut owners = BTreeSet::new();
    owners.insert("note".to_owned());
    let eval_bytes = br#"{"verdict":"supported"}"#;
    let stored = author
        .open()
        .record(|tx| {
            let note = tx.get("note").unwrap();
            let entry = note.definition.citations()[0];
            let (span, text) =
                tx.select_span("note", RefVersion::Current, None, entry.at.as_ref())?;
            assert!(text.contains("Based on alpha"));
            let inputs = vec![span.version()];
            tx.record_derived("derived-fast", owners.clone(), eval_bytes, inputs)
        })
        .unwrap();
    assert!(stored.snapshot.to_string().starts_with("sha256:"));
    let evals = author
        .open()
        .derived_records("note", "derived-fast")
        .unwrap();
    assert_eq!(evals.len(), 1);
    assert_eq!(evals[0].bytes, eval_bytes);

    // 6. Sync to a peer without copying author's private key:
    //    (a) public knowledge restores cleanly over remote sync;
    //    (b) confidential `report` restores in a replica with a different project key once
    //        the replica acquires `secret` independently (via `inputs_wrap`, without re-running `report`).
    let peer = Repo::new();
    let url = toml::Value::String(author.root.to_str().unwrap().to_owned());
    peer.write(
        ".evidence/config.local.toml",
        &format!("[remote.origin]\nurl = {url}\n"),
    );
    let sync = peer
        .open()
        .update_with_sync(
            &UpdateOptions {
                targets: vec!["source".into()],
                ..Default::default()
            },
            &SyncOptions::default(),
        )
        .unwrap();
    assert!(!sync.has_failures(), "{sync:?}");
    assert_eq!(peer.read("source.txt"), "topic-edit\n");

    let replica = Repo::new();
    copy_dir_recursive(
        &author.root.join(".evidence/distributed"),
        &replica.root.join(".evidence/distributed"),
    );
    copy_dir_recursive(
        &author.root.join(".evidence/objects/public"),
        &replica.root.join(".evidence/objects/public"),
    );
    copy_dir_recursive(
        &author.root.join(".evidence/objects/confidential"),
        &replica.root.join(".evidence/objects/confidential"),
    );
    replica.write("secret.txt.evid", &author.read("secret.txt.evid"));
    replica.write("report.txt.evid", &author.read("report.txt.evid"));
    let acquired = replica
        .open()
        .update(&UpdateOptions {
            targets: vec!["secret".into()],
            isolated: true,
            ..Default::default()
        })
        .unwrap();
    assert!(!acquired.has_failures(), "{acquired:?}");
    assert_eq!(replica.read("secret.txt"), secret_bytes);
    let restored = replica.open().update(&UpdateOptions::default()).unwrap();
    assert!(!restored.has_failures(), "{restored:?}");
    assert_eq!(replica.read("report.txt"), secret_bytes);
    assert!(
        restored.restored.contains(&"report".to_owned()),
        "expected report in restored list: {restored:?}"
    );
    assert!(
        !replica.root.join("report-ran").exists(),
        "report should restore via dependency-possession DEK wrap rather than re-running"
    );
}

#[test]
fn core_invariants_reproduce_mismatch_symlink_rejection_env_locator_and_readonly_diff() {
    let repo = Repo::new();
    repo.write("external.txt", "original\n");
    repo.write(
        "fetched.txt.evid",
        &format!(
            "\"$schema\" = \"{EVID_SCHEMA_URL}\"\n\
id = \"fetched\"\n\
visibility = \"public\"\n\
\n\
[evidence]\n\
by = \"fetch\"\n\
\n\
[commands.fetch]\n\
run = [\"cp\", \"external.txt\", \"{{output}}\"]\n"
        ),
    );
    let first = repo.open().update(&UpdateOptions::default()).unwrap();
    assert!(!first.has_failures(), "{first:?}");
    assert_eq!(repo.read("fetched.txt"), "original\n");

    // 1. Reproduce matches before external change, mismatches after external change,
    //    and never mutates the worktree subject.
    let ok = repo.open().reproduce(&["fetched".into()]).unwrap();
    assert_eq!(ok.results.len(), 1);
    assert!(!ok.has_mismatches());
    assert!(ok.all_reproduced());
    assert!(matches!(
        ok.results[0].status,
        evidence::Reproducibility::Reproduced { .. }
    ));

    repo.write("external.txt", "tampered\n");
    let mismatch = repo.open().reproduce(&["fetched".into()]).unwrap();
    assert_eq!(mismatch.results.len(), 1);
    assert!(mismatch.has_mismatches());
    assert!(!mismatch.all_reproduced());
    assert!(matches!(
        mismatch.results[0].status,
        evidence::Reproducibility::Mismatch { .. }
    ));
    assert_eq!(repo.read("fetched.txt"), "original\n");

    // 1b. Reproduction lifecycle uses recorded locator and rejects symlink outputs.
    repo.write("acq_src.txt", "acquired-v1\n");
    repo.write(
        "acq.txt.evid",
        &format!(
            "\"$schema\" = \"{EVID_SCHEMA_URL}\"\n\
id = \"acq\"\n\
visibility = \"public\"\n\
\n\
[evidence]\n\
by = \"pull\"\n\
\n\
[commands.pull]\n\
run = [\"cp\", \"acq_src.txt\", \"{{output}}\"]\n\
\n\
[commands.pull.reproduce]\n\
locate = {{ src = \"acq_src.txt\" }}\n\
run = [\"cp\", \"{{locate.src}}\", \"{{output}}\"]\n"
        ),
    );
    let acq_up = repo
        .open()
        .update(&UpdateOptions {
            targets: vec!["acq".into()],
            ..Default::default()
        })
        .unwrap();
    assert!(!acq_up.has_failures(), "{acq_up:?}");
    let acq_repro = repo.open().reproduce(&["acq".into()]).unwrap();
    assert!(acq_repro.all_reproduced(), "{acq_repro:?}");

    repo.write(
        "acq_sym.txt.evid",
        &format!(
            "\"$schema\" = \"{EVID_SCHEMA_URL}\"\n\
id = \"acq_sym\"\n\
visibility = \"public\"\n\
\n\
[evidence]\n\
by = \"pull\"\n\
\n\
[commands.pull]\n\
run = [\"cp\", \"acq_src.txt\", \"{{output}}\"]\n\
\n\
[commands.pull.reproduce]\n\
locate = {{ src = \"acq_src.txt\" }}\n\
run = [\"ln\", \"-s\", \"{{root}}/acq_src.txt\", \"{{output}}\"]\n"
        ),
    );
    let sym_up = repo
        .open()
        .update(&UpdateOptions {
            targets: vec!["acq_sym".into()],
            ..Default::default()
        })
        .unwrap();
    assert!(!sym_up.has_failures(), "{sym_up:?}");
    let sym_repro = repo.open().reproduce(&["acq_sym".into()]).unwrap();
    assert!(
        matches!(
            &sym_repro.results[0].status,
            evidence::Reproducibility::NonReproducible { reason } if reason.contains("non-symlink")
        ),
        "{sym_repro:?}"
    );

    // 2. Symlink output is rejected before adoption.
    repo.write(
        "linkout.txt.evid",
        &format!(
            "\"$schema\" = \"{EVID_SCHEMA_URL}\"\n\
id = \"linkout\"\n\
\n\
[evidence]\n\
by = \"make\"\n\
\n\
[commands.make]\n\
run = [\"ln\", \"-s\", \"external.txt\", \"{{output}}\"]\n"
        ),
    );
    let sym = repo
        .open()
        .update(&UpdateOptions {
            targets: vec!["linkout".into()],
            ..Default::default()
        })
        .unwrap();
    assert!(sym.has_failures(), "{sym:?}");
    assert!(
        sym.runs[0]
            .message
            .as_deref()
            .unwrap_or_default()
            .contains("symbolic link"),
        "{sym:?}"
    );
    assert!(!repo.root.join("linkout.txt").exists());

    // 3. {env.NAME} in LocatorValue::Command is rejected at parse/validation time.
    let parsed = evidence::format::parse(
        &format!(
            "\"$schema\" = \"{EVID_SCHEMA_URL}\"\n\
id = \"envloc\"\n\
[evidence]\n\
by = \"fetch\"\n\
[commands.fetch]\n\
run = [\"printf\", \"x\"]\n\
stdout = true\n\
[commands.fetch.reproduce]\n\
locate = {{ secret = [\"printf\", \"{{env.SECRET}}\"] }}\n"
        ),
        std::path::Path::new("envloc.txt.evid"),
    );
    assert!(
        parsed
            .diagnostics
            .iter()
            .any(|d| d.message.contains("env") || d.code == "placeholder"),
        "{:?}",
        parsed.diagnostics
    );

    // 4. version_diff is strictly read-only and does not create files under .evidence/.
    repo.write("external.txt", "second\n");
    repo.open()
        .update(&UpdateOptions {
            targets: vec!["fetched".into()],
            force: true,
            ..Default::default()
        })
        .unwrap();
    let log = repo.open().version_log("fetched", None, false).unwrap();
    assert!(log.len() >= 2);
    let mut meta_before = Vec::new();
    collect_paths(&repo.root.join(".evidence"), &mut meta_before);
    meta_before.sort();
    let diff = repo
        .open()
        .version_diff(
            &format!("fetched@{}", log.last().unwrap().version),
            Some("fetched"),
        )
        .unwrap();
    assert!(diff.subject.is_some());
    let mut meta_after = Vec::new();
    collect_paths(&repo.root.join(".evidence"), &mut meta_after);
    meta_after.sort();
    assert_eq!(meta_before, meta_after);
}

#[test]
fn subject_schema_contract_gates_automated_and_manual_subjects() {
    let repo = Repo::new();
    repo.write(
        "item.schema.json",
        r#"{"type":"object","required":["count"],"properties":{"count":{"type":"integer"}}}"#,
    );
    // Automated command producing invalid JSON against declared schema is rejected before adoption.
    repo.write(
        "data.json.evid",
        &format!(
            "\"$schema\" = \"{EVID_SCHEMA_URL}\"\n\
id = \"data\"\n\
schema = \"item.schema.json\"\n\
visibility = \"public\"\n\
[evidence]\n\
by = \"gen\"\n\
[commands.gen]\n\
run = [\"printf\", \"{{{{\\\"count\\\": \\\"bad\\\"}}}}\"]\n\
stdout = true\n"
        ),
    );
    let bad = repo.open().update(&UpdateOptions::default()).unwrap();
    assert!(bad.has_failures(), "{bad:?}");
    assert!(
        bad.runs[0]
            .message
            .as_deref()
            .unwrap_or_default()
            .contains("schema"),
        "{bad:?}"
    );
    assert!(!repo.root.join("data.json").exists());

    // Valid output passes schema and is adopted.
    repo.write(
        "data.json.evid",
        &format!(
            "\"$schema\" = \"{EVID_SCHEMA_URL}\"\n\
id = \"data\"\n\
schema = \"item.schema.json\"\n\
visibility = \"public\"\n\
[evidence]\n\
by = \"gen\"\n\
[commands.gen]\n\
run = [\"printf\", \"{{{{\\\"count\\\": 42}}}}\"]\n\
stdout = true\n"
        ),
    );
    let ok = repo.open().update(&UpdateOptions::default()).unwrap();
    assert!(!ok.has_failures(), "{ok:?}");
    let p = repo.open();
    assert_eq!(p.status(p.get("data").unwrap()).currency, Currency::Ok);

    // Manual subject violating inline schema is reported as Broken in status.
    repo.write("manual.json", r#"{"count":"wrong"}"#);
    repo.write(
        "manual.json.evid",
        &format!(
            "\"$schema\" = \"{EVID_SCHEMA_URL}\"\n\
visibility = \"public\"\n\
[schema]\n\
type = \"object\"\n\
required = [\"count\"]\n\
[schema.properties.count]\n\
type = \"integer\"\n"
        ),
    );
    let p = repo.open();
    let manual = p.find("manual.json").unwrap();
    assert_eq!(p.status(manual).currency, Currency::Broken);
}

#[test]
fn omitted_ids_use_path_references_and_preserve_ledger_id_across_move() {
    let repo = Repo::new();
    repo.write("raw.txt", "hello\n");
    repo.write(
        "raw.txt.evid",
        &format!("\"$schema\" = \"{EVID_SCHEMA_URL}\"\nvisibility = \"public\"\n"),
    );
    repo.write("summary.md", "Summary of hello\n");
    repo.write(
        "summary.md.evid",
        &format!(
            "\"$schema\" = \"{EVID_SCHEMA_URL}\"\n\
visibility = \"public\"\n\
[evidence]\n\
from = \"./raw.txt\"\n"
        ),
    );
    // Read-only status works without writing to `.evidence/`.
    let p = repo.open();
    let raw = p.find("raw.txt").unwrap();
    let summary = p.find("summary.md").unwrap();
    assert_eq!(summary.edges().len(), 1);
    assert_eq!(summary.edges()[0].id, raw.id);

    // First write issues permanent opaque Ledger IDs.
    repo.open()
        .pin(&PinOptions {
            targets: vec!["summary.md".into()],
            ..Default::default()
        })
        .unwrap();
    let p = repo.open();
    let raw_id = p.find("raw.txt").unwrap().id.clone();
    assert!(
        raw_id.starts_with("ev_") && !raw_id.starts_with("ev_new_"),
        "{raw_id}"
    );

    // Moving `raw.txt` + `raw.txt.evid` into a subdirectory preserves its Ledger ID!
    fs::create_dir_all(repo.root.join("archive")).unwrap();
    fs::rename(repo.root.join("raw.txt"), repo.root.join("archive/raw.txt")).unwrap();
    fs::rename(
        repo.root.join("raw.txt.evid"),
        repo.root.join("archive/raw.txt.evid"),
    )
    .unwrap();
    let p = repo.open();
    let moved = p.find("archive/raw.txt").unwrap();
    assert_eq!(moved.id, raw_id);
}

fn collect_paths(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_paths(&path, out);
            }
            out.push(path);
        }
    }
}

fn evid(body: &str) -> String {
    format!("\"$schema\" = \"{EVID_SCHEMA_URL}\"\n{body}")
}

/// A template that renders one public note per item of `input`, keyed by `/key`.
fn note_template(input: &str) -> String {
    evid(&format!(
        r#"id = "${{/name}}"
subject = "${{/name}}.txt"
visibility = "public"

[each]
from = "{input}"
key = "/key"

[evidence]
by = "write"

[commands.write]
run = ["echo", "${{/name}}"]
stdout = true
"#
    ))
}

fn item(key: &str, name: &str) -> serde_json::Value {
    serde_json::json!({"key": key, "name": name})
}

#[test]
fn templates_follow_an_adopted_input_in_one_update() {
    let repo = Repo::new();
    let public = "visibility = \"public\"\n";
    repo.write("source.json.evid", &evid(public));
    repo.write(
        "items.json.evid",
        &evid(&format!("{public}[evidence]\nby = \"copy\"\nfrom = \"./source.json\"\n[commands.copy]\nrun = [\"cp\", \"{{input}}\", \"{{output}}\"]\n")),
    );
    repo.write("notes.evid", &note_template("./items.json"));
    repo.write(
        "source.json",
        &serde_json::json!([item("one", "a"), item("two", "b")]).to_string(),
    );
    repo.write("summary.txt.evid", &evid(&format!("{public}[evidence]\nby = \"copy\"\nfrom = \"b\"\n[commands.copy]\nrun = [\"cp\", \"{{input}}\", \"{{output}}\"]\n")));
    let mut project = repo.open();
    let update = |p: &mut Project| {
        let report = p.update(&UpdateOptions::default()).unwrap();
        assert!(!report.needs_attention(), "{report:?}");
        report
    };
    update(&mut project);
    assert_eq!(repo.read("summary.txt"), "b\n");
    let a = project.find("a").unwrap().id.clone();
    let b = project.find("b").unwrap().id.clone();
    let template = project.template("notes.evid").unwrap().id.clone();
    let first = project.show(project.find("b").unwrap()).derivation.unwrap();
    assert_eq!(first.key, "two");
    assert_eq!(first.template, template);
    assert_eq!(first.input, project.find("items.json").unwrap().id);
    let member = project.find("b").unwrap();
    assert!(member.definition_path().is_none());
    assert_eq!(member.evid_path, repo.root.join("notes.evid"));
    let mut files = Vec::new();
    collect_paths(&repo.root, &mut files);
    assert!(
        !files.iter().any(|f| f.to_string_lossy().contains(".ev_d_")),
        "{files:?}"
    );
    let before = project.version_log("b", None, false).unwrap()[0].version;
    assert!(project.reproduce(&["b".into()]).unwrap().all_reproduced());
    assert!(update(&mut project).runs.is_empty());
    repo.write(
        "source.json",
        &serde_json::json!([item("two", "b"), item("three", "c")]).to_string(),
    );
    let report = update(&mut project);
    assert!(project.find("a").is_err());
    assert_eq!(repo.read("a.txt"), "a\n");
    assert_eq!(repo.read("c.txt"), "c\n");
    assert_eq!(project.find("b").unwrap().id, b);
    assert!(!report.runs.iter().any(|r| r.id == b));
    assert_eq!(
        project.version_log(&b, None, false).unwrap()[0].version,
        before
    );
    assert_ne!(
        project.find("b").unwrap().derivation().unwrap().snapshot,
        first.snapshot
    );
    assert!(
        project.version_log(&a, None, false).unwrap()[0]
            .record
            .deleted
    );
    assert!(update(&mut project).runs.is_empty());
    repo.write(
        "source.json",
        &serde_json::json!([item("one", "a"), item("two", "b")]).to_string(),
    );
    update(&mut project);
    assert_eq!(project.find("a").unwrap().id, a);
}

#[test]
fn editing_the_input_definition_or_template_wording_keeps_member_histories() {
    let repo = Repo::new();
    let input = "visibility = \"public\"\n[meta]\ntitle = \"Inventory\"\n";
    repo.write("items.json.evid", &evid(input));
    repo.write(
        "items.json",
        &serde_json::json!([item("one", "a")]).to_string(),
    );
    repo.write("notes.evid", &note_template("./items.json"));
    let mut project = repo.open();
    let report = project.update(&UpdateOptions::default()).unwrap();
    assert!(!report.needs_attention(), "{report:?}");
    let a = project.find("a").unwrap().id.clone();
    let template = project.template("notes.evid").unwrap().id.clone();
    let member_history = project.version_log(&a, None, false).unwrap().len();
    let template_history = project.version_log(&template, None, false).unwrap().len();

    // The input's own definition says nothing about the members.
    repo.write(
        "items.json.evid",
        &evid(&input.replace("Inventory", "Repositories")),
    );
    // A comment changes the template document but not what it renders.
    repo.write(
        "notes.evid",
        &format!("# One note per item.\n{}", note_template("./items.json")),
    );
    let mut project = repo.open();
    let report = project.update(&UpdateOptions::default()).unwrap();
    assert!(!report.needs_attention(), "{report:?}");
    assert!(report.runs.is_empty(), "{report:?}");
    assert_eq!(project.find("a").unwrap().id, a);
    assert_eq!(
        project.version_log(&a, None, false).unwrap().len(),
        member_history
    );
    assert_eq!(
        project.version_log(&template, None, false).unwrap().len(),
        template_history + 1
    );
}

#[test]
fn an_invalid_evaluation_never_retires_previously_adopted_members() {
    let repo = Repo::new();
    repo.write("list.json.evid", &evid(""));
    repo.write(
        "notes.evid",
        &evid("subject = \"${/subject}\"\n[each]\nfrom = \"./list.json\"\nkey = \"/key\"\n"),
    );
    repo.write("list.json", r#"[{"key":"first","subject":"note.txt"}]"#);
    repo.write("note.txt", "one");
    let mut project = repo.open();
    let first = project.update(&UpdateOptions::default()).unwrap();
    assert!(!first.needs_attention(), "{first:?}");
    let id = project.find("note.txt").unwrap().id.clone();
    repo.write(
        "list.json",
        r#"[{"key":"first","subject":"note.txt"},{"key":"first","subject":"other.txt"}]"#,
    );
    let report = project.update(&UpdateOptions::default()).unwrap();
    assert!(report.diagnostics.iter().any(|d| d.code == "template"));
    assert!(
        !project.version_log(&id, None, false).unwrap()[0]
            .record
            .deleted
    );
    repo.write("list.json", r#"[{"key":"first","subject":"note.txt"}]"#);
    project.update(&UpdateOptions::default()).unwrap();
    assert_eq!(project.find("note.txt").unwrap().id, id);
}

#[test]
fn template_members_sync_without_writing_definitions() {
    let author = Repo::new();
    author.write(
        "rules.json.evid",
        &evid("id = \"rules\"\nvisibility = \"public\"\n"),
    );
    author.write(
        "rules.json",
        &serde_json::json!([item("n", "note")]).to_string(),
    );
    author.write("notes.evid", &note_template("rules"));
    let mut project = author.open();
    project
        .pin(&PinOptions {
            targets: vec!["rules".into()],
            ..Default::default()
        })
        .unwrap();
    let update = project.update(&UpdateOptions::default()).unwrap();
    assert!(!update.needs_attention(), "{update:?}");
    let dst = tempfile::tempdir().unwrap();
    let (root, report) = evidence::clone_peer(
        dst.path(),
        author.root.to_str().unwrap(),
        Some(std::path::Path::new("peer")),
    )
    .unwrap();
    assert!(!report.needs_attention(), "{report:?}");
    let peer = Project::open(&root).unwrap();
    assert_eq!(
        fs::read_to_string(root.join("notes.evid")).unwrap(),
        author.read("notes.evid")
    );
    let note = peer.find("note").unwrap();
    assert_eq!(note.id, project.find("note").unwrap().id);
    assert_eq!(fs::read_to_string(&note.subject_path).unwrap(), "note\n");
    assert!(note.definition_path().is_none());
    assert!(peer.version_diff("note", None).unwrap().changes.is_empty());
    let id = note.id.clone();
    author.write("rules.json", "[]");
    project
        .pin(&PinOptions {
            targets: vec!["rules".into()],
            ..Default::default()
        })
        .unwrap();
    project.update(&UpdateOptions::default()).unwrap();
    let mut peer = Project::open(&root).unwrap();
    let report = peer.update(&UpdateOptions::default()).unwrap();
    assert!(!report.needs_attention(), "{report:?}");
    assert!(peer.find("note").is_err());
    assert!(
        peer.version_log(&id, None, false).unwrap()[0]
            .record
            .deleted
    );
    assert_eq!(fs::read_to_string(root.join("note.txt")).unwrap(), "note\n");
}

#[test]
fn removing_a_template_retires_its_members_and_keeps_their_subjects() {
    let repo = Repo::new();
    repo.write("items.json.evid", &evid("visibility = \"public\"\n"));
    repo.write(
        "items.json",
        &serde_json::json!([item("one", "a")]).to_string(),
    );
    repo.write("notes.evid", &note_template("./items.json"));
    let mut project = repo.open();
    let report = project.update(&UpdateOptions::default()).unwrap();
    assert!(!report.needs_attention(), "{report:?}");
    let a = project.find("a").unwrap().id.clone();
    let template = project.template("notes.evid").unwrap().id.clone();
    fs::remove_file(repo.root.join("notes.evid")).unwrap();
    let mut project = repo.open();
    let report = project.update(&UpdateOptions::default()).unwrap();
    assert!(!report.needs_attention(), "{report:?}");
    assert!(project.find("a").is_err());
    for id in [&a, &template] {
        assert!(
            project.version_log(id, None, false).unwrap()[0]
                .record
                .deleted
        );
    }
    assert_eq!(repo.read("a.txt"), "a\n");
}

#[test]
fn a_member_checks_its_template_and_input_before_adopting_its_output() {
    for edited in ["rules.json", "out.evid"] {
        let repo = Repo::new();
        repo.write("rules.json.evid", &evid(""));
        repo.write("rules.json", r#"[{"key":"one"}]"#);
        repo.write(
            "out.evid",
            &evid(&format!(
                r#"subject = "out-${{/key}}.txt"
[each]
from = "./rules.json"
key = "/key"
[evidence]
by = "write"
[commands.write]
run = ["sh", "-c", "echo '# edited' >> \"$1\"; echo result", "sh", "{{dir}}/{edited}"]
stdout = true
"#
            )),
        );
        let report = repo.open().update(&UpdateOptions::default()).unwrap();
        assert!(
            report.runs[0]
                .message
                .as_deref()
                .unwrap()
                .contains("changed during the run"),
            "{edited}: {report:?}"
        );
        assert!(!repo.root.join("out-one.txt").exists());
    }
}

#[test]
fn a_confidential_input_protects_its_members_and_rejects_public_definitions() {
    let repo = Repo::new();
    repo.write("rules.json.evid", &evid("visibility = \"confidential\"\n"));
    repo.write("rules.json", r#"[{"key":"private-key"}]"#);
    let template = r#"subject = "out.txt"
[each]
from = "./rules.json"
key = "/key"
[evidence]
by = "write"
[commands.write]
run = ["echo", "private contents"]
stdout = true
"#;
    repo.write("out.evid", &evid(template));
    let mut project = repo.open();
    let report = project.update(&UpdateOptions::default()).unwrap();
    assert!(!report.needs_attention(), "{report:?}");
    let knowledge = project.find("out.txt").unwrap();
    assert_eq!(
        knowledge.state().content.unwrap().storage,
        evidence::SnapshotStorage::Encrypted
    );
    let history = project.version_log(&knowledge.id, None, false).unwrap();
    let stored = history[0].record.derivation.as_ref().unwrap();
    assert_eq!(stored.key, "private-key");
    repo.write(
        "out.evid",
        &evid(&format!("visibility = \"public\"\n{template}")),
    );
    let mut project = repo.open();
    let report = project.update(&UpdateOptions::default()).unwrap();
    assert!(report.diagnostics.iter().any(|d| d.code == "template"));
    assert!(report.runs.is_empty());
}

#[test]
fn an_extension_can_record_against_a_new_member_before_the_first_update() {
    let repo = Repo::new();
    repo.write("rules.json.evid", &evid("visibility = \"public\"\n"));
    repo.write("rules.json", r#"[{"key":"stable","name":"article"}]"#);
    repo.write(
        "notes.evid",
        &evid("id = \"${/name}\"\nsubject = \"note.txt\"\nvisibility = \"public\"\n[each]\nfrom = \"./rules.json\"\nkey = \"/key\"\n"),
    );
    repo.write("note.txt", "a fact");
    let mut project = repo.open();
    let source = project
        .record(|tx| {
            let source = tx.get("article").unwrap().derivation().unwrap().clone();
            let input = tx.freeze_subject("article")?;
            tx.record_derived(
                "test",
                BTreeSet::from(["article".to_owned()]),
                b"a report",
                vec![input],
            )?;
            Ok(source)
        })
        .unwrap();
    let project = repo.open();
    let knowledge = project.find("article").unwrap();
    assert_eq!(knowledge.derivation(), Some(&source));
    let records = project.version_log("article", None, false).unwrap();
    assert!(records[0].record.derived.contains_key("test"));
    assert!(project.find(&source.input).is_ok());
    assert_eq!(
        project.template(&source.template).unwrap().rel,
        "notes.evid"
    );
}

#[test]
fn an_inventory_derives_members_directly_and_atomically() {
    let repo = Repo::new();
    repo.write("source.json.evid", &evid(""));
    repo.write(
        "repos.json.evid",
        &evid("[evidence]\nby = \"fetch\"\nfrom = \"./source.json\"\n[commands.fetch]\nrun = [\"cp\", \"{input}\", \"{output}\"]\n"),
    );
    repo.write(
        "checkouts.evid",
        &evid(
            r#"subject = "repos/${/id}.txt"

[each]
from = "./repos.json#json:/repositories"
key = "/id"

[evidence]
by = "write"

[commands.write]
run = ["echo", "${/url}"]
stdout = true
"#,
        ),
    );
    let fetch = |items: serde_json::Value| {
        repo.write(
            "source.json",
            &serde_json::json!({"repositories": items}).to_string(),
        );
    };
    let alpha = serde_json::json!({"id":42, "url":"A"});
    let beta = serde_json::json!({"id":"73", "url":"B {output} ${/url}"});
    let gamma = serde_json::json!({"id":88, "url":"C"});
    fetch(serde_json::json!([alpha, beta]));
    let mut project = repo.open();
    let first = project.update(&UpdateOptions::default()).unwrap();
    assert!(!first.needs_attention(), "{first:?}");
    let a = project.find("repos/42.txt").unwrap().id.clone();
    let b = project.find("repos/73.txt").unwrap().id.clone();
    let initial = project.version_log(&b, None, false).unwrap()[0].version;
    let knowledge = project.find(&b).unwrap();
    let origin = knowledge.derivation().unwrap();
    assert_eq!(origin.key, "73");
    assert_eq!(origin.input, project.find("repos.json").unwrap().id);
    assert_eq!(
        origin.template,
        project.template("checkouts.evid").unwrap().id
    );
    assert!(knowledge.definition_path().is_none());
    assert_eq!(repo.read("repos/73.txt"), "B {output} ${/url}\n");
    assert_eq!(project.select(&["checkouts.evid".into()]).unwrap().len(), 2);

    fetch(serde_json::json!([gamma, beta]));
    let second = project.update(&UpdateOptions::default()).unwrap();
    assert!(!second.needs_attention(), "{second:?}");
    assert!(!second.runs.iter().any(|run| run.id == b));
    assert_eq!(
        project.version_log(&b, None, false).unwrap()[0].version,
        initial
    );
    assert_eq!(repo.read("repos/88.txt"), "C\n");
    assert!(project.find(&a).is_err());
    assert_eq!(repo.read("repos/42.txt"), "A\n");

    for bad in [
        serde_json::json!([alpha, alpha]),
        serde_json::json!([{"id":42}]),
    ] {
        fetch(bad);
        let failed = project.update(&UpdateOptions::default()).unwrap();
        assert!(failed.has_failures(), "{failed:?}");
        assert!(project.find("repos/88.txt").is_ok());
        assert!(project.find(&a).is_err());
    }
    fetch(serde_json::json!([]));
    assert!(
        !project
            .update(&UpdateOptions::default())
            .unwrap()
            .needs_attention()
    );
    assert!(project.find(&b).is_err());
    fetch(serde_json::json!([alpha]));
    assert!(
        !project
            .update(&UpdateOptions::default())
            .unwrap()
            .needs_attention()
    );
    assert_eq!(project.find("repos/42.txt").unwrap().id, a);
}

#[test]
fn an_item_reader_receives_bytes_and_recorded_members_outlive_it() {
    struct Bytes;
    impl evidence::ItemReader for Bytes {
        fn items(&self, input: &[u8]) -> Result<Vec<(String, serde_json::Value)>, String> {
            Ok(input
                .iter()
                .map(|byte| (byte.to_string(), serde_json::json!({ "byte": byte })))
                .collect())
        }
    }
    let repo = Repo::new();
    repo.write("bytes.bin.evid", &evid(""));
    repo.write(
        "bytes.evid",
        &evid(
            r#"subject = "${/byte}.txt"
[each]
from = "./bytes.bin"
by = "example/bytes-v1"
[evidence]
by = "emit"
[commands.emit]
run = ["echo", "${/byte}"]
stdout = true
"#,
        ),
    );
    fs::write(repo.root.join("bytes.bin"), [255u8]).unwrap();
    let mut readers = evidence::ItemReaders::default();
    readers.register("example/bytes-v1", Bytes).unwrap();
    let mut project = Project::open_with_readers(&repo.root, &readers).unwrap();
    let report = project.update(&UpdateOptions::default()).unwrap();
    assert!(!report.needs_attention(), "{report:?}");
    let knowledge = project.find("255.txt").unwrap();
    let id = knowledge.id.clone();
    let origin = knowledge.derivation().cloned();
    assert_eq!(repo.read("255.txt"), "255\n");

    fs::write(repo.root.join("bytes.bin"), [254u8]).unwrap();
    let mut unregistered = repo.open();
    let report = unregistered.update(&UpdateOptions::default()).unwrap();
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.message.contains("is not registered"))
    );
    assert!(report.runs.is_empty());
    assert_eq!(
        unregistered.find(&id).unwrap().derivation(),
        origin.as_ref()
    );
    assert!(
        !unregistered.version_log(&id, None, false).unwrap()[0]
            .record
            .deleted
    );
    assert!(!repo.root.join("254.txt").exists());

    let report = project.update(&UpdateOptions::default()).unwrap();
    assert!(!report.needs_attention(), "{report:?}");
    assert!(project.find(&id).is_err());
    assert_eq!(repo.read("254.txt"), "254\n");
}

#[test]
fn a_template_can_read_a_member_rendered_by_another_template() {
    let repo = Repo::new();
    repo.write("repos.json.evid", &evid(""));
    repo.write(
        "repos.evid",
        &evid("subject = \"${/repo}.json\"\n[each]\nfrom = \"./repos.json\"\nkey = \"/repo\"\n"),
    );
    repo.write(
        "packages.evid",
        &evid("subject = \"${/package}.txt\"\n[each]\nfrom = \"./example.json\"\nkey = \"/package\"\n"),
    );
    repo.write("repos.json", r#"[{"repo":"example"}]"#);
    repo.write("example.json", r#"[{"package":"core"}]"#);
    repo.write("core.txt", "package");
    let mut project = repo.open();
    let result = project.update(&UpdateOptions::default()).unwrap();
    assert!(!result.needs_attention(), "{result:?}");
    let package = project.find("core.txt").unwrap();
    assert_eq!(
        package.derivation().unwrap().input,
        project.find("example.json").unwrap().id
    );
}

#[test]
fn placeholders_supply_enumerated_and_typed_values() {
    let repo = Repo::new();
    repo.write("items.json.evid", &evid("visibility = \"public\"\n"));
    repo.write(
        "notes.evid",
        &evid(
            r#"id = "note.${/key}"
subject = "${/key}.out"
format = "${/format}"
visibility = "${/visibility}"

[each]
from = "./items.json"
key = "/key"

[evidence]
by = "write"

[commands.write]
run = ["echo", "${/n}"]
stdout = "${/capture}"
"#,
        ),
    );
    let note = |key: &str, visibility: &str| serde_json::json!({"key": key, "format": "text", "visibility": visibility, "capture": true, "n": 7});
    repo.write(
        "items.json",
        &serde_json::json!([note("a", "local"), note("b", "public")]).to_string(),
    );
    let mut project = repo.open();
    assert!(
        !project
            .problems()
            .iter()
            .any(evidence::format::Diagnostic::is_error),
        "{:?}",
        project.problems()
    );
    let report = project.update(&UpdateOptions::default()).unwrap();
    assert!(!report.needs_attention(), "{report:?}");
    let a = project.find("note.a").unwrap().definition.clone();
    assert_eq!(a.visibility, Some(VisibilityPolicy::Local));
    assert_eq!(a.format, Some(Format::Text));
    assert!(a.commands["write"].stdout);
    assert_eq!(
        project.find("note.b").unwrap().definition.visibility,
        Some(VisibilityPolicy::Public)
    );
    // Numbers stay text where the definition expects text.
    assert_eq!(repo.read("b.out"), "7\n");
    let b = project.find("note.b").unwrap().id.clone();

    repo.write(
        "items.json",
        &serde_json::json!([note("a", "local"), note("b", "secret")]).to_string(),
    );
    let report = project.update(&UpdateOptions::default()).unwrap();
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == "template" && d.message.contains("item `b`")),
        "{report:?}"
    );
    repo.write(
        "items.json",
        &serde_json::json!([note("a", "local"), note("b", "public")]).to_string(),
    );
    let report = project.update(&UpdateOptions::default()).unwrap();
    assert!(!report.needs_attention(), "{report:?}");
    assert_eq!(project.find("note.b").unwrap().id, b);
}

#[test]
fn template_documents_are_checked_before_any_item_exists() {
    let repo = Repo::new();
    repo.write("items.json.evid", &evid(""));
    for (name, body, problem) in [
        (
            "no-key.evid",
            "subject = \"${/k}\"\n[each]\nfrom = \"./items.json\"\n",
            "exactly one",
        ),
        (
            "no-subject.evid",
            "[each]\nfrom = \"./items.json\"\nkey = \"/k\"\n",
            "explicit `subject`",
        ),
        (
            "bad-command.evid",
            "subject = \"${/k}\"\n[each]\nfrom = \"./items.json\"\nkey = \"/k\"\n[evidence]\nby = \"missing\"\n",
            "unknown command",
        ),
        (
            "typed.evid",
            "subject = \"${/k}\"\nvisibility = \"${/v}\"\nformat = \"plain\"\n[each]\nfrom = \"./items.json\"\nkey = \"/k\"\n",
            "unknown variant `plain`",
        ),
        (
            "selector.evid",
            "subject = \"${/k}\"\n[each]\nfrom = \"./items.json#heading:Items\"\nkey = \"/k\"\n",
            "`json:` selector",
        ),
    ] {
        repo.write(name, &evid(body));
        let project = repo.open();
        assert!(
            project
                .problems()
                .iter()
                .any(|d| d.file.as_deref() == Some(std::path::Path::new(name))
                    && d.message.contains(problem)),
            "{name}: {:?}",
            project.problems()
        );
        fs::remove_file(repo.root.join(name)).unwrap();
    }
}
