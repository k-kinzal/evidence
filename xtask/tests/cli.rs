#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::process::Command;

#[test]
fn rejects_unknown_or_missing_tasks_with_usage() {
    for task in [None, Some("unknown-task")] {
        let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .args(task)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        let diagnostic = String::from_utf8(output.stderr).unwrap();
        assert!(diagnostic.contains("usage: cargo xtask schemas [--check] | vocabulary"));
        assert!(diagnostic.contains("unknown or missing task"));
    }
}

#[test]
fn checks_the_published_schemas_from_an_unrelated_working_directory() {
    let scratch = tempfile::tempdir().unwrap();
    let schemas = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("schemas");
    let files = ["evid.schema.json", "config.schema.json"];
    let before = files.map(|name| std::fs::read(schemas.join(name)).unwrap());
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["schemas", "--check"])
        .current_dir(scratch.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty());
    assert!(output.stderr.is_empty());
    assert_eq!(
        files.map(|name| std::fs::read(schemas.join(name)).unwrap()),
        before
    );
    assert!(!scratch.path().join("schemas").exists());
}
