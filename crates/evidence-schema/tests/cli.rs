#![allow(clippy::unwrap_used)]

use std::process::Command;

#[test]
fn rejects_unknown_arguments_with_usage() {
    let output = Command::new(env!("CARGO_BIN_EXE_evidence-schema"))
        .arg("unknown")
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("usage: evidence-schema [--check]"),
        "{stderr}"
    );
}

#[test]
fn checks_published_schemas_from_unrelated_working_directory() {
    let other = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_evidence-schema"))
        .arg("--check")
        .current_dir(other.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
