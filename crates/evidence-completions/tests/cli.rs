#![allow(clippy::unwrap_used)]

use std::process::Command;

#[test]
fn each_shell_gets_its_own_dynamic_completion_script() {
    for (shell, registration) in [
        ("bash", "complete -F __evidence_complete evidence"),
        ("zsh", "#compdef evidence"),
        ("fish", "complete --command evidence --no-files"),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_evidence-completions"))
            .arg(shell)
            .output()
            .unwrap();
        assert!(output.status.success(), "{shell}: {:?}", output.stderr);
        assert!(output.stderr.is_empty(), "{shell}: {:?}", output.stderr);
        let script = String::from_utf8(output.stdout).unwrap();
        assert!(script.lines().any(|line| line.starts_with(registration)));
        assert!(script.contains("--list-cmds"));
        assert!(script.contains("--completion-helper"));
    }
}

#[test]
fn rejects_unrecognized_shells_without_writing_a_script() {
    let output = Command::new(env!("CARGO_BIN_EXE_evidence-completions"))
        .arg("unknown-shell")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains("unknown-shell"));
    for supported in ["bash", "zsh", "fish"] {
        assert!(error.contains(supported));
    }
}
