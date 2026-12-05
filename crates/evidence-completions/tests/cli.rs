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

        // Syntax-check generated shell scripts when the shell is available on the host.
        if matches!(shell, "bash" | "zsh") {
            let tmp = std::env::temp_dir().join(format!(
                "evidence-completion-check-{}-{shell}.sh",
                std::process::id()
            ));
            std::fs::write(&tmp, &script).unwrap();
            if let Ok(check) = Command::new(shell).args(["-n"]).arg(&tmp).output() {
                assert!(
                    check.status.success(),
                    "{shell} -n failed: {}",
                    String::from_utf8_lossy(&check.stderr)
                );
            }
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

#[test]
fn extension_trait_generates_scripts_directly() {
    use evidence::Extension as _;
    use evidence_completions::{Completions, Shell};

    let ext = Completions;
    for shell in [Shell::Bash, Shell::Zsh, Shell::Fish] {
        let script = ext.call(std::path::Path::new("."), shell).unwrap();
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
