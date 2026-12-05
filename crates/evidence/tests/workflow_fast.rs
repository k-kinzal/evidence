//! Fast, broad in-process contract suite exercising the core lifecycle end-to-end
//! without spawning CLI subprocesses or waiting on wall-clock sleeps.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use evidence::distributed::SyncOptions;
use evidence::format::RefVersion;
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

#[test]
fn end_to_end_graph_freshness_update_pin_branch_merge_and_confidential_sync() {
    // 1. Editable source + produced derivative + authored document with claim citations
    let author = Repo::new();
    author.write("source.txt", "alpha\n");
    author.write(
        "source.txt.evid",
        "version = 2\nid = \"source\"\n[storage]\nencryption = false\n",
    );
    author.write(
        "derived.txt.evid",
        r#"version = 2
id = "derived"
[storage]
encryption = false

[[productions]]
name = "copy"
writes = ["subject"]
inputs = ["source"]
run = ["cp", "{input.source}", "{output}"]
"#,
    );
    author.write("note.md", "# Summary\nBased on alpha.\n");
    author.write(
        "note.md.evid",
        r#"version = 2
id = "note"
[storage]
encryption = false

[[claims]]
id = "c1"
select = { lines = "2" }
evidence = ["derived"]
"#,
    );

    let report = author.open().update(&UpdateOptions::default()).unwrap();
    assert!(!report.has_failures(), "{report:?}");
    assert_eq!(author.read("derived.txt"), "alpha\n");

    // Claim is unpinned -> stale; after pinning -> ok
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

    // 2b. Knowledge Reproducibility: re-execute derived production in isolation & verify content ID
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

    // 3. Branching, concurrent edit, merge & conflict resolution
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
    let issues = author.open().merge_branch("topic").unwrap();
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(author.read("source.txt"), "topic-edit\n");

    // 4. Confidential propagation & possession-based sharing across peers
    author.write(
        "secret.txt",
        "classified-high-entropy-input-material-0123456789\n",
    );
    author.write(
        "secret.txt.evid",
        "version = 2\nid = \"secret\"\n[storage]\nencryption = true\n",
    );
    author.write(
        "report.txt.evid",
        r#"version = 2
id = "report"
[storage]
grant = "high_entropy_inputs"

[[productions]]
name = "summarize"
writes = ["subject"]
inputs = ["secret"]
run = ["cp", "{input.secret}", "{output}"]
"#,
    );
    let report = author.open().update(&UpdateOptions::default()).unwrap();
    assert!(!report.has_failures(), "{report:?}");
    assert_eq!(
        author.read("report.txt"),
        "classified-high-entropy-input-material-0123456789\n"
    );

    // 5. Evaluation/derived record transaction using Core-vocabulary span selection & evaluation API
    let mut owners = BTreeSet::new();
    owners.insert("note".to_owned());
    let eval_bytes = br#"{"verdict":"supported"}"#;
    let stored = author
        .open()
        .record(|tx| {
            let note = tx.pair("note").unwrap();
            let claim = &note.file.claims[0];
            let (span, text) =
                tx.select_span("note", RefVersion::Current, None, Some(&claim.select))?;
            assert!(text.contains("Based on alpha"));
            let inputs = vec![span.version()];
            tx.record_evaluation("eval-fast", owners.clone(), eval_bytes, inputs)
        })
        .unwrap();
    assert!(stored.snapshot.to_string().starts_with("sha256:"));
    let evals = author.open().evaluations("note", "eval-fast").unwrap();
    assert_eq!(evals.len(), 1);
    assert_eq!(evals[0].bytes, eval_bytes);

    // 6. Sync to a peer without copying private key: public pair restores cleanly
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
}

#[test]
fn core_invariants_reproduce_mismatch_symlink_rejection_env_locator_and_readonly_diff() {
    let repo = Repo::new();
    repo.write("external.txt", "original\n");
    repo.write(
        "fetched.txt.evid",
        r#"version = 2
id = "fetched"
[storage]
encryption = false

[[productions]]
name = "fetch"
writes = ["subject"]
run = ["cp", "external.txt", "{output}"]
"#,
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

    // 1b. Acquisition reproduction uses recorded locator and rejects symlink outputs.
    repo.write("acq_src.txt", "acquired-v1\n");
    repo.write(
        "acq.txt.evid",
        r#"version = 2
id = "acq"
[storage]
encryption = false

[[productions]]
name = "pull"
acquisition = true
writes = ["subject"]
run = ["cp", "acq_src.txt", "{output}"]
locator = { src = "acq_src.txt" }
reconstruct = ["cp", "{locator.src}", "{output}"]
"#,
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
        r#"version = 2
id = "acq_sym"
[storage]
encryption = false

[[productions]]
name = "pull"
acquisition = true
writes = ["subject"]
run = ["cp", "acq_src.txt", "{output}"]
locator = { src = "acq_src.txt" }
reconstruct = ["ln", "-s", "{root}/acq_src.txt", "{output}"]
"#,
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
        r#"version = 2
id = "linkout"

[[productions]]
name = "make"
writes = ["subject"]
run = ["ln", "-s", "external.txt", "{output}"]
"#,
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
        r#"version = 2
id = "envloc"
[[productions]]
name = "fetch"
writes = ["subject"]
run = ["printf", "x"]
stdout = true
locator = { secret = ["printf", "{env.SECRET}"] }
"#,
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
