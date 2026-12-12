//! End-to-end checks of the distributed commands.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use assert_fs::TempDir;
use predicates::prelude::*;
use serde_json::{Value, json};

struct Test {
    root: TempDir,
    config: TempDir,
}

impl Test {
    fn new() -> Self {
        Self {
            root: TempDir::new().unwrap(),
            config: TempDir::new().unwrap(),
        }
    }

    fn run(&self, dir: &Path, args: &[&str]) -> assert_cmd::assert::Assert {
        Command::new(env!("CARGO_BIN_EXE_evidence"))
            .current_dir(dir)
            .env("EVIDENCE_CONFIG_DIR", self.config.path())
            .args(args)
            .assert()
    }

    fn json(&self, dir: &Path, args: &[&str]) -> Value {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let result = self.run(dir, &all).success();
        serde_json::from_slice(&result.get_output().stdout).unwrap()
    }

    fn init(&self, name: &str, bare: bool) -> PathBuf {
        let dir = self.root.path().join(name);
        fs::create_dir(&dir).unwrap();
        self.run(&dir, if bare { &["init", "--bare"] } else { &["init"] })
            .success();
        dir
    }

    fn remote(&self, dir: &Path, peer: &Path) {
        self.run(
            dir,
            &[
                "config",
                "set",
                "--local",
                "remote.peer.url",
                peer.to_str().unwrap(),
            ],
        )
        .success();
    }

    fn key_holder(&self, name: &str, owner: &Path, peer: &Path) -> PathBuf {
        let reader = self.init(name, false);
        fs::create_dir_all(reader.join(".evidence/private")).unwrap();
        fs::copy(
            owner.join(".evidence/private/key"),
            reader.join(".evidence/private/key"),
        )
        .unwrap();
        self.remote(&reader, peer);
        reader
    }

    fn clone(&self, peer: &Path, name: &str) -> PathBuf {
        self.run(self.root.path(), &["clone", peer.to_str().unwrap(), name])
            .success();
        self.root.path().join(name)
    }
}

const SCHEMA: &str = "https://evidence-cli.github.io/schemas/v1/evid.schema.json";

fn public(dir: &Path, id: &str, text: &str) {
    fs::write(
        dir.join(format!("{id}.txt.evid")),
        format!("\"$schema\" = {SCHEMA:?}\nid = {id:?}\nvisibility = \"public\"\n"),
    )
    .unwrap();
    fs::write(dir.join(format!("{id}.txt")), text).unwrap();
}

fn relay_manifest(relay: &Path, version: &Value) -> PathBuf {
    let object: evidence_client::ObjectId =
        version["record"]["adoption"]["content"]["snapshot"]["object"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
    let hex = object.to_hex();
    relay
        .join(".evidence/objects/public/v1/manifest")
        .join(&hex[..2])
        .join(&hex[2..])
}

fn copy_tree(src: &Path, dst: &Path) {
    if !src.exists() {
        return;
    }
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let target = dst.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn read_head_files(repo: &Path, branch: &str) -> std::collections::BTreeMap<String, Vec<u8>> {
    let line_hex = evidence_client::ObjectId::of(branch.as_bytes()).to_hex();
    let dir = repo.join(".evidence/distributed/heads").join(line_hex);
    let mut out = std::collections::BTreeMap::new();
    if dir.is_dir() {
        for bucket in fs::read_dir(dir).unwrap() {
            let bucket = bucket.unwrap();
            if !bucket.file_type().unwrap().is_dir() {
                continue;
            }
            for entry in fs::read_dir(bucket.path()).unwrap() {
                let entry = entry.unwrap();
                let key = format!(
                    "{}/{}",
                    bucket.file_name().to_string_lossy(),
                    entry.file_name().to_string_lossy()
                );
                out.insert(key, fs::read(entry.path()).unwrap());
            }
        }
    }
    out
}

#[test]
fn clone_infers_the_peer_name_and_preserves_an_occupied_destination() {
    let test = Test::new();
    let root = test.root.path();
    let author = test.init("author", false);
    public(&author, "notes", "published from the local peer\n");
    test.run(&author, &["update", "--pin", "notes"]).success();
    let lobby = root.join("lobby");
    fs::create_dir(&lobby).unwrap();

    let occupied = lobby.join("occupied");
    fs::create_dir(&occupied).unwrap();
    fs::write(occupied.join("existing.txt"), "preserve these bytes\n").unwrap();
    test.run(&lobby, &["clone", "../author", "occupied"])
        .code(2)
        .stdout("")
        .stderr(predicate::str::contains("occupied is not empty"));
    assert_eq!(
        fs::read_to_string(occupied.join("existing.txt")).unwrap(),
        "preserve these bytes\n"
    );
    assert_eq!(fs::read_dir(&occupied).unwrap().count(), 1);

    test.run(&lobby, &["clone", "../missing", "new"])
        .code(2)
        .stdout("")
        .stderr(predicate::str::contains("../missing"));
    assert!(!lobby.join("new").exists());

    test.run(&lobby, &["clone", "../author/"])
        .success()
        .stdout(predicate::str::starts_with("Cloned evidence project in "));
    let copy = lobby.join("author");
    assert_eq!(
        fs::read_to_string(copy.join("notes.txt")).unwrap(),
        "published from the local peer\n"
    );
    let original = test.json(&author, &["log", "notes"]);
    assert_eq!(
        test.json(&copy, &["log", "notes"])["log"][0]["version"],
        original["log"][0]["version"]
    );
}

#[test]
fn fetch_is_partial_and_dry_run_does_not_restore_subjects() {
    let test = Test::new();
    let author = test.init("author", false);
    let relay = test.init("relay", true);
    let reader = test.init("reader", false);
    public(&author, "input", "input\n");
    public(&author, "unrelated", "elsewhere\n");
    fs::write(
        author.join("report.txt.evid"),
        format!(
            "\"$schema\" = {SCHEMA:?}\nid = \"report\"\nvisibility = \"public\"\n[evidence]\nby = \"copy\"\nfrom = [\"input\"]\n[commands.copy]\nrun = [\"cp\", \"{{input.input}}\", \"{{output}}\"]\n"
        ),
    )
    .unwrap();
    test.run(&author, &["update", "--pin", "input", "unrelated"])
        .success();
    test.run(&author, &["update"]).success();
    test.remote(&author, &relay);
    test.run(&author, &["push"]).success();

    test.remote(&reader, &relay);
    let fetched = test.json(&reader, &["update", "--dry-run", "report"]);
    assert!(!reader.join(".evidence/distributed/records").exists());
    let count = fetched["update"]["fetched"].as_u64().unwrap();
    assert!(count >= 2);
    test.run(&reader, &["log", "unrelated", "--all"])
        .code(2)
        .stderr("error: no evidence matches `unrelated`\n");
    assert!(!reader.join("report.txt.evid").exists());
    assert!(!reader.join("input.txt").exists());
    assert!(!reader.join(".evidence/distributed/objects").exists());

    let text_reader = test.init("text-reader", false);
    test.remote(&text_reader, &relay);
    test.run(&text_reader, &["update", "--dry-run", "report"])
        .success()
        .stdout(predicate::str::contains(format!(
            "Received {count} record(s).\n"
        )));
    assert!(!text_reader.join("report.txt.evid").exists());
    assert!(!text_reader.join("input.txt").exists());

    test.run(&reader, &["update", "report"]).success();
    assert_eq!(
        fs::read_to_string(reader.join("report.txt")).unwrap(),
        "input\n"
    );
    assert!(!reader.join("unrelated.txt.evid").exists());
    test.run(&reader, &["update", "--offline", "--dry-run", "report"])
        .success()
        .stdout(predicate::str::contains("Received ").not());
}

#[test]
fn deletion_replicates_the_record_and_keeps_the_removed_subject_recoverable() {
    let test = Test::new();
    let author = test.init("author", false);
    let relay = test.init("relay", true);
    public(&author, "notes", "retain this snapshot\n");
    test.run(&author, &["update", "--pin", "notes"]).success();
    let pinned = test.json(&author, &["log", "notes"])["log"][0]["version"].clone();
    test.remote(&author, &relay);
    test.run(&author, &["push"]).success();
    let reader = test.clone(&relay, "reader");
    let definition = fs::read(reader.join("notes.txt.evid")).unwrap();

    fs::remove_file(author.join("notes.txt.evid")).unwrap();
    let removed = test.json(&author, &["diff", "notes"]);
    assert!(
        removed["diff"]["changes"]
            .as_array()
            .unwrap()
            .contains(&json!("-id"))
    );
    assert!(
        removed["diff"]["definition"]
            .as_array()
            .unwrap()
            .contains(&json!("    - \"notes\""))
    );
    test.run(&author, &["update", "--offline"]).success();
    test.run(&author, &["push"]).success();
    let deleted = test.json(&author, &["log", "notes"])["log"][0].clone();
    assert_eq!(deleted["record"]["deleted"], true);
    assert_eq!(deleted["record"]["parents"], json!([pinned]));

    let dry = test.json(&reader, &["update", "--dry-run", "notes"]);
    assert_eq!(
        dry["update"]["distributed"],
        json!([{"id": "notes", "code": "incoming", "message": "would remove definition"}])
    );
    assert_eq!(fs::read(reader.join("notes.txt.evid")).unwrap(), definition);
    test.run(&reader, &["update"]).success();
    assert!(!reader.join("notes.txt.evid").exists());
    assert_eq!(
        fs::read_to_string(reader.join("notes.txt")).unwrap(),
        "retain this snapshot\n"
    );
    assert_eq!(test.json(&reader, &["log", "notes"])["log"][0], deleted);
    fs::remove_file(reader.join("notes.txt")).unwrap();

    let version = format!("notes@{}", pinned.as_str().unwrap());
    let revived = test.json(&reader, &["revert", &version])["revert"]["version"].clone();
    assert_eq!(fs::read(reader.join("notes.txt.evid")).unwrap(), definition);
    assert_eq!(
        fs::read_to_string(reader.join("notes.txt")).unwrap(),
        "retain this snapshot\n"
    );
    let restored = test.json(&reader, &["log", "notes"]);
    assert_eq!(restored["log"][0]["version"], revived);
    assert_eq!(restored["log"][0]["record"]["kind"], "revert");
    assert_eq!(
        restored["log"][0]["record"]["parents"],
        json!([deleted["version"]])
    );
}

#[test]
fn a_concurrent_deletion_and_edit_require_a_parent_version_to_resolve() {
    let test = Test::new();
    let relay = test.init("relay", true);
    let author = test.init("author", false);
    public(&author, "notes", "retain the source text\n");
    test.run(&author, &["update", "--pin", "notes"]).success();
    let ancestor = test.json(&author, &["log", "notes"])["log"][0]["version"].clone();
    test.remote(&author, &relay);
    test.run(&author, &["push"]).success();
    let reader = test.clone(&relay, "reader");

    fs::remove_file(author.join("notes.txt.evid")).unwrap();
    test.run(&author, &["update", "--offline"]).success();
    let deletion = test.json(&author, &["log", "notes"])["log"][0]["version"].clone();
    test.run(&author, &["push"]).success();
    let definition = format!(
        "\"$schema\" = {SCHEMA:?}\nid = 'notes'\nvisibility = 'public'\n[meta]\ntitle = 'Concurrent edit'\n"
    );
    fs::write(reader.join("notes.txt.evid"), &definition).unwrap();
    test.run(&reader, &["update", "--offline"]).success();
    let edit = test.json(&reader, &["log", "notes"])["log"][0]["version"].clone();
    test.run(&reader, &["update", "notes"])
        .code(1)
        .stdout(predicate::str::contains("unresolved deleted"));
    let history = test.json(&reader, &["log", "notes"]);
    let conflict = &history["log"][0];
    assert_eq!(conflict["record"]["kind"], "conflict");
    assert_eq!(conflict["record"]["base"], ancestor);
    let parents = conflict["record"]["parents"].as_array().unwrap();
    assert_eq!(parents.len(), 2);
    assert!(parents.contains(&deletion) && parents.contains(&edit));
    let status = test.json(&reader, &["status"]);
    assert!(
        status["status"]["distributed"]
            .as_array()
            .unwrap()
            .contains(&json!({"id":"notes", "code":"conflict", "message":"unresolved concurrent versions"}))
    );
    test.run(
        &reader,
        &["resolve", "notes", "--take", ancestor.as_str().unwrap()],
    )
    .failure()
    .stderr(predicate::str::contains("unknown side"));
    assert_eq!(
        fs::read_to_string(reader.join("notes.txt.evid")).unwrap(),
        definition
    );

    let resolved = test.json(
        &reader,
        &["resolve", "notes", "--take", deletion.as_str().unwrap()],
    );
    assert!(!reader.join("notes.txt.evid").exists());
    assert_eq!(
        fs::read_to_string(reader.join("notes.txt")).unwrap(),
        "retain the source text\n"
    );
    let history = test.json(&reader, &["log", "notes"]);
    assert_eq!(history["log"][0]["version"], resolved["resolve"]["version"]);
    assert_eq!(history["log"][0]["record"]["kind"], "resolve");
    assert_eq!(history["log"][0]["record"]["deleted"], true);
    let status = test.json(&reader, &["status"]);
    assert!(
        status["status"]["distributed"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        history["log"][0]["record"]["parents"],
        json!([conflict["version"]])
    );
}

#[test]
fn upstream_policy_adopts_only_the_selected_peer_and_push_requires_a_destination() {
    let test = Test::new();
    let primary = test.init("primary", false);
    let alternate = test.init("alternate", false);
    public(&primary, "notes", "from primary\n");
    public(&alternate, "notes", "from alternate\n");
    for repo in [&primary, &alternate] {
        test.run(repo, &["update", "--pin", "notes"]).success();
    }
    let reader = test.init("reader", false);
    for (key, repo) in [
        ("remote.primary.url", &primary),
        ("remote.alternate.url", &alternate),
    ] {
        test.run(
            &reader,
            &["config", "set", "--local", key, repo.to_str().unwrap()],
        )
        .success();
    }
    test.run(
        &reader,
        &["config", "set", "--local", "branch.main.remote", "primary"],
    )
    .success();
    let report = test.json(&reader, &["update"]);
    assert!(report["update"]["fetched"].as_u64().unwrap() >= 2);
    assert_eq!(
        fs::read_to_string(reader.join("notes.txt")).unwrap(),
        "from primary\n"
    );
    assert_eq!(
        test.json(&reader, &["log", "notes"])["log"],
        test.json(&primary, &["log", "notes"])["log"]
    );
    test.run(&reader, &["push"])
        .code(2)
        .stderr(predicate::str::contains(
            "choose a remote configured as remote.NAME.url",
        ));
    test.run(&reader, &["push", "unknown"])
        .failure()
        .stderr(predicate::str::contains("unknown"));
    public(&reader, "receipt", "reviewed primary\n");
    test.run(&reader, &["update", "--offline", "--pin", "receipt"])
        .success();
    let pushed = test.json(&reader, &["push", "primary"]);
    assert!(pushed["push"]["records"].as_u64().unwrap() >= 1);
    assert!(pushed["push"]["objects"].as_u64().unwrap() >= 1);
    assert_eq!(
        test.json(&primary, &["log", "receipt"])["log"],
        test.json(&reader, &["log", "receipt"])["log"]
    );
    test.run(&alternate, &["log", "receipt"])
        .failure()
        .stderr(predicate::str::contains("receipt"));
    assert_eq!(
        fs::read_to_string(alternate.join("notes.txt")).unwrap(),
        "from alternate\n"
    );
}

#[test]
fn fetching_another_branch_preserves_main_until_an_explicit_switch() {
    let test = Test::new();
    let author = test.init("author", false);
    let relay = test.init("relay", true);
    public(&author, "notes", "main has this content\n");
    test.run(&author, &["update", "--pin", "notes"]).success();
    test.remote(&author, &relay);
    test.run(&author, &["push"]).success();
    let reader = test.clone(&relay, "reader");

    test.run(&author, &["branch", "preview"]).success();
    test.run(&author, &["switch", "preview"]).success();
    fs::write(author.join("notes.txt"), "preview content\n").unwrap();
    test.run(&author, &["update", "--offline", "--pin", "notes"])
        .success();
    test.run(&author, &["push"]).success();
    let remote_head = test.json(&author, &["log", "notes"])["log"][0]["version"].clone();
    let fetched = test.json(&reader, &["update", "--dry-run", "--branch", "preview"]);
    assert_eq!(fetched["update"]["dry_run"], true);
    assert!(fetched["update"]["fetched"].as_u64().unwrap() >= 1);
    assert_eq!(fetched["update"]["runs"], json!([]));
    assert_eq!(
        test.json(&reader, &["branch"])["branches"]["names"],
        json!(["main"])
    );
    test.run(&reader, &["update", "--branch", "preview"])
        .success();
    assert_eq!(
        test.json(&reader, &["branch"])["branches"],
        json!({"current":"main", "names":["main","preview"]})
    );
    assert_eq!(
        fs::read_to_string(reader.join("notes.txt")).unwrap(),
        "main has this content\n"
    );
    let history = test.json(&reader, &["log", "notes", "--branch", "preview"]);
    assert_eq!(history["log"][0]["version"], remote_head);

    test.run(&reader, &["switch", "preview"]).success();
    assert_eq!(
        fs::read_to_string(reader.join("notes.txt")).unwrap(),
        "preview content\n"
    );
    assert_eq!(
        test.json(&reader, &["log", "notes"])["log"][0]["version"],
        remote_head
    );
    test.run(&reader, &["switch", "main"]).success();
    assert_eq!(
        fs::read_to_string(reader.join("notes.txt")).unwrap(),
        "main has this content\n"
    );

    let other = test.clone(&relay, "other-author");
    test.run(&other, &["branch", "preview"]).success();
    test.run(&other, &["switch", "preview"]).success();
    fs::write(other.join("notes.txt"), "independent preview content\n").unwrap();
    test.run(&other, &["update", "--offline", "--pin", "notes"])
        .success();
    test.run(&other, &["push"]).success();
    let first = test.json(&reader, &["log", "notes"])["log"][0]["version"].clone();
    let fetched = test.json(&reader, &["update", "--branch", "preview"]);
    assert!(fetched["update"]["fetched"].as_u64().unwrap() >= 1);
    test.run(&reader, &["switch", "preview"])
        .failure()
        .stderr(predicate::str::contains(
            "multiple branches are named `preview`",
        ));
    assert_eq!(
        test.json(&reader, &["branch"])["branches"]["current"],
        "main"
    );
    assert_eq!(
        test.json(&reader, &["log", "notes"])["log"][0]["version"],
        first
    );
    assert_eq!(
        fs::read_to_string(reader.join("notes.txt")).unwrap(),
        "main has this content\n"
    );
}

#[test]
fn incoming_snapshot_preserves_an_untracked_subject_until_it_is_moved() {
    let test = Test::new();
    let author = test.init("author", false);
    let reader = test.init("reader", false);
    public(&author, "notes", "peer version\n");
    test.run(&author, &["update", "--pin", "notes"]).success();
    test.remote(&reader, &author);
    fs::write(reader.join("notes.txt"), "untracked work\n").unwrap();

    let refused = test.run(&reader, &["--json", "update"]).code(1);
    let refused: Value = serde_json::from_slice(&refused.get_output().stdout).unwrap();
    assert_eq!(
        refused["update"]["distributed"],
        json!([{
            "id":"notes",
            "code":"local-edit",
            "message":"record or preserve local edits before replacing notes.txt"
        }])
    );
    assert!(!reader.join("notes.txt.evid").exists());
    assert_eq!(
        fs::read_to_string(reader.join("notes.txt")).unwrap(),
        "untracked work\n"
    );

    fs::rename(reader.join("notes.txt"), reader.join("local-backup.txt")).unwrap();
    test.run(&reader, &["update", "--offline"]).success();
    assert_eq!(
        fs::read(reader.join("notes.txt.evid")).unwrap(),
        fs::read(author.join("notes.txt.evid")).unwrap()
    );
    assert_eq!(
        fs::read_to_string(reader.join("notes.txt")).unwrap(),
        "peer version\n"
    );
    assert_eq!(
        fs::read_to_string(reader.join("local-backup.txt")).unwrap(),
        "untracked work\n"
    );
}

#[test]
fn incoming_snapshot_respects_a_missing_subject_owned_by_another_knowledge() {
    let test = Test::new();
    let author = test.init("author", false);
    let reader = test.init("reader", false);
    let incoming = format!(
        "\"$schema\" = {SCHEMA:?}\nid = 'incoming'\nsubject = 'payload.txt'\nvisibility = 'public'\n"
    );
    fs::write(author.join("incoming.txt.evid"), &incoming).unwrap();
    fs::write(author.join("payload.txt"), "published payload\n").unwrap();
    test.run(&author, &["update", "--pin", "incoming"])
        .success();

    let owner = format!("\"$schema\" = {SCHEMA:?}\nid = 'owner'\nsubject = 'payload.txt'\n");
    fs::write(reader.join("owner.txt.evid"), &owner).unwrap();
    fs::write(reader.join("payload.txt"), "local payload\n").unwrap();
    test.run(&reader, &["update", "--pin", "owner"]).success();
    fs::remove_file(reader.join("payload.txt")).unwrap();
    test.remote(&reader, &author);

    let blocked = test.run(&reader, &["--json", "update"]).code(1);
    let blocked: Value = serde_json::from_slice(&blocked.get_output().stdout).unwrap();
    assert!(
        blocked["update"]["distributed"]
            .as_array()
            .unwrap()
            .contains(&json!({
                "id": "incoming", "code": "local-edit",
                "message": "record or preserve local edits before replacing incoming.txt.evid"
            })),
        "{blocked}"
    );
    assert!(!reader.join("incoming.txt.evid").exists());
    assert!(!reader.join("payload.txt").exists());
    assert_eq!(
        fs::read(reader.join("owner.txt.evid")).unwrap(),
        owner.as_bytes()
    );

    fs::write(
        reader.join("owner.txt.evid"),
        format!("\"$schema\" = {SCHEMA:?}\nid = 'owner'\n"),
    )
    .unwrap();
    fs::write(reader.join("owner.txt"), "local payload\n").unwrap();
    test.run(&reader, &["update", "--offline"]).success();
    assert_eq!(
        fs::read(reader.join("incoming.txt.evid")).unwrap(),
        incoming.as_bytes()
    );
    assert_eq!(
        fs::read(reader.join("payload.txt")).unwrap(),
        b"published payload\n"
    );
    assert_eq!(
        fs::read(reader.join("owner.txt")).unwrap(),
        b"local payload\n"
    );
}

#[test]
fn moving_a_peer_definition_waits_for_an_occupied_destination_to_be_cleared() {
    let test = Test::new();
    let author = test.init("author", false);
    public(&author, "notes", "first version\n");
    test.run(&author, &["update", "--pin", "notes"]).success();
    let reader = test.clone(&author, "reader");
    let original = fs::read(reader.join("notes.txt.evid")).unwrap();

    fs::create_dir(author.join("moved")).unwrap();
    fs::rename(
        author.join("notes.txt.evid"),
        author.join("moved/notes.txt.evid"),
    )
    .unwrap();
    fs::rename(author.join("notes.txt"), author.join("moved/notes.txt")).unwrap();
    fs::write(author.join("moved/notes.txt"), "relocated version\n").unwrap();
    test.run(&author, &["update", "--pin", "notes"]).success();
    let source = test.json(&author, &["log", "notes"]);
    let version = &source["log"][0]["version"];
    assert_eq!(source["log"][0]["record"]["path"], "moved/notes.txt.evid");

    fs::create_dir(reader.join("moved")).unwrap();
    let occupied = reader.join("moved/notes.txt.evid");
    let existing = format!("\"$schema\" = {SCHEMA:?}\nid = 'separate'\n");
    fs::write(&occupied, &existing).unwrap();
    fs::write(reader.join("moved/notes.txt"), "local work\n").unwrap();
    let blocked = test.run(&reader, &["--json", "update"]).code(1);
    let results: Value = serde_json::from_slice(&blocked.get_output().stdout).unwrap();
    assert!(
        results["update"]["distributed"]
            .as_array()
            .unwrap()
            .contains(&json!({
                "id": "notes", "code": "local-edit",
                "message": "record or preserve local edits before replacing moved/notes.txt.evid"
            })),
        "{results}"
    );
    assert_eq!(fs::read(&occupied).unwrap(), existing.as_bytes());
    assert_eq!(fs::read(reader.join("notes.txt.evid")).unwrap(), original);
    assert_eq!(
        fs::read(reader.join("notes.txt")).unwrap(),
        b"first version\n"
    );
    assert_eq!(
        fs::read(reader.join("moved/notes.txt")).unwrap(),
        b"local work\n"
    );

    fs::rename(&occupied, reader.join("preserved-definition.toml")).unwrap();
    fs::rename(
        reader.join("moved/notes.txt"),
        reader.join("preserved-notes.txt"),
    )
    .unwrap();
    test.run(&reader, &["update", "--offline"]).success();
    assert!(!reader.join("notes.txt.evid").exists());
    assert_eq!(
        fs::read(occupied).unwrap(),
        fs::read(author.join("moved/notes.txt.evid")).unwrap()
    );
    assert_eq!(
        fs::read(reader.join("moved/notes.txt")).unwrap(),
        b"relocated version\n"
    );
    assert_eq!(
        fs::read(reader.join("preserved-notes.txt")).unwrap(),
        b"local work\n"
    );
    assert_eq!(
        fs::read(reader.join("preserved-definition.toml")).unwrap(),
        existing.as_bytes()
    );
    assert_eq!(
        &test.json(&reader, &["log", "notes"])["log"][0]["version"],
        version
    );
}

#[test]
#[cfg(unix)]
fn incoming_versions_never_write_through_a_symlinked_parent_directory() {
    let test = Test::new();
    let author = test.init("author", false);
    let reader = test.init("reader", false);
    fs::create_dir(author.join("nested")).unwrap();
    public(&author.join("nested"), "notes", "accepted peer bytes\n");
    test.run(&author, &["update", "--pin", "notes"]).success();
    test.remote(&reader, &author);

    let outside = test.root.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("notes.txt"), "outside contents\n").unwrap();
    let nested = reader.join("nested");
    std::os::unix::fs::symlink(&outside, &nested).unwrap();

    let refused = test.run(&reader, &["--json", "update"]).code(1);
    let result: Value = serde_json::from_slice(&refused.get_output().stdout).unwrap();
    assert_eq!(
        result["update"]["distributed"],
        json!([{
            "id": "notes",
            "code": "local-edit",
            "message": "record or preserve local edits before replacing nested/notes.txt.evid"
        }])
    );
    assert!(!outside.join("notes.txt.evid").exists());
    assert_eq!(
        fs::read_to_string(outside.join("notes.txt")).unwrap(),
        "outside contents\n"
    );
    assert_eq!(fs::read_link(&nested).unwrap(), outside);

    fs::remove_file(&nested).unwrap();
    fs::create_dir(&nested).unwrap();
    test.run(&reader, &["update", "--offline"]).success();
    assert_eq!(
        fs::read_to_string(nested.join("notes.txt")).unwrap(),
        "accepted peer bytes\n"
    );
    assert!(nested.join("notes.txt.evid").is_file());
    assert_eq!(
        fs::read_to_string(outside.join("notes.txt")).unwrap(),
        "outside contents\n"
    );
    assert!(!outside.join("notes.txt.evid").exists());
}

#[test]
fn missing_peer_objects_block_dependent_updates_until_the_objects_arrive() {
    let test = Test::new();
    let author = test.init("author", false);
    let hub = test.init("hub", true);
    let reader = test.init("reader", false);
    let contents = "accepted input\n";
    public(&author, "notes", contents);
    fs::write(
        author.join("report.txt.evid"),
        format!(
            r#""$schema" = "{SCHEMA}"
id = "report"
visibility = "public"

[evidence]
by = "format"
from = ["notes"]

[commands.format]
run = ["sed", "s/^/report: /", "{{input.notes}}"]
stdout = true
"#
        ),
    )
    .unwrap();
    test.run(&author, &["update", "--pin", "notes"]).success();
    test.run(&author, &["update"]).success();
    test.remote(&author, &hub);
    let pushed = test.json(&author, &["push", "peer"]);
    assert!(pushed["push"]["records"].as_u64().unwrap() >= 2);
    assert!(pushed["push"]["objects"].as_u64().unwrap() >= 2);
    assert_eq!(pushed["push"]["unshared"], json!([]));

    let accepted = test.json(&hub, &["log", "notes"]);
    let manifest = relay_manifest(&hub, &accepted["log"][0]);
    let bytes = fs::read(&manifest).unwrap();
    fs::remove_file(&manifest).unwrap();
    test.remote(&reader, &hub);

    let update = test.run(&reader, &["--json", "update"]).code(1);
    let update: Value = serde_json::from_slice(&update.get_output().stdout).unwrap();
    let issues = update["update"]["distributed"].as_array().unwrap();
    assert!(
        issues
            .iter()
            .any(|i| i["id"] == "notes" && i["code"] == "missing-object"),
        "{update}"
    );
    assert!(
        issues
            .iter()
            .any(|i| i["id"] == "report" && i["code"] == "waiting"),
        "{update}"
    );
    assert!(!reader.join("notes.txt").exists());
    assert!(!reader.join("report.txt").exists());

    fs::write(manifest, bytes).unwrap();
    test.run(&reader, &["update"]).success();
    assert_eq!(
        fs::read_to_string(reader.join("notes.txt")).unwrap(),
        contents
    );
    assert_eq!(
        fs::read_to_string(reader.join("report.txt")).unwrap(),
        "report: accepted input\n"
    );
    assert_eq!(
        test.json(&reader, &["log", "notes"])["log"][0]["version"],
        accepted["log"][0]["version"]
    );
}

#[test]
fn peer_dry_run_reports_divergence_and_online_update_combines_the_heads() {
    let test = Test::new();
    let origin = test.init("origin", false);
    let relay = test.init("relay", true);
    public(&origin, "notes", "first\nlast\n");
    test.run(&origin, &["update", "--pin", "notes"]).success();
    test.remote(&origin, &relay);
    test.run(&origin, &["push"]).success();
    let a = test.clone(&relay, "a");
    let b = test.clone(&relay, "b");
    fs::write(a.join("notes.txt"), "new first\nlast\n").unwrap();
    fs::write(b.join("notes.txt"), "first\nnew last\n").unwrap();
    for repo in [&a, &b] {
        test.run(repo, &["update", "--offline", "--pin", "notes"])
            .success();
        test.run(repo, &["push"]).success();
    }
    let a_log = test.json(&a, &["log", "notes"]);
    let a_head = a_log["log"][0]["version"].clone();
    let b_head = test.json(&b, &["log", "notes"])["log"][0]["version"].clone();

    let fresh = test.init("fresh", false);
    test.remote(&fresh, &relay);
    let preview = test.json(&fresh, &["update", "--dry-run", "notes"]);
    assert_eq!(preview["update"]["dry_run"], true);
    assert_eq!(preview["update"]["runs"], json!([]));
    assert!(preview["update"]["fetched"].as_u64().unwrap() >= 2);
    assert_eq!(
        preview["update"]["distributed"],
        json!([{
            "id": "notes",
            "code": "diverged",
            "message": "would integrate concurrent versions"
        }])
    );
    assert!(!fresh.join("notes.txt.evid").exists());
    assert!(!fresh.join("notes.txt").exists());

    let dry = test.json(&b, &["update", "--dry-run", "notes"]);
    assert_eq!(dry["update"]["dry_run"], true);
    assert!(
        dry["update"]["distributed"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| {
                i["code"] == "diverged"
                    && i["id"] == "notes"
                    && i["message"] == "would integrate concurrent versions"
            }),
        "{dry}"
    );
    assert_eq!(
        fs::read_to_string(b.join("notes.txt")).unwrap(),
        "first\nnew last\n"
    );
    let fetched = test.json(&b, &["log", "notes"]);
    let fetched = fetched["log"].as_array().unwrap();
    assert!(!fetched.iter().any(|version| version["version"] == a_head));
    assert!(fetched.iter().any(|version| version["version"] == b_head));
    assert!(
        fetched
            .iter()
            .all(|version| version["record"]["kind"] != "merge")
    );

    let manifest = relay_manifest(&relay, &a_log["log"][0]);
    let bytes = fs::read(&manifest).unwrap();
    fs::remove_file(&manifest).unwrap();
    let previous_lock = read_head_files(&b, "main");
    let blocked = test.run(&b, &["--json", "update", "notes"]).code(1);
    let blocked: Value = serde_json::from_slice(&blocked.get_output().stdout).unwrap();
    assert!(
        blocked["update"]["distributed"]
            .as_array()
            .unwrap()
            .contains(&json!({
                "id": "notes",
                "code": "missing-object",
                "message": "waiting for a version required for merging"
            })),
        "{blocked}"
    );
    assert_eq!(fs::read(b.join("notes.txt")).unwrap(), b"first\nnew last\n");
    assert_eq!(read_head_files(&b, "main"), previous_lock);
    let imported = test.json(&b, &["log", "notes"]);
    assert!(
        imported["log"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["version"] == a_head)
    );

    fs::write(manifest, bytes).unwrap();
    test.run(&b, &["update", "notes"]).success();
    assert_eq!(
        fs::read_to_string(b.join("notes.txt")).unwrap(),
        "new first\nnew last\n"
    );
    let log = test.json(&b, &["log", "notes"]);
    let head = &log["log"][0]["record"];
    assert_eq!(head["kind"], "merge");
    let parents = head["parents"].as_array().unwrap();
    assert_eq!(parents.len(), 2);
    assert!(parents.contains(&a_head));
    assert!(parents.contains(&b_head));
}

#[test]
fn resolving_fetched_concurrent_versions_keeps_the_local_snapshot_and_both_parents() {
    let test = Test::new();
    let author = test.init("author", false);
    let relay = test.init("relay", true);
    public(&author, "notes", "shared starting text\n");
    test.run(&author, &["update", "--pin", "notes"]).success();
    test.remote(&author, &relay);
    test.run(&author, &["push"]).success();
    let left = test.clone(&relay, "left");
    let right = test.clone(&relay, "right");
    let mut versions = Vec::new();
    for (repo, body) in [(&left, "left editing\n"), (&right, "right editing\n")] {
        fs::write(repo.join("notes.txt"), body).unwrap();
        test.run(repo, &["update", "--offline", "--pin", "notes"])
            .success();
        versions.push(test.json(repo, &["log", "notes"])["log"][0]["version"].clone());
    }
    test.run(&left, &["push"]).success();
    let fetched = test.json(&right, &["update", "--dry-run", "notes"]);
    assert_eq!(
        fetched["update"]["distributed"],
        json!([{"id":"notes","code":"diverged","message":"would integrate concurrent versions"}])
    );
    assert_eq!(
        fs::read_to_string(right.join("notes.txt")).unwrap(),
        "right editing\n"
    );
    test.run(&right, &["update", "notes"]).code(1);
    let resolution = test.json(&right, &["resolve", "notes", "--take", "ours"]);
    assert_eq!(resolution["resolve"]["id"], "notes");
    assert_eq!(
        fs::read_to_string(right.join("notes.txt")).unwrap(),
        "right editing\n"
    );
    let history = test.json(&right, &["log", "notes"]);
    let head = &history["log"][0];
    let conflict = &history["log"][1];
    assert_eq!(head["version"], resolution["resolve"]["version"]);
    assert_eq!(head["record"]["kind"], "resolve");
    assert_eq!(head["record"]["parents"], json!([conflict["version"]]));
    assert_eq!(conflict["record"]["kind"], "conflict");
    assert_eq!(conflict["record"]["conflicts"], json!(["subject"]));
    let parents = conflict["record"]["parents"].as_array().unwrap();
    assert_eq!(parents.len(), 2);
    assert!(versions.iter().all(|version| parents.contains(version)));

    test.run(&right, &["push"]).success();
    let peer = test.clone(&relay, "peer");
    assert_eq!(
        fs::read_to_string(peer.join("notes.txt")).unwrap(),
        "right editing\n"
    );
    assert_eq!(
        test.json(&peer, &["log", "notes"])["log"][0]["version"],
        head["version"]
    );
}

#[test]
fn incoming_edits_replace_superseded_conflict_parents() {
    let test = Test::new();
    let origin = test.init("origin", false);
    let relay = test.init("relay", true);
    public(&origin, "notes", "Starting text.\n");
    test.run(&origin, &["update", "--pin", "notes"]).success();
    test.remote(&origin, &relay);
    test.run(&origin, &["push"]).success();
    let left = test.clone(&relay, "left");
    let right = test.clone(&relay, "right");
    let third = test.clone(&relay, "third");
    let edit = |repo: &Path, body: &str| {
        fs::write(repo.join("notes.txt"), body).unwrap();
        test.run(repo, &["update", "--offline", "--pin", "notes"])
            .success();
        test.json(repo, &["log", "notes"])["log"][0]["version"].clone()
    };
    let left_version = edit(&left, "Left edit.\n");
    let right_version = edit(&right, "Right edit.\n");
    test.run(&left, &["push"]).success();
    test.run(&right, &["update"])
        .code(1)
        .stdout(predicate::str::contains("unresolved subject"));
    let history = test.json(&right, &["log", "notes"]);
    let recorded = &history["log"][0]["record"];
    assert_eq!(recorded["kind"], "conflict");
    let parents = recorded["parents"].as_array().unwrap();
    assert_eq!(parents.len(), 2);
    assert!(parents.contains(&left_version));
    assert!(parents.contains(&right_version));
    test.run(&right, &["push"]).success();

    let left_revision = edit(&left, "Revised left edit.\n");
    test.run(&left, &["push"]).success();
    let assert_conflict = |reader: &str, expected: &[&Value]| {
        let reader = test.init(reader, false);
        test.remote(&reader, &relay);
        test.run(&reader, &["update"])
            .code(1)
            .stdout(predicate::str::contains("unresolved subject"));
        let history = test.json(&reader, &["log", "notes"]);
        let entry = &history["log"][0]["record"];
        assert_eq!(entry["kind"], "conflict");
        let parents = entry["parents"].as_array().unwrap();
        assert_eq!(parents.len(), expected.len(), "{parents:?}");
        assert!(expected.iter().all(|parent| parents.contains(parent)));
        assert!(!reader.join("notes.txt").exists());
    };
    assert_conflict("two-parents", &[&left_revision, &right_version]);

    let third_version = edit(&third, "Third edit.\n");
    test.run(&third, &["push"]).success();
    assert_conflict(
        "three-parents",
        &[&left_revision, &right_version, &third_version],
    );
}

#[test]
fn branch_switch_and_revert_restore_recorded_content() {
    let test = Test::new();
    let repo = test.init("author", false);
    public(&repo, "notes", "original\n");
    test.run(&repo, &["update", "--pin", "notes"]).success();
    test.run(&repo, &["branch", "proposal"]).success();
    test.run(&repo, &["switch", "proposal"]).success();
    fs::write(repo.join("notes.txt"), "proposal\n").unwrap();
    test.run(&repo, &["update", "--pin", "notes"]).success();
    test.run(&repo, &["switch", "main"]).success();
    assert_eq!(
        fs::read_to_string(repo.join("notes.txt")).unwrap(),
        "original\n"
    );
    test.run(&repo, &["merge", "proposal"]).success();
    assert_eq!(
        fs::read_to_string(repo.join("notes.txt")).unwrap(),
        "proposal\n"
    );
    test.run(&repo, &["revert", "notes"]).success();
    assert_eq!(
        fs::read_to_string(repo.join("notes.txt")).unwrap(),
        "original\n"
    );
    let log = test.json(&repo, &["log", "notes"]);
    assert_eq!(log["log"][0]["record"]["kind"], "revert");
    assert_eq!(log["log"][1]["record"]["kind"], "merge");
    test.run(&repo, &["log", "notes"])
        .success()
        .stdout(predicate::str::contains(" revert "))
        .stdout(predicate::str::contains(" merge "));
}

#[test]
fn lists_current_branch_and_removes_only_an_inactive_local_branch() {
    let test = Test::new();
    let repo = test.init("branches", false);
    public(&repo, "notes", "the branch starts here\n");
    test.run(&repo, &["update", "--pin", "notes"]).success();
    test.run(&repo, &["branch", "proposal"]).success();
    test.run(&repo, &["branch", "proposal"])
        .code(2)
        .stderr(predicate::str::contains("invalid or existing branch"));
    assert_eq!(
        test.json(&repo, &["branch"])["branches"],
        json!({"current":"main", "names":["main","proposal"]})
    );
    test.run(&repo, &["branch"])
        .success()
        .stdout("* main\n  proposal\n");
    test.run(&repo, &["switch", "proposal"]).success();
    assert_eq!(
        test.json(&repo, &["branch"])["branches"],
        json!({"current":"proposal", "names":["main","proposal"]})
    );

    test.run(&repo, &["branch", "--delete", "proposal"])
        .code(2)
        .stderr(predicate::str::contains("cannot delete local branch"));
    assert_eq!(
        test.json(&repo, &["branch"])["branches"]["current"],
        "proposal"
    );
    test.run(&repo, &["switch", "main"]).success();
    test.run(&repo, &["branch", "--delete", "proposal"])
        .success();
    assert_eq!(
        test.json(&repo, &["branch"])["branches"],
        json!({"current":"main", "names":["main"]})
    );
    assert_eq!(
        fs::read_to_string(repo.join("notes.txt")).unwrap(),
        "the branch starts here\n"
    );
}

#[test]
fn switching_branches_restores_private_snapshots_without_exporting_their_bytes() {
    let test = Test::new();
    let repo = test.init("private", false);
    let relay = test.init("relay", true);
    let subject = repo.join("notes.txt");
    fs::write(
        repo.join("notes.txt.evid"),
        format!("\"$schema\" = {SCHEMA:?}\nid = 'notes'\nvisibility = 'local'\n"),
    )
    .unwrap();
    fs::write(&subject, "private main\n").unwrap();
    test.run(&repo, &["update", "--pin", "notes"]).success();
    let main = test.json(&repo, &["log", "notes"])["log"][0].clone();
    assert!(main["record"]["local_only"].is_string());
    assert_eq!(main["record"]["adoption"]["content"], Value::Null);
    test.run(&repo, &["branch", "preview"]).success();
    test.run(&repo, &["switch", "preview"])
        .success()
        .stdout("Switched to preview.\n");
    fs::write(&subject, "private preview\n").unwrap();
    test.run(&repo, &["update", "--pin", "notes"]).success();
    let preview = test.json(&repo, &["log", "notes"])["log"][0]["version"].clone();

    assert_eq!(
        test.json(&repo, &["switch", "main"])["switch"]["branch"],
        "main"
    );
    assert_eq!(fs::read_to_string(&subject).unwrap(), "private main\n");
    assert_eq!(
        test.json(&repo, &["log", "notes"])["log"][0]["version"],
        main["version"]
    );
    test.run(&repo, &["switch", "preview"]).success();
    assert_eq!(fs::read_to_string(&subject).unwrap(), "private preview\n");
    assert_eq!(
        test.json(&repo, &["log", "notes"])["log"][0]["version"],
        preview
    );

    test.remote(&repo, &relay);
    let pushed = test.json(&repo, &["push"]);
    assert!(pushed["push"]["records"].as_u64().unwrap() >= 1);
    assert_eq!(pushed["push"]["objects"], 0);
    assert!(
        pushed["push"]["unshared"]
            .as_array()
            .unwrap()
            .iter()
            .any(|value| value
                .as_str()
                .is_some_and(|note| note.starts_with("notes (")))
    );
    assert!(!relay.join("notes.txt").exists());
}

#[test]
fn switching_a_branch_hides_its_definitions_until_it_is_checked_out_again() {
    let test = Test::new();
    let repo = test.init("branches", false);
    public(&repo, "notes", "common\n");
    test.run(&repo, &["update", "--pin", "notes"]).success();
    test.run(&repo, &["branch", "proposal"]).success();
    test.run(&repo, &["switch", "proposal"]).success();
    public(&repo, "proposal", "proposed changes\n");
    test.run(&repo, &["update", "--pin", "proposal"]).success();
    let version = test.json(&repo, &["log", "proposal"])["log"][0]["version"].clone();
    let definition = fs::read(repo.join("proposal.txt.evid")).unwrap();

    test.run(&repo, &["switch", "main"]).success();
    assert!(!repo.join("proposal.txt.evid").exists());
    assert_eq!(
        fs::read_to_string(repo.join("notes.txt")).unwrap(),
        "common\n"
    );
    let client = evidence_client::Client::new(&repo);
    assert!(client.show("proposal").is_err());
    assert!(client.show("notes").is_ok());
    assert_eq!(
        fs::read_to_string(repo.join("proposal.txt")).unwrap(),
        "proposed changes\n"
    );
    let saved_subject = test.root.path().join("saved-proposal.txt");
    fs::rename(repo.join("proposal.txt"), &saved_subject).unwrap();

    test.run(&repo, &["switch", "proposal"]).success();
    assert_eq!(
        fs::read(repo.join("proposal.txt.evid")).unwrap(),
        definition
    );
    assert_eq!(
        fs::read(repo.join("proposal.txt")).unwrap(),
        fs::read(saved_subject).unwrap()
    );
    assert_eq!(
        test.json(&repo, &["log", "proposal"])["log"][0]["version"],
        version
    );
    let client = evidence_client::Client::new(&repo);
    assert_eq!(
        client
            .knowledge_status("proposal")
            .unwrap()
            .currency
            .as_str(),
        "ok"
    );
}

#[test]
fn merging_disjoint_edits_writes_a_snapshot_for_both_parents() {
    let test = Test::new();
    let repo = test.init("text-merge", false);
    let subject = repo.join("notes.txt");
    public(&repo, "notes", "first\nsecond\nthird\n");
    test.run(&repo, &["update", "--pin", "notes"]).success();
    test.run(&repo, &["branch", "proposal"]).success();
    test.run(&repo, &["switch", "proposal"]).success();
    fs::write(&subject, "first\nsecond\nnew third\n").unwrap();
    test.run(&repo, &["update", "--pin", "notes"]).success();
    let proposal = test.json(&repo, &["log", "notes"])["log"][0]["version"].clone();
    test.run(&repo, &["switch", "main"]).success();
    fs::write(&subject, "new first\nsecond\nthird\n").unwrap();
    test.run(&repo, &["switch", "proposal"])
        .code(2)
        .stderr(predicate::str::contains("record or preserve local edits"));
    assert_eq!(
        fs::read_to_string(&subject).unwrap(),
        "new first\nsecond\nthird\n"
    );
    test.run(&repo, &["update", "--pin", "notes"]).success();
    let main = test.json(&repo, &["log", "notes"])["log"][0]["version"].clone();

    assert_eq!(test.json(&repo, &["merge", "proposal"])["merge"], json!([]));
    assert_eq!(
        fs::read_to_string(&subject).unwrap(),
        "new first\nsecond\nnew third\n"
    );
    let log = test.json(&repo, &["log", "notes"]);
    let top = &log["log"][0];
    assert_eq!(top["record"]["kind"], "merge");
    let parents = top["record"]["parents"].as_array().unwrap();
    assert_eq!(parents.len(), 2);
    assert!(parents.contains(&main));
    assert!(parents.contains(&proposal));
    assert!(top["record"]["adoption"]["content"]["snapshot"]["object"].is_string());

    assert_eq!(test.json(&repo, &["merge", "proposal"])["merge"], json!([]));
    assert_eq!(test.json(&repo, &["log", "notes"]), log);
    test.run(&repo, &["merge", "main"])
        .code(2)
        .stderr(predicate::str::contains("cannot merge the current branch"));
    assert_eq!(
        fs::read_to_string(&subject).unwrap(),
        "new first\nsecond\nnew third\n"
    );
}

#[test]
fn working_tree_diff_reports_directory_changes_and_nested_snapshot_text() {
    let test = Test::new();
    let repo = test.init("directory-diff", false);
    fs::write(
        repo.join("archive.evid"),
        format!(
            "\"$schema\" = {SCHEMA:?}\nid = \"archive\"\nformat = \"directory\"\nvisibility = \"public\"\n"
        ),
    )
    .unwrap();
    let dir = repo.join("archive");
    fs::create_dir_all(dir.join("nested")).unwrap();
    fs::write(dir.join("nested/notes.md"), "old note\n").unwrap();
    fs::write(dir.join("gone.txt"), "deleted").unwrap();
    fs::write(dir.join("same.txt"), "unchanged").unwrap();
    test.run(&repo, &["update", "--pin", "archive"]).success();
    let accepted = test.json(&repo, &["log", "archive"])["log"][0]["version"].clone();

    fs::remove_file(dir.join("gone.txt")).unwrap();
    fs::write(dir.join("nested/notes.md"), "new note").unwrap();
    fs::write(dir.join("added.txt"), "added").unwrap();
    fs::create_dir(dir.join(".git")).unwrap();
    fs::write(dir.join(".git/ignored"), "private").unwrap();
    fs::write(dir.join("nested/.git"), "private git metadata").unwrap();
    assert_eq!(
        test.json(&repo, &["diff", "archive"])["diff"],
        json!({
            "changes": ["subject"],
            "definition": [],
            "claims": [],
            "subject": "+ added.txt\n- gone.txt\n~ nested/notes.md"
        })
    );
    let diff = test.json(&repo, &["diff", "archive:nested/notes.md"]);
    assert_eq!(
        diff["diff"]["subject"],
        "--- a/archive/nested/notes.md\n+++ b/archive/nested/notes.md\n@@ -1,1 +1,1 @@\n-old note\n+new note\n\\ No newline at end of file\n"
    );
    let added = test.json(&repo, &["diff", "archive:added.txt"]);
    assert!(
        added["diff"]["subject"]
            .as_str()
            .unwrap()
            .contains("+added")
    );
    let gone = test.json(&repo, &["diff", "archive:gone.txt"]);
    assert!(
        gone["diff"]["subject"]
            .as_str()
            .unwrap()
            .contains("-deleted")
    );
    test.run(&repo, &["diff", "archive:../archive.evid"])
        .code(2)
        .stderr(predicate::str::contains("invalid path inside subject"));
    assert_eq!(
        test.json(&repo, &["log", "archive"])["log"][0]["version"],
        accepted
    );
}

#[test]
fn a_large_text_diff_reports_line_counts_without_printing_content() {
    let test = Test::new();
    let repo = test.init("long-diff", false);
    let before = "Recorded line.\n".repeat(2_048);
    public(&repo, "notes", &before);
    test.run(&repo, &["update", "--pin", "notes"]).success();
    let recorded = test.json(&repo, &["log", "notes"])["log"][0]["version"].clone();
    let after = "Revised line.\n".repeat(2_051);
    fs::write(repo.join("notes.txt"), &after).unwrap();

    assert_eq!(
        test.json(&repo, &["diff", "notes"])["diff"],
        json!({
            "changes": ["subject"],
            "definition": [],
            "claims": [],
            "subject": "Text subject changed (2048 to 2051 lines)."
        })
    );
    assert_eq!(fs::read_to_string(repo.join("notes.txt")).unwrap(), after);
    assert_eq!(
        test.json(&repo, &["log", "notes"])["log"][0]["version"],
        recorded
    );
}

#[test]
fn diff_reports_changed_and_missing_claim_ranges_against_the_adopted_text() {
    let test = Test::new();
    let repo = test.init("claim-diff", false);
    public(&repo, "source", "source text\n");
    fs::write(
        repo.join("notes.md.evid"),
        format!(
            r#""$schema" = "{SCHEMA}"
id = "notes"
visibility = "public"

[meta]
title = "Before"

[[evidence]]
id = "beginning"
at = "lines:1"
from = ["source"]

[[evidence]]
id = "extra"
at = "heading:## Extra"
from = ["source"]
"#
        ),
    )
    .unwrap();
    let notes = repo.join("notes.md");
    let original = "Old beginning\n\n## Extra\n\nOld extra\n\n# Appendix\n\nOld appendix\n";
    fs::write(&notes, original).unwrap();
    test.run(&repo, &["update", "--pin", "source", "notes"])
        .success();
    fs::write(&notes, original.replace("Old appendix", "New appendix")).unwrap();
    let outside_claims = test.json(&repo, &["diff", "notes"]);
    assert_eq!(outside_claims["diff"]["changes"], json!(["subject"]));
    assert_eq!(outside_claims["diff"]["claims"], json!([]));

    let definition = repo.join("notes.md.evid");
    let updated = fs::read_to_string(&definition)
        .unwrap()
        .replace("Before", "After");
    fs::write(&definition, updated).unwrap();
    fs::write(&notes, "New beginning\n").unwrap();
    let diff = test.json(&repo, &["diff", "notes"]);
    assert_eq!(diff["diff"]["changes"], json!(["~meta.title", "subject"]));
    assert_eq!(
        diff["diff"]["claims"],
        json!([
            "beginning selection changed",
            "extra selection no longer resolves"
        ])
    );
    test.run(&repo, &["diff", "notes"])
        .success()
        .stdout(predicate::str::contains("~meta.title"))
        .stdout(predicate::str::contains("+New beginning"))
        .stdout(predicate::str::contains(
            "extra selection no longer resolves",
        ));
    assert_eq!(fs::read_to_string(&notes).unwrap(), "New beginning\n");
}

#[test]
fn binary_diff_reports_sizes_without_emitting_binary_bytes() {
    let test = Test::new();
    let repo = test.init("binary-diff", false);
    fs::write(
        repo.join("blob.bin.evid"),
        format!("\"$schema\" = {SCHEMA:?}\nid = \"blob\"\nvisibility = \"public\"\n"),
    )
    .unwrap();
    fs::write(repo.join("blob.bin"), b"\0a").unwrap();
    test.run(&repo, &["update", "--pin", "blob"]).success();
    fs::write(repo.join("blob.bin"), b"\0bcde").unwrap();
    let diff = test.json(&repo, &["diff", "blob"]);
    assert_eq!(
        diff["diff"]["subject"],
        "Binary subject changed (2 to 5 bytes)."
    );
    assert_eq!(diff["diff"]["changes"], json!(["subject"]));
    fs::write(repo.join("blob.bin"), b"human-readable\n").unwrap();
    assert_eq!(
        test.json(&repo, &["diff", "blob"])["diff"]["subject"],
        "Subject changed."
    );
}

#[test]
fn gc_reports_corrupt_shared_chunks_without_pruning_the_snapshot() {
    let test = Test::new();
    let repo = test.init("corrupt-gc", false);
    let body = "recorded bytes\n";
    public(&repo, "notes", body);
    test.run(&repo, &["update", "--pin", "notes"]).success();
    let log = test.json(&repo, &["log", "notes"]);
    let object = log["log"][0]["record"]["adoption"]["content"]["snapshot"]["object"]
        .as_str()
        .unwrap();
    let store = repo.join(".evidence/objects/public/v1");
    let digest = evidence_client::ObjectId::of(body.as_bytes()).to_hex();
    let chunk = store.join("chunk").join(&digest[..2]).join(&digest[2..]);
    assert_eq!(fs::read(&chunk).unwrap(), body.as_bytes());
    test.run(&repo, &["gc"])
        .success()
        .stdout(predicate::str::contains("Checked "));
    fs::write(&chunk, "damaged").unwrap();

    let check = test.run(&repo, &["--json", "gc"]).code(1);
    let output: Value = serde_json::from_slice(&check.get_output().stdout).unwrap();
    let corrupt = output["gc"]["corrupt"].as_array().unwrap();
    assert!(
        corrupt.contains(&json!(format!("sha256:{digest}"))),
        "{output}"
    );
    assert!(corrupt.contains(&json!(object)), "{output}");
    assert_eq!(output["gc"]["removed"], 0);
    test.run(&repo, &["gc"])
        .code(1)
        .stdout(predicate::str::contains(format!(
            "Corrupt object sha256:{digest}"
        )));
    assert_eq!(fs::read_to_string(&chunk).unwrap(), "damaged");
    assert_eq!(fs::read_to_string(repo.join("notes.txt")).unwrap(), body);
    let status = test.json(&repo, &["status"]);
    for id in [format!("sha256:{digest}"), object.to_owned()] {
        assert!(
            status["status"]["distributed"]
                .as_array()
                .unwrap()
                .contains(&json!({
                    "id": id,
                    "code": "corrupt-object",
                    "message": "object verification failed"
                })),
            "{status}"
        );
    }
    fs::write(chunk, body).unwrap();
    assert_eq!(test.json(&repo, &["gc"])["gc"]["corrupt"], json!([]));
    assert_eq!(
        test.json(&repo, &["status"])["status"]["distributed"],
        json!([])
    );
}

#[test]
fn diff_and_revert_select_the_requested_recorded_revision() {
    let test = Test::new();
    let repo = test.init("author", false);
    public(&repo, "notes", "original\n");
    test.run(&repo, &["update", "--pin", "notes"]).success();
    let first = test.json(&repo, &["log", "notes"])["log"][0]["version"]
        .as_str()
        .unwrap()
        .to_owned();
    let first = format!("notes@{first}");
    fs::write(
        repo.join("notes.txt.evid"),
        format!(
            "\"$schema\" = {SCHEMA:?}\nid = \"notes\"\nvisibility = \"public\"\n[meta]\ntitle = \"New title\"\n"
        ),
    )
    .unwrap();
    fs::write(repo.join("notes.txt"), "revised\n").unwrap();
    test.run(&repo, &["update", "--pin", "notes"]).success();

    let diff = test.json(&repo, &["diff", &first, "notes"]);
    let diff = &diff["diff"];
    assert_eq!(diff["changes"], json!(["+meta.title", "subject"]));
    assert!(
        diff["definition"]
            .as_array()
            .unwrap()
            .contains(&json!("+meta.title"))
    );
    let subject = diff["subject"].as_str().unwrap();
    assert!(subject.contains("-original"), "{subject}");
    assert!(subject.contains("+revised"), "{subject}");
    test.run(&repo, &["diff", &first, "--stat"])
        .success()
        .stdout("+meta.title\nsubject\n");
    let definition = test.json(&repo, &["diff", &first, "--definition"]);
    assert_eq!(definition["diff"]["changes"], json!(["+meta.title"]));
    assert_eq!(definition["diff"]["subject"], Value::Null);
    let text = test.json(&repo, &["diff", &first, "--subject"]);
    assert_eq!(text["diff"]["changes"], json!(["subject"]));
    assert_eq!(text["diff"]["definition"], json!([]));
    assert_eq!(text["diff"]["subject"], subject);
    test.run(&repo, &["log", "notes", "--all"])
        .success()
        .stdout(predicate::str::contains(" pin "))
        .stdout(predicate::str::contains("+meta.title"));
    test.run(&repo, &["diff", &first, "another"])
        .failure()
        .stderr(predicate::str::contains("same evidence ID and path"));

    let reverted = test.json(&repo, &["revert", &first]);
    assert_eq!(reverted["revert"]["id"], "notes");
    let log = test.json(&repo, &["log", "notes"]);
    assert_eq!(log["log"][0]["version"], reverted["revert"]["version"]);
    assert_eq!(log["log"][0]["record"]["kind"], "revert");
    assert_eq!(
        fs::read_to_string(repo.join("notes.txt")).unwrap(),
        "original\n"
    );
    assert!(
        !fs::read_to_string(repo.join("notes.txt.evid"))
            .unwrap()
            .contains("New title")
    );
    assert_eq!(test.json(&repo, &["gc"])["gc"]["corrupt"], json!([]));
}

#[test]
fn overlapping_branch_edits_require_resolution_and_keep_both_parents_in_history() {
    let test = Test::new();
    let repo = test.init("author", false);
    public(&repo, "notes", "original\n");
    test.run(&repo, &["update", "--pin", "notes"]).success();
    test.run(&repo, &["branch", "proposal"]).success();
    test.run(&repo, &["switch", "proposal"]).success();
    fs::write(repo.join("notes.txt"), "proposal\n").unwrap();
    test.run(&repo, &["update", "--pin", "notes"]).success();
    let proposal = test.json(&repo, &["log", "notes"])["log"][0]["version"].clone();
    test.run(&repo, &["switch", "main"]).success();
    fs::write(repo.join("notes.txt"), "main edit\n").unwrap();
    test.run(&repo, &["update", "--pin", "notes"]).success();
    let main = test.json(&repo, &["log", "notes"])["log"][0]["version"].clone();
    test.run(&repo, &["merge", "proposal"])
        .code(1)
        .stdout(predicate::str::contains("conflict  notes"))
        .stdout(predicate::str::contains("subject"));
    assert_eq!(
        fs::read_to_string(repo.join("notes.txt")).unwrap(),
        "main edit\n"
    );
    let log = test.json(&repo, &["log", "notes"]);
    let conflict = &log["log"][0];
    assert_eq!(conflict["record"]["kind"], "conflict");
    assert_eq!(conflict["record"]["conflicts"], json!(["subject"]));
    let parents = conflict["record"]["parents"].as_array().unwrap();
    assert_eq!(parents.len(), 2);
    assert!(parents.contains(&main));
    assert!(parents.contains(&proposal));
    test.run(&repo, &["branch", "another"])
        .failure()
        .stderr(predicate::str::contains(
            "resolve the current branch before creating a branch",
        ));
    let diff = test.json(&repo, &["diff", "notes"]);
    let alternatives = diff["diff"]["subject"].as_str().unwrap();
    assert!(alternatives.contains("+main edit"));
    assert!(alternatives.contains("+proposal"));

    let relay = test.init("conflict-relay", true);
    test.remote(&repo, &relay);
    test.run(&repo, &["push"]).success();
    let reader = test.init("fresh-reader", false);
    test.remote(&reader, &relay);
    test.run(&reader, &["update"])
        .code(1)
        .stdout(predicate::str::contains("unresolved subject"));
    let reader_definition = reader.join("notes.txt.evid");
    assert!(!reader_definition.exists());
    assert!(!reader.join("notes.txt").exists());
    let unrelated = format!("\"$schema\" = {SCHEMA:?}\nid = 'different-notes'\n");
    fs::write(&reader_definition, &unrelated).unwrap();
    test.run(&reader, &["resolve", "notes"])
        .failure()
        .stderr(predicate::str::contains("notes.txt.evid already exists"));
    assert_eq!(fs::read_to_string(&reader_definition).unwrap(), unrelated);
    assert!(!reader.join("notes.txt").exists());
    fs::remove_file(&reader_definition).unwrap();
    test.run(&reader, &["resolve", "notes"]).success();
    assert_eq!(
        fs::read_to_string(&reader_definition).unwrap(),
        conflict["record"]["definition"].as_str().unwrap()
    );
    let reader_marked = fs::read_to_string(reader.join("notes.txt")).unwrap();
    assert_eq!(
        test.json(&reader, &["log", "notes"])["log"][0]["version"],
        conflict["version"]
    );

    test.run(&repo, &["resolve", "notes"])
        .success()
        .stdout(predicate::str::contains("Wrote conflict markers for notes"));
    let marked = fs::read_to_string(repo.join("notes.txt")).unwrap();
    assert_eq!(reader_marked, marked);
    assert_eq!(marked.matches("<<<<<<< evidence ").count(), 2);
    assert!(marked.contains("\nmain edit\n"));
    assert!(marked.contains("\nproposal\n"));
    test.run(&repo, &["update", "--pin", "notes"])
        .failure()
        .stderr(predicate::str::contains("still contains conflict markers"));
    assert_eq!(fs::read_to_string(repo.join("notes.txt")).unwrap(), marked);

    let result = test.json(&repo, &["resolve", "notes", "--take", "theirs"]);
    assert_eq!(result["resolve"]["id"], "notes");
    assert_eq!(
        fs::read_to_string(repo.join("notes.txt")).unwrap(),
        "proposal\n"
    );
    let log = test.json(&repo, &["log", "notes"]);
    assert_eq!(log["log"][0]["version"], result["resolve"]["version"]);
    assert_eq!(log["log"][0]["record"]["kind"], "resolve");
    assert_eq!(
        log["log"][0]["record"]["parents"],
        json!([conflict["version"]])
    );
}

#[test]
fn binary_conflicts_require_an_explicit_choice_and_preserve_raw_bytes() {
    let test = Test::new();
    let repo = test.init("author", false);
    let subject = repo.join("asset.txt");
    public(&repo, "asset", "original\n");
    test.run(&repo, &["update", "--pin", "asset"]).success();
    test.run(&repo, &["branch", "proposal"]).success();
    test.run(&repo, &["switch", "proposal"]).success();
    let proposal = [0xff, 0, 2, 0xfe];
    fs::write(&subject, proposal).unwrap();
    test.run(&repo, &["update", "--pin", "asset"]).success();
    test.run(&repo, &["switch", "main"]).success();
    let current = [0xff, 0, 1, 0xfe];
    fs::write(&subject, current).unwrap();
    test.run(&repo, &["update", "--pin", "asset"]).success();
    test.run(&repo, &["merge", "proposal"])
        .code(1)
        .stdout(predicate::str::contains("unresolved subject"));

    let conflict = test.json(&repo, &["log", "asset"])["log"][0]["version"].clone();
    let definition = fs::read(repo.join("asset.txt.evid")).unwrap();
    test.run(&repo, &["resolve", "asset"])
        .failure()
        .stderr(predicate::str::contains(
            "use resolve --take for binary or directory snapshots",
        ));
    assert_eq!(fs::read(&subject).unwrap(), current);
    assert_eq!(fs::read(repo.join("asset.txt.evid")).unwrap(), definition);
    assert_eq!(
        test.json(&repo, &["log", "asset"])["log"][0]["version"],
        conflict
    );

    let resolved = test.json(&repo, &["resolve", "asset", "--take", "theirs"]);
    assert_eq!(fs::read(subject).unwrap(), proposal);
    let log = test.json(&repo, &["log", "asset"]);
    assert_eq!(log["log"][0]["version"], resolved["resolve"]["version"]);
    assert_eq!(log["log"][0]["record"]["parents"], json!([conflict]));
}

#[test]
fn definition_conflicts_write_both_alternatives_and_record_manual_resolution() {
    let test = Test::new();
    let repo = test.init("definitions", false);
    public(&repo, "notes", "unchanged subject\n");
    let path = repo.join("notes.txt.evid");
    let original = fs::read_to_string(&path).unwrap();
    let define = |title: &str| {
        let text = format!("{original}[meta]\ntitle = {title:?}\n");
        fs::write(&path, &text).unwrap();
        text
    };
    define("Starting title");
    test.run(&repo, &["update", "--pin", "notes"]).success();
    test.run(&repo, &["branch", "proposal"]).success();
    test.run(&repo, &["switch", "proposal"]).success();
    define("Proposal title");
    test.run(&repo, &["update", "--pin", "notes"]).success();
    test.run(&repo, &["switch", "main"]).success();
    define("Main title");
    test.run(&repo, &["update", "--pin", "notes"]).success();
    test.run(&repo, &["merge", "proposal"])
        .code(1)
        .stdout(predicate::str::contains("meta.title"));
    let history = test.json(&repo, &["log", "notes"]);
    let conflict = &history["log"][0];
    assert_eq!(conflict["record"]["kind"], "conflict");
    assert_eq!(conflict["record"]["conflicts"], json!(["meta.title"]));

    test.run(&repo, &["resolve", "notes"]).success();
    let marked = fs::read_to_string(&path).unwrap();
    assert_eq!(marked.matches("# <<<<<<< evidence ").count(), 2);
    assert!(marked.contains("# title = \"Proposal title\"\n"));
    assert!(marked.contains("# title = \"Main title\"\n"));
    assert_eq!(
        fs::read_to_string(repo.join("notes.txt")).unwrap(),
        "unchanged subject\n"
    );
    let expected = define("Reviewed title");
    test.run(&repo, &["update"]).success();
    let history = test.json(&repo, &["log", "notes"]);
    let resolved = &history["log"][0]["record"];
    assert_eq!(resolved["kind"], "resolve");
    assert_eq!(resolved["parents"], json!([conflict["version"]]));
    assert_eq!(resolved["definition"], expected);
    assert_eq!(fs::read_to_string(path).unwrap(), expected);
    assert_eq!(
        fs::read_to_string(repo.join("notes.txt")).unwrap(),
        "unchanged subject\n"
    );
}

#[test]
fn reconstructs_the_recorded_source_and_replays_an_encrypted_directory() {
    let test = Test::new();
    let upstream = test.root.path().join("upstream");
    fs::create_dir(&upstream).unwrap();
    fs::write(upstream.join("1"), "original data from source\n").unwrap();
    fs::write(upstream.join("2"), "a newer source version\n").unwrap();
    fs::write(upstream.join("latest"), "1\n").unwrap();
    let author = test.init("author", false);
    let hub = test.init("hub", true);
    let up = upstream.to_str().unwrap();
    fs::write(
        author.join("raw.txt.evid"),
        format!(
            r#""$schema" = "{SCHEMA}"
id = "raw"

[evidence]
by = "fetch"

[commands.fetch]
run = ["sh", "-c", 'cp "$1/$(cat "$1/latest")" "$2"', "sh", {up:?}, "{{output}}"]

[commands.fetch.reproduce]
run = ["cp", "{up}/{{locate.version}}", "{{output}}"]
locate.version = ["cat", "{up}/latest"]
"#
        ),
    )
    .unwrap();
    fs::write(
        author.join("derived.evid"),
        format!(
            r#""$schema" = "{SCHEMA}"
id = "derived"
visibility = "confidential"

[evidence]
by = "generate"
from = ["raw"]

[commands.generate]
run = ["sh", "-c", 'mkdir "$1" && cp "$2" "$1/item.txt" && touch "$3"', "sh", "{{output}}", "{{input.raw}}", "{{root}}/generated.marker"]
"#
        ),
    )
    .unwrap();
    test.run(&author, &["update"]).success();
    test.remote(&author, &hub);
    test.run(&author, &["push"]).success();
    fs::write(upstream.join("latest"), "2\n").unwrap();
    let clone = test.key_holder("clone", &author, &hub);
    test.run(&clone, &["update"]).success();
    assert_eq!(
        fs::read_to_string(clone.join("raw.txt")).unwrap(),
        "original data from source\n"
    );
    assert_eq!(
        fs::read_to_string(clone.join("derived/item.txt")).unwrap(),
        "original data from source\n"
    );
    assert!(!clone.join("generated.marker").exists());
    let version = test.json(&hub, &["log", "raw"]);
    assert!(version["log"][0]["record"]["adoption"]["content"].is_null());
    let opened = test.json(&author, &["log", "raw"]);
    assert_eq!(
        opened["log"][0]["record"]["adoption"]["content"]["kind"],
        "located"
    );
    assert_eq!(
        opened["log"][0]["record"]["adoption"]["content"]["locator"]["version"],
        "1"
    );
    let derived = test.json(&hub, &["log", "derived"]);
    assert_eq!(
        derived["log"][0]["record"]["adoption"]["content"]["kind"],
        "confidential"
    );
    assert!(
        derived["log"][0]["record"]["adoption"]["content"]["project_key_wrap"].is_string(),
        "{derived}"
    );
    assert!(
        derived["log"][0]["record"]["adoption"]["content"]["inputs_wrap"].is_string(),
        "{derived}"
    );
    let derived_version = derived["log"][0]["version"].as_str().unwrap();
    let locked = test.json(
        &hub,
        &["diff", &format!("derived:item.txt@{derived_version}")],
    );
    assert_eq!(
        locked["diff"]["subject"],
        "Subject version is unreadable in this worktree."
    );
    assert!(locked["diff"]["claims"].as_array().unwrap().is_empty());
    let item = clone.join("derived/item.txt");
    fs::write(&item, "working copy edit\n").unwrap();
    let diff = test.json(&clone, &["diff", "derived:item.txt"]);
    assert_eq!(diff["diff"]["changes"], json!(["subject"]));
    assert_eq!(
        diff["diff"]["subject"],
        "--- a/derived/item.txt\n+++ b/derived/item.txt\n@@ -1,1 +1,1 @@\n-original data from source\n+working copy edit\n"
    );
    assert_eq!(fs::read_to_string(&item).unwrap(), "working copy edit\n");
    assert!(!clone.join("generated.marker").exists());
    fs::write(item, "original data from source\n").unwrap();

    let replay: evidence_client::ObjectId =
        derived["log"][0]["record"]["adoption"]["content"]["object"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
    let hash = replay.to_hex();
    let manifest = clone
        .join(".evidence/objects/confidential/v1/manifest")
        .join(&hash[..2])
        .join(&hash[2..]);
    let contents = fs::read(&manifest).unwrap();
    let client = evidence_client::Client::new(&clone);
    assert!(client.verify_store().unwrap().corrupt.is_empty());
    fs::remove_file(&manifest).unwrap();
    assert_eq!(client.verify_store().unwrap().corrupt, [replay.to_string()]);
    assert_eq!(
        fs::read_to_string(clone.join("derived/item.txt")).unwrap(),
        "original data from source\n"
    );
    fs::write(manifest, contents).unwrap();
    assert!(client.verify_store().unwrap().corrupt.is_empty());

    let git_dir = clone.join("derived/.git");
    fs::create_dir(&git_dir).unwrap();
    let head = git_dir.join("HEAD");
    let local_head = "ref: refs/heads/local-work\n";
    fs::write(&head, local_head).unwrap();
    test.run(&author, &["update", "--force", "--offline"])
        .success();
    assert_eq!(
        fs::read_to_string(author.join("derived/item.txt")).unwrap(),
        "a newer source version\n"
    );
    let first = format!("raw@{}", version["log"][0]["version"].as_str().unwrap());
    let difference = test.json(&author, &["diff", &first]);
    assert_eq!(difference["diff"]["changes"], json!(["locator"]));
    test.run(&author, &["diff", &first])
        .success()
        .stdout(predicate::str::is_match("(?m)^locator$").unwrap());
    test.run(&author, &["push"]).success();
    test.run(&clone, &["update"])
        .failure()
        .stderr(predicate::str::contains(
            "has local content; refusing to replace it",
        ));
    assert_eq!(fs::read_to_string(&head).unwrap(), local_head);
    assert_eq!(
        fs::read_to_string(clone.join("derived/item.txt")).unwrap(),
        "original data from source\n"
    );
    fs::remove_file(head).unwrap();
    fs::remove_dir(git_dir).unwrap();
    test.run(&clone, &["update"]).success();
    assert_eq!(
        fs::read_to_string(clone.join("derived/item.txt")).unwrap(),
        "a newer source version\n"
    );
    assert!(!clone.join("generated.marker").exists());

    fs::write(upstream.join("2"), "rewritten release\n").unwrap();
    let unreproduced = test.key_holder("unreproduced", &author, &hub);
    test.run(&unreproduced, &["update"])
        .code(1)
        .stdout(predicate::str::contains(
            "does not match the recorded acquisition",
        ));
    assert!(!unreproduced.join("raw.txt").exists());
    // With dual-wrap DEK, a project-key holder still restores `derived` via `project_key_wrap`.
    assert_eq!(
        fs::read_to_string(unreproduced.join("derived/item.txt")).unwrap(),
        "a newer source version\n"
    );
}

#[test]
fn merging_equivalent_confidential_replay_results_and_restoring_via_inputs_wrap() {
    let test = Test::new();
    let relay = test.init("relay", true);
    let left = test.init("left", false);
    let upstream = test.root.path().join("source.txt");
    fs::write(&upstream, "first input\n").unwrap();
    fs::write(
        left.join("raw.txt.evid"),
        format!(
            r#""$schema" = "{SCHEMA}"
id = "raw"

[evidence]
by = "fetch"

[commands.fetch]
run = ["cp", {:?}, "{{output}}"]

[commands.fetch.reproduce]
"#,
            upstream.to_str().unwrap()
        ),
    )
    .unwrap();
    fs::write(
        left.join("result.txt.evid"),
        format!(
            r#""$schema" = "{SCHEMA}"
id = "result"
visibility = "confidential"

[evidence]
by = "render"
from = ["raw"]

[commands.render]
stdout = true
run = ["sh", "-c", 'printf "%s\n" "$1"; cat "$2"', "sh", "{{env.EVIDENCE_TEST_LABEL}}", "{{input.raw}}"]
"#
        ),
    )
    .unwrap();
    let render = |repo: &Path, label: &str| {
        Command::new(env!("CARGO_BIN_EXE_evidence"))
            .current_dir(repo)
            .env("EVIDENCE_CONFIG_DIR", test.config.path())
            .env("EVIDENCE_TEST_LABEL", label)
            .args(["update", "--force", "--offline", "result"])
            .assert()
            .success();
        test.json(repo, &["log", "result"])["log"][0]["version"].clone()
    };
    test.run(&left, &["update", "--isolated", "raw"]).success();
    render(&left, "common render");
    test.remote(&left, &relay);
    test.run(&left, &["push"]).success();
    let right = test.key_holder("right", &left, &relay);
    test.run(&right, &["update"]);
    test.run(&right, &["update", "--offline", "--isolated", "raw"])
        .success();
    test.run(&right, &["update", "--offline"]).success();
    assert_eq!(
        fs::read_to_string(right.join("result.txt")).unwrap(),
        "common render\nfirst input\n"
    );

    // Both peers concurrently derive identical output under distinct random DEKs/salts.
    let left_version = render(&left, "shared render");
    test.run(&left, &["push"]).success();
    let right_version = render(&right, "shared render");
    assert_ne!(left_version, right_version);
    test.run(&right, &["push"]).success();
    Command::new(env!("CARGO_BIN_EXE_evidence"))
        .current_dir(&right)
        .env("EVIDENCE_CONFIG_DIR", test.config.path())
        .env("EVIDENCE_TEST_LABEL", "shared render")
        .arg("update")
        .assert()
        .success();

    assert_eq!(
        fs::read_to_string(right.join("result.txt")).unwrap(),
        "shared render\nfirst input\n"
    );
    let history = test.json(&right, &["log", "result"]);
    let merged = &history["log"][0]["record"];
    assert_eq!(merged["kind"], "merge");
    let parents = merged["parents"].as_array().unwrap();
    assert_eq!(parents.len(), 2);
    assert!(parents.contains(&left_version));
    assert!(parents.contains(&right_version));

    // A peer WITHOUT the project key who possesses the exact input snapshot restores via `inputs_wrap`;
    // a peer with neither the project key nor matching input bytes cannot decrypt it.
    let copy_peer_state = |dest: &Path| {
        copy_tree(
            &left.join(".evidence/distributed"),
            &dest.join(".evidence/distributed"),
        );
        copy_tree(
            &left.join(".evidence/objects/confidential"),
            &dest.join(".evidence/objects/confidential"),
        );
        fs::copy(left.join("raw.txt.evid"), dest.join("raw.txt.evid")).unwrap();
        fs::copy(left.join("result.txt.evid"), dest.join("result.txt.evid")).unwrap();
    };

    let input_holder = test.init("input-holder", false);
    copy_peer_state(&input_holder);
    test.run(&input_holder, &["update", "--offline", "--isolated", "raw"])
        .success();
    assert_eq!(
        fs::read_to_string(input_holder.join("raw.txt")).unwrap(),
        "first input\n"
    );
    let restored = test.json(&input_holder, &["update", "--offline"]);
    assert!(
        restored["update"]["restored"]
            .as_array()
            .unwrap()
            .contains(&json!("result")),
        "{restored}"
    );
    assert_eq!(
        fs::read_to_string(input_holder.join("result.txt")).unwrap(),
        "shared render\nfirst input\n"
    );

    let unauthorized = test.init("unauthorized", false);
    copy_peer_state(&unauthorized);
    fs::write(unauthorized.join("raw.txt"), "wrong input bytes\n").unwrap();
    let locked = test
        .run(
            &unauthorized,
            &["--json", "update", "--offline", "--isolated", "result"],
        )
        .code(1);
    let locked: Value = serde_json::from_slice(&locked.get_output().stdout).unwrap();
    assert!(
        locked["update"]["skipped"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["id"] == "result" && s["code"] == "locked-snapshot"),
        "{locked}"
    );
    assert!(!unauthorized.join("result.txt").exists());
}

#[test]
fn different_replay_results_for_equivalent_inputs_conflict() {
    let test = Test::new();
    let hub = test.init("hub", true);
    let alice = test.init("first", false);
    let source = test.root.path().join("origin.txt");
    fs::write(&source, "private but reproducible\n").unwrap();
    fs::write(
        alice.join("raw.txt.evid"),
        format!(
            r#""$schema" = "{SCHEMA}"
id = "raw"

[evidence]
by = "fetch"

[commands.fetch]
run = ["cp", {:?}, "{{output}}"]

[commands.fetch.reproduce]
"#,
            source.to_str().unwrap()
        ),
    )
    .unwrap();
    fs::write(
        alice.join("generated.txt.evid"),
        format!(
            r#""$schema" = "{SCHEMA}"
id = "generated"
visibility = "confidential"

[evidence]
by = "generate"
from = ["raw"]

[commands.generate]
run = ["sh", "-c", 'printf "%s\n" "$1" > "$2"', "sh", "{{env.EVIDENCE_TEST_VARIANT}}", "{{output}}"]
"#
        ),
    )
    .unwrap();
    let update = |dir: &Path, value: &str| {
        Command::new(env!("CARGO_BIN_EXE_evidence"))
            .current_dir(dir)
            .env("EVIDENCE_CONFIG_DIR", test.config.path())
            .env("EVIDENCE_TEST_VARIANT", value)
            .args(["update", "--force", "--offline", "generated"])
            .assert()
            .success();
    };
    test.run(&alice, &["update", "--isolated", "raw"]).success();
    update(&alice, "common");
    test.remote(&alice, &hub);
    test.run(&alice, &["push"]).success();
    let bob = test.key_holder("second", &alice, &hub);
    test.run(&bob, &["update"]);
    let mut chosen = Vec::new();
    for (dir, value) in [(&alice, "one"), (&bob, "two")] {
        update(dir, value);
        let log = test.json(dir, &["log", "generated"]);
        chosen.push((log["log"][0]["version"].as_str().unwrap().to_owned(), value));
        test.run(dir, &["push"]).success();
    }
    chosen.sort_unstable();

    // A peer holding the project key opens both dual-wrapped replay results directly and detects
    // the conflict without needing to reconstruct `raw` first.
    let reader = test.key_holder("third", &alice, &hub);
    test.run(&reader, &["update"]).code(1);
    assert!(!reader.join("generated.txt").exists());
    let history = test.json(&reader, &["log", "generated"]);
    let conflict = &history["log"][0]["record"];
    assert_eq!(conflict["kind"], "conflict");
    assert_eq!(conflict["conflicts"], json!(["subject"]));
    assert_eq!(conflict["parents"], json!([chosen[0].0, chosen[1].0]));
}

#[test]
fn restored_public_production_tracks_the_accepted_input_versions() {
    let test = Test::new();
    let author = test.init("author", false);
    public(&author, "scores", "16\n");
    fs::write(
        author.join("total.txt.evid"),
        format!(
            r#""$schema" = "{SCHEMA}"
id = "total"
visibility = "public"

[evidence]
by = "sum"
from = ["scores"]

[commands.sum]
run = ["cat", "{{input.scores}}"]
stdout = true
"#
        ),
    )
    .unwrap();
    test.run(&author, &["update", "--pin", "scores"]).success();
    test.run(&author, &["update", "--offline"]).success();
    let clone = test.clone(&author, "clone");
    assert_eq!(fs::read_to_string(clone.join("total.txt")).unwrap(), "16\n");
    fs::write(clone.join("scores.txt"), "17\n").unwrap();
    test.run(&clone, &["update", "--offline", "--pin", "scores"])
        .success();
    test.run(&clone, &["update", "--offline"]).success();
    assert_eq!(fs::read_to_string(clone.join("total.txt")).unwrap(), "17\n");
}

#[test]
fn a_confidential_head_leaves_no_plaintext_snapshot_to_restore() {
    let test = Test::new();
    let author = test.init("author", false);
    public(&author, "notes", "originally public\n");
    test.run(&author, &["update", "--pin", "notes"]).success();
    let reader = test.clone(&author, "reader");
    fs::write(author.join("notes.txt"), "now confidential\n").unwrap();
    fs::write(
        author.join("notes.txt.evid"),
        format!("\"$schema\" = {SCHEMA:?}\nid = 'notes'\nvisibility = 'local'\n"),
    )
    .unwrap();
    test.run(&author, &["update", "--offline", "--pin", "notes"])
        .success();
    let history = test.json(&author, &["log", "notes"]);
    assert!(history["log"][0]["record"]["adoption"]["content"].is_null());
    assert!(history["log"][0]["record"]["local_only"].is_string());
    fs::copy(
        author.join(".evidence/private/key"),
        reader.join(".evidence/private/key"),
    )
    .unwrap();
    test.run(&reader, &["update"]).success();
    assert!(!reader.join("notes.txt").exists());
    let fresh = test.clone(&author, "fresh");
    assert!(!fresh.join("notes.txt").exists());
}

#[test]
fn failed_revert_keeps_the_previous_branch_head() {
    let test = Test::new();
    let repo = test.init("author", false);
    public(&repo, "notes", "original\n");
    test.run(&repo, &["update", "--pin", "notes"]).success();
    let first = test.json(&repo, &["log", "notes"])["log"][0]["version"].clone();

    fs::rename(repo.join("notes.txt"), repo.join("moved.txt")).unwrap();
    fs::rename(repo.join("notes.txt.evid"), repo.join("moved.txt.evid")).unwrap();
    fs::write(repo.join("moved.txt"), "newer\n").unwrap();
    test.run(&repo, &["update", "--pin", "notes"]).success();
    let latest = test.json(&repo, &["log", "notes"])["log"][0]["version"].clone();

    fs::create_dir(repo.join("notes.txt.evid")).unwrap();
    test.run(
        &repo,
        &["revert", &format!("notes@{}", first.as_str().unwrap())],
    )
    .failure();
    assert_eq!(
        test.json(&repo, &["log", "notes"])["log"][0]["version"],
        latest
    );
    assert_eq!(
        fs::read_to_string(repo.join("moved.txt")).unwrap(),
        "newer\n"
    );
}

#[test]
fn records_transitive_replay_availability_when_only_the_reason_changes() {
    let test = Test::new();
    let author = test.init("author", false);
    let acquired = format!(
        r#""$schema" = "{SCHEMA}"
id = "source"

[evidence]
by = "fetch"

[commands.fetch]
run = ["sh", "-c", 'echo "input" > "$1"', "sh", "{{output}}"]

[commands.fetch.reproduce]
"#
    );
    let reconstruction = r#"run = ["sh", "-c", 'echo "$1" > "$2"', "sh", "{locate.release}", "{output}"]
locate.release = ["printf", "input"]
"#;
    let definition = author.join("source.txt.evid");
    fs::write(&definition, format!("{acquired}{reconstruction}")).unwrap();
    for (id, input) in [("middle", "source"), ("leaf", "middle")] {
        fs::write(
            author.join(format!("{id}.txt.evid")),
            format!(
                r#""$schema" = "{SCHEMA}"
id = {id:?}
visibility = "confidential"

[evidence]
by = "derive"
from = [{input:?}]

[commands.derive]
run = ["cp", "{{input.{input}}}", "{{output}}"]
"#
            ),
        )
        .unwrap();
    }
    public(&author, "unrelated", "unrelated\n");
    test.run(&author, &["update", "--offline"]).success();
    let leaf = || test.json(&author, &["log", "leaf"])["log"][0].clone();
    let before = leaf();
    assert_eq!(
        before["record"]["adoption"]["content"]["kind"],
        "confidential"
    );
    assert!(before["record"]["local_only"].is_null());

    fs::write(&definition, &acquired).unwrap();
    let capture = || {
        test.run(&author, &["update", "--offline", "--isolated", "unrelated"])
            .success();
    };
    capture();
    let local = leaf();
    assert_eq!(local["record"]["adoption"], before["record"]["adoption"]);
    assert_eq!(local["record"]["parents"][0], before["version"]);
    assert_eq!(
        local["record"]["local_only"],
        "replay needs the exact locally available bytes of middle"
    );
    capture();
    assert_eq!(leaf()["version"], local["version"]);

    fs::write(&definition, format!("{acquired}{reconstruction}")).unwrap();
    capture();
    let available = leaf();
    assert_eq!(available["record"]["parents"][0], local["version"]);
    assert!(available["record"]["local_only"].is_null());
}

#[test]
fn a_branch_without_edits_transfers_its_original_seed() {
    let test = Test::new();
    let author = test.init("author", false);
    let relay = test.init("relay", true);
    public(&author, "b", "base");
    test.run(&author, &["update", "--pin", "b"]).success();
    test.run(&author, &["branch", "draft"]).success();
    public(&author, "b", "new main");
    test.run(&author, &["update", "--pin", "b"]).success();
    test.remote(&author, &relay);
    test.run(&author, &["push"]).success();
    let reader = test.clone(&relay, "reader");
    test.run(&author, &["switch", "draft"]).success();
    test.run(&author, &["push"]).success();
    test.run(&reader, &["update", "--branch", "draft"])
        .success();
    test.run(&reader, &["switch", "draft"]).success();
    assert_eq!(fs::read(reader.join("b.txt")).unwrap(), b"base");
}

#[test]
fn a_failed_switch_can_be_retried_without_losing_the_old_branch() {
    let test = Test::new();
    let repo = test.init("repo", false);
    test.run(&repo, &["branch", "draft"]).success();
    test.run(&repo, &["switch", "draft"]).success();
    for id in ["a", "z"] {
        public(&repo, id, id);
    }
    test.run(&repo, &["update", "--pin", "a", "z"]).success();
    test.run(&repo, &["switch", "main"]).success();
    fs::create_dir(repo.join("z.txt.evid")).unwrap();
    test.run(&repo, &["switch", "draft"]).failure();
    assert_eq!(test.json(&repo, &["branch"])["branches"]["current"], "main");
    assert!(!repo.join("a.txt.evid").exists());
    fs::remove_dir(repo.join("z.txt.evid")).unwrap();
    test.run(&repo, &["switch", "draft"]).success();
    assert!(repo.join("a.txt.evid").is_file());
    assert!(repo.join("z.txt.evid").is_file());
}

#[test]
fn project_key_restores_a_private_note_without_exposing_its_definition_to_the_relay() {
    let test = Test::new();
    let origin = test.init("source", false);
    let relay = test.init("relay", true);
    let reader = test.init("reader", false);
    fs::write(origin.join("note.txt"), b"yes\n").unwrap();
    let definition = format!(
        "\"$schema\" = {SCHEMA:?}\nid = 'note'\n[meta]\ntitle = 'Private assessment heading'\n"
    );
    fs::write(origin.join("note.txt.evid"), &definition).unwrap();
    test.run(&origin, &["update", "--pin", "note"]).success();
    test.remote(&origin, &relay);
    test.run(&origin, &["push", "peer"]).success();
    let records_dir = relay.join(".evidence/distributed/records");
    let mut record_count = 0usize;
    let secret_hex = evidence_client::ObjectId::of(b"yes\n").to_hex();
    for bucket in fs::read_dir(&records_dir).unwrap() {
        let bucket = bucket.unwrap();
        for entry in fs::read_dir(bucket.path()).unwrap() {
            let wire = fs::read_to_string(entry.unwrap().path()).unwrap();
            let parsed: Value = serde_json::from_str(&wire).unwrap();
            assert!(
                parsed.get("definition").is_none() || parsed["definition"].as_str() == Some(""),
                "{wire}"
            );
            assert!(!wire.contains("Private assessment heading"), "{wire}");
            assert!(!wire.contains(&secret_hex), "{wire}");
            record_count += 1;
        }
    }
    assert!(record_count > 0);
    test.remote(&reader, &relay);
    test.run(&reader, &["update"]);
    assert!(!reader.join("note.txt.evid").exists());
    fs::copy(
        origin.join(".evidence/private/key"),
        reader.join(".evidence/private/key"),
    )
    .unwrap();
    test.run(&reader, &["update"]).success();
    assert_eq!(fs::read(reader.join("note.txt")).unwrap(), b"yes\n");
    assert_eq!(
        fs::read_to_string(reader.join("note.txt.evid")).unwrap(),
        definition
    );
}

#[test]
fn a_mirrored_definition_restores_its_project_relative_subject_on_another_peer() {
    let test = Test::new();
    let source = test.init("mirror-source", false);
    let remote = test.init("mirror-peer", true);
    test.remote(&source, &remote);
    fs::create_dir_all(source.join("evidence/docs")).unwrap();
    fs::create_dir_all(source.join("docs")).unwrap();
    fs::write(source.join("docs/page.md"), "mirror content\n").unwrap();
    fs::write(
        source.join("evidence/docs/page.md.evid"),
        format!(
            "\"$schema\" = {SCHEMA:?}\nid = 'page'\nsubject = '../../docs/page.md'\nvisibility = 'public'\n"
        ),
    )
    .unwrap();
    test.run(&source, &["update", "--offline"]).success();
    test.run(&source, &["update", "--offline", "--pin", "page"])
        .success();
    test.run(&source, &["push", "peer"]).success();
    let clone = test.clone(&remote, "mirror-clone");
    assert_eq!(
        fs::read_to_string(clone.join("docs/page.md")).unwrap(),
        "mirror content\n"
    );
    assert!(clone.join("evidence/docs/page.md.evid").is_file());
}
