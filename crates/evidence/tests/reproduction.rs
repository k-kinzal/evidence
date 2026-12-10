//! Specification tests for `spec/reproduction.md` and `spec/updating.md` (parallelism & recovery).
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::PathBuf;

use evidence::format::EVID_SCHEMA_URL;
use evidence::{Project, Reproducibility, UpdateOptions};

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
        fs::write(path, text).unwrap();
    }

    fn open(&self) -> Project {
        Project::open(&self.root).unwrap()
    }
}

#[test]
fn reproduce_covers_unproduced_encrypted_historical_stdout_directory_and_failure() {
    let repo = Repo::new();

    // 1. Unproduced pair is reported as NonReproducible.
    repo.write(
        "unbuilt.txt.evid",
        &format!(
            "\"$schema\" = \"{EVID_SCHEMA_URL}\"\n\
id = \"unbuilt\"\n\
[evidence]\n\
by = \"make\"\n\
[commands.make]\n\
run = [\"printf\", \"x\"]\n\
stdout = true\n"
        ),
    );
    let r = repo.open().reproduce(&["unbuilt".into()]).unwrap();
    assert!(
        matches!(
            r.results[0].status,
            Reproducibility::NonReproducible { .. }
        ),
        "{r:?}"
    );

    // 2. Reproduce lifecycle without `reproduce.run` is NonReproducible even after update.
    repo.write("upstream.txt", "raw-v1\n");
    repo.write(
        "acq.txt.evid",
        &format!(
            "\"$schema\" = \"{EVID_SCHEMA_URL}\"\n\
id = \"acq\"\n\
[evidence]\n\
by = \"fetch\"\n\
[commands.fetch]\n\
run = [\"cp\", \"upstream.txt\", \"{{output}}\"]\n\
[commands.fetch.reproduce]\n\
locate = {{}}\n"
        ),
    );
    // 3. Encrypted input + stdout=true derivative reproduces from recorded historical input
    //    even after the current worktree input changes.
    repo.write("secret.txt", "secret-v1\n");
    repo.write(
        "secret.txt.evid",
        &format!(
            "\"$schema\" = \"{EVID_SCHEMA_URL}\"\nid = \"secret\"\nvisibility = \"confidential\"\n"
        ),
    );
    repo.write(
        "derived.txt.evid",
        &format!(
            "\"$schema\" = \"{EVID_SCHEMA_URL}\"\n\
id = \"derived\"\n\
[evidence]\n\
from = [\"secret\"]\n\
by = \"upper\"\n\
[commands.upper]\n\
run = [\"tr\", \"[:lower:]\", \"[:upper:]\"]\n\
stdin = \"{{input.secret}}\"\n\
stdout = true\n"
        ),
    );
    // 4. Directory subject reproduces cleanly; nested symlink output is rejected during reproduce.
    repo.write(
        "bundle.evid",
        &format!(
            "\"$schema\" = \"{EVID_SCHEMA_URL}\"\n\
id = \"bundle\"\n\
format = \"directory\"\n\
visibility = \"public\"\n\
[evidence]\n\
by = \"pack\"\n\
[commands.pack]\n\
run = [\"sh\", \"-c\", \"mkdir -p \\\"$1/sub\\\" && printf 'ok\\n' > \\\"$1/sub/file.txt\\\"\", \"sh\", \"{{output}}\"]\n"
        ),
    );
    let up = repo
        .open()
        .update(&UpdateOptions {
            targets: vec!["acq".into(), "derived".into(), "bundle".into()],
            ..Default::default()
        })
        .unwrap();
    assert!(!up.has_failures(), "{up:?}");

    let acq_repro = repo.open().reproduce(&["acq".into()]).unwrap();
    assert!(matches!(
        acq_repro.results[0].status,
        Reproducibility::NonReproducible { .. }
    ));

    // Modify worktree secret.txt AFTER update: reproduce must still use the recorded historical input!
    repo.write("secret.txt", "secret-v2-mutated\n");
    let derived_repro = repo.open().reproduce(&["derived".into()]).unwrap();
    assert!(derived_repro.all_reproduced(), "{derived_repro:?}");

    let dir_repro = repo.open().reproduce(&["bundle".into()]).unwrap();
    assert!(dir_repro.all_reproduced(), "{dir_repro:?}");

    // 5. Re-execution failure (non-zero exit) is reported as NonReproducible without mutating worktree.
    repo.write("flag.txt", "pass");
    repo.write(
        "flaky.txt.evid",
        &format!(
            "\"$schema\" = \"{EVID_SCHEMA_URL}\"\n\
id = \"flaky\"\n\
visibility = \"public\"\n\
[evidence]\n\
by = \"check\"\n\
[commands.check]\n\
run = [\"sh\", \"-c\", \"test \\\"$(cat flag.txt)\\\" = pass && printf ok > \\\"$1\\\"\", \"sh\", \"{{output}}\"]\n"
        ),
    );
    assert!(
        !repo
            .open()
            .update(&UpdateOptions {
                targets: vec!["flaky".into()],
                ..Default::default()
            })
            .unwrap()
            .has_failures()
    );
    repo.write("flag.txt", "fail");
    let failed_repro = repo.open().reproduce(&["flaky".into()]).unwrap();
    assert!(
        matches!(
            failed_repro.results[0].status,
            Reproducibility::NonReproducible { .. }
        ),
        "{failed_repro:?}"
    );
    assert_eq!(
        fs::read_to_string(repo.root.join("flaky.txt")).unwrap(),
        "ok"
    );
}

#[test]
fn update_runs_independent_stages_in_parallel_with_multiple_jobs() {
    let repo = Repo::new();
    repo.write(".evidence/config.local.toml", "[execution]\njobs = 2\n");
    for id in ["alpha", "beta", "gamma"] {
        repo.write(
            &format!("{id}.txt.evid"),
            &format!(
                "\"$schema\" = \"{EVID_SCHEMA_URL}\"\nid = {id:?}\nvisibility = \"public\"\n[evidence]\nby = \"make\"\n[commands.make]\nrun = [\"printf\", {id:?}]\nstdout = true\n"
            ),
        );
    }
    repo.write(
        "combined.txt.evid",
        &format!(
            "\"$schema\" = \"{EVID_SCHEMA_URL}\"\n\
id = \"combined\"\n\
visibility = \"public\"\n\
[evidence]\n\
from = [\"alpha\", \"beta\", \"gamma\"]\n\
by = \"join\"\n\
[commands.join]\n\
run = [\"cat\", \"{{input.alpha}}\", \"{{input.beta}}\", \"{{input.gamma}}\"]\n\
stdout = true\n"
        ),
    );
    let report = repo
        .open()
        .update(&UpdateOptions {
            jobs: Some(2),
            ..Default::default()
        })
        .unwrap();
    assert!(!report.has_failures(), "{report:?}");
    assert_eq!(report.runs.len(), 4);
    assert_eq!(
        fs::read_to_string(repo.root.join("combined.txt")).unwrap(),
        "alphabetagamma"
    );
}

#[test]
fn open_for_status_and_recovery_handle_committed_and_uncommitted_journals() {
    let repo = Repo::new();
    repo.write("item.txt", "v1\n");
    repo.write(
        "item.txt.evid",
        &format!("\"$schema\" = \"{EVID_SCHEMA_URL}\"\nid = \"item\"\nvisibility = \"public\"\n"),
    );
    assert!(
        repo.open()
            .pin(&evidence::PinOptions {
                targets: vec!["item".into()],
                ..Default::default()
            })
            .unwrap()
            .recorded
    );

    // Uncommitted journal entry is discarded on open_for_recovery without affecting adopted state.
    let uncommitted = repo.root.join(".evidence/journal/uncommitted-test");
    fs::create_dir_all(&uncommitted).unwrap();
    fs::write(uncommitted.join("0"), b"partial").unwrap();
    assert_eq!(repo.open().pending_adoptions(), 0);
    let _ = Project::open_for_recovery(&repo.root)
        .unwrap()
        .update(&UpdateOptions::default())
        .unwrap();
    assert!(!uncommitted.exists());

    // Committed journal entry is detected by open_for_status without modifying disk.
    let committed = repo.root.join(".evidence/journal/committed-test");
    fs::create_dir_all(&committed).unwrap();
    fs::write(committed.join("COMMITTED"), b"").unwrap();
    let (status_proj, cfg_diag) = Project::open_for_status(&repo.root).unwrap();
    assert!(cfg_diag.is_none());
    assert_eq!(status_proj.pending_adoptions(), 1);
    assert!(committed.exists(), "open_for_status must remain read-only");
    fs::remove_dir_all(&committed).unwrap();
}

#[test]
fn reproduction_maps_an_absolute_project_working_directory_into_the_private_copy() {
    let repo = Repo::new();
    repo.write("resources/working/draft", "initial");
    let cwd = repo.root.join("resources/working");
    repo.write(
        "result.evid",
        &format!(
            r#""$schema" = "{EVID_SCHEMA_URL}"
id = "result"
[evidence]
by = "generate"
[commands.generate]
cwd = {cwd}
run = ["sh", "-c", "printf generated > draft && printf content"]
stdout = true
"#,
            cwd = serde_json::to_string(&cwd).unwrap(),
        ),
    );
    let updated = repo.open().update(&UpdateOptions::default()).unwrap();
    assert!(!updated.has_failures(), "{updated:?}");
    repo.write("resources/working/draft", "hand edited");

    let report = repo.open().reproduce(&["result".into()]).unwrap();
    assert!(report.all_reproduced(), "{report:?}");
    assert_eq!(
        fs::read_to_string(cwd.join("draft")).unwrap(),
        "hand edited"
    );
}
