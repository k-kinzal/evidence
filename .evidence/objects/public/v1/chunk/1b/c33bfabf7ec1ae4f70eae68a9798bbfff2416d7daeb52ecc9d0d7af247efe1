//! Fast, broad in-process contract suite exercising the core lifecycle end-to-end
//! without spawning CLI subprocesses or waiting on wall-clock sleeps.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use evidence::distributed::SyncOptions;
use evidence::format::{EVID_SCHEMA_URL, RefVersion};
use evidence::{Health, PinOptions, Project, ReproductionOutcome, UpdateOptions};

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
    assert_eq!(p.status(p.pair("note").unwrap()).health, Health::Stale);
    author
        .open()
        .pin(&PinOptions {
            targets: vec!["note".into()],
            by: Some("tester".into()),
            dry_run: false,
        })
        .unwrap();
    let p = author.open();
    assert_eq!(p.status(p.pair("note").unwrap()).health, Health::Ok);

    // 2. Ground changes propagate through graph: source -> derived -> note
    author.write("source.txt", "beta\n");
    let p = author.open();
    assert_eq!(p.status(p.pair("derived").unwrap()).health, Health::Stale);
    let report = author.open().update(&UpdateOptions::default()).unwrap();
    assert!(!report.has_failures(), "{report:?}");
    assert_eq!(author.read("derived.txt"), "beta\n");
    let p = author.open();
    assert_eq!(p.status(p.pair("note").unwrap()).health, Health::Stale);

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
        matches!(
            repro.results[0].outcome,
            ReproductionOutcome::Reproduced { .. }
        ),
        "{repro:?}"
    );
    assert!(
        matches!(
            repro.results[1].outcome,
            ReproductionOutcome::NonReproducible { .. }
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
            let note = tx.pair("note").unwrap();
            let entry = note.file.citations()[0];
            let (span, text) =
                tx.select_span("note", RefVersion::Current, None, entry.at.as_ref())?;
            assert!(text.contains("Based on alpha"));
            let inputs = vec![span.version()];
            tx.record_evaluation("eval-fast", owners.clone(), eval_bytes, inputs)
        })
        .unwrap();
    assert!(stored.snapshot.to_string().starts_with("sha256:"));
    let evals = author.open().evaluations("note", "eval-fast").unwrap();
    assert_eq!(evals.len(), 1);
    assert_eq!(evals[0].bytes, eval_bytes);

    // 6. Sync to a peer without copying author's private key:
    //    (a) public pair restores cleanly over remote sync;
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
        ok.results[0].outcome,
        evidence::ReproductionOutcome::Reproduced { .. }
    ));

    repo.write("external.txt", "tampered\n");
    let mismatch = repo.open().reproduce(&["fetched".into()]).unwrap();
    assert_eq!(mismatch.results.len(), 1);
    assert!(mismatch.has_mismatches());
    assert!(!mismatch.all_reproduced());
    assert!(matches!(
        mismatch.results[0].outcome,
        evidence::ReproductionOutcome::Mismatch { .. }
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
            &sym_repro.results[0].outcome,
            evidence::ReproductionOutcome::NonReproducible { reason } if reason.contains("non-symlink")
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
    assert_eq!(p.status(p.pair("data").unwrap()).health, Health::Ok);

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
    assert_eq!(p.status(manual).health, Health::Broken);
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
