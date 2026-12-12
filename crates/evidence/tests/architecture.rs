//! Structural invariant: verifies workspace package dependency directions against `AGENTS.md`.
//!
//! Target architecture (strict one-way DAG):
//! - `evidence-ledger`: no internal workspace dependencies
//! - `span-select`: no internal workspace dependencies
//! - `evidence-template`: portable template evaluation, no internal dependencies
//! - `evidence` (Core): `evidence-ledger`, `span-select`, `evidence-template`
//! - Extensions (`assess`, `daemon`, `reconcile`, `completions`, `graph`, `wiki`, `knowledge`):
//!   `evidence` only (never `evidence-client`, `evidence-ledger`, or `span-select`)
//! - `evidence-client`: `evidence`
//! - `evidence-cli`: `evidence-client` (never `evidence` or `evidence-ledger`)
//! - `evidence-gui`: `evidence-client` + registered Extensions (never `evidence` or `evidence-ledger`)
//! - `evidence-schema`: `evidence`, `evidence-assess` (single-purpose published schema generator)
#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

#[test]
fn workspace_dependency_directions_match_agents_architecture() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");

    // Allowed internal dependencies per package (normal dependencies), matching AGENTS.md strictly.
    let allowed_internal: &[(&str, &[&str])] = &[
        ("evidence-ledger", &[]),
        ("span-select", &[]),
        ("evidence-template", &[]),
        (
            "evidence",
            &["evidence-ledger", "span-select", "evidence-template"],
        ),
        ("evidence-client", &["evidence"]),
        ("evidence-cli", &["evidence-client"]),
        // Extensions -> Core (`evidence`) strictly, with zero side-channel internal dependencies.
        ("evidence-assess", &["evidence"]),
        ("evidence-completions", &["evidence"]),
        ("evidence-daemon", &["evidence"]),
        ("evidence-reconcile", &["evidence"]),
        ("evidence-graph", &["evidence"]),
        ("evidence-wiki", &["evidence"]),
        ("evidence-knowledge", &["evidence"]),
        // GUI host -> Client + registered Extensions
        (
            "evidence-gui",
            &["evidence-client", "evidence-assess", "evidence-graph"],
        ),
        ("evidence-schema", &["evidence", "evidence-assess"]),
    ];

    // Allowed internal dev-dependencies beyond normal allowed edges (explicitly documented).
    let allowed_dev_extra: &[(&str, &[&str])] = &[("evidence-knowledge", &["evidence-reconcile"])];

    let mut seen = BTreeSet::new();
    for manifest in ["Cargo.toml", "experimental/Cargo.toml"] {
        let output = Command::new(env!("CARGO"))
            .args([
                "metadata",
                "--offline",
                "--no-deps",
                "--format-version",
                "1",
                "--manifest-path",
                manifest,
            ])
            .current_dir(&root)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let metadata: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        for package in metadata["packages"].as_array().unwrap() {
            let name = package["name"].as_str().unwrap();
            assert_ne!(
                name, "evidence-extension",
                "Extension trait belongs in Core (`evidence`), not a separate crate"
            );
            assert_ne!(
                name, "evidence-transport",
                "Transport belongs inside `evidence-ledger`, not a separate crate"
            );
            assert_ne!(
                name, "xtask",
                "Generic `xtask` entry point is retired; use standard Cargo tools or dedicated crates"
            );
            let Some((_, allowed)) = allowed_internal.iter().find(|(pkg, _)| *pkg == name) else {
                continue;
            };
            let dev_extra = allowed_dev_extra
                .iter()
                .find(|(pkg, _)| *pkg == name)
                .map_or(&[][..], |(_, deps)| *deps);
            seen.insert(name.to_owned());
            for dep in package["dependencies"].as_array().unwrap() {
                let kind = dep["kind"].as_str();
                let target = dep["name"].as_str().unwrap();
                if name == "evidence-client" && kind != Some("dev") {
                    assert_ne!(
                        target, "frogql",
                        "`evidence-client` must not depend on `frogql`; graph queries live in Core"
                    );
                }
                let is_internal = target == "evidence"
                    || target.starts_with("evidence-")
                    || target == "span-select";
                if is_internal {
                    let permitted = allowed.contains(&target)
                        || (kind == Some("dev") && dev_extra.contains(&target));
                    assert!(
                        permitted,
                        "forbidden {kind:?} dependency edge: `{name}` -> `{target}` (allowed: {allowed:?}, dev_extra: {dev_extra:?})"
                    );
                }
            }
        }
    }
    for required in [
        "evidence-ledger",
        "evidence",
        "evidence-client",
        "evidence-cli",
        "evidence-assess",
        "evidence-daemon",
        "evidence-graph",
        "evidence-reconcile",
        "evidence-completions",
        "evidence-schema",
        "evidence-wiki",
        "evidence-knowledge",
        "evidence-gui",
    ] {
        assert!(seen.contains(required), "missing package `{required}`");
    }
}

fn walk_rs_sources(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "tests") {
                continue;
            }
            walk_rs_sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Strip `#[cfg(test)]` tail modules from a Rust source file so boundary guards inspect only
/// production code (without false positives from unit tests).
fn prod_source(text: &str) -> &str {
    text.split("\n#[cfg(test)]").next().unwrap_or(text)
}

#[test]
fn lower_layers_do_not_leak_upper_layer_concepts_or_bypass_client() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");

    // 1. Ledger must remain domain-agnostic: no Core stream prefixes, Core/CLI env vars,
    //    or Core "ProjectKey" concepts.
    let mut ledger_files = Vec::new();
    walk_rs_sources(&root.join("crates/evidence-ledger/src"), &mut ledger_files);
    for file in ledger_files {
        let text = std::fs::read_to_string(&file).unwrap();
        let prod = prod_source(&text);
        for forbidden in ["\"ev_\"", "EVIDENCE_TLS_", "ProjectKey", ".evid"] {
            assert!(
                !prod.contains(forbidden),
                "Ledger boundary leak: `{}` contains forbidden Core token `{forbidden}`",
                file.display()
            );
        }
    }

    // 2. span-select is strictly span selection, never assessment coverage.
    let mut span_files = Vec::new();
    walk_rs_sources(&root.join("crates/span-select/src"), &mut span_files);
    for file in span_files {
        let text = std::fs::read_to_string(&file).unwrap();
        let prod = prod_source(&text);
        for forbidden in ["Coverage", "coverage"] {
            assert!(
                !prod.contains(forbidden),
                "span-select boundary leak: `{}` contains forbidden token `{forbidden}`",
                file.display()
            );
        }
    }

    // 3. Core must never expose Extension-specific domain names or backdoors.
    let mut core_files = Vec::new();
    walk_rs_sources(&root.join("crates/evidence/src"), &mut core_files);
    for file in core_files {
        let text = std::fs::read_to_string(&file).unwrap();
        let prod = prod_source(&text);
        for forbidden in [
            "EvaluationRecord",
            "record_evaluation",
            "ignore_runtime_paths",
            "evidence-assess",
            "evidence-wiki",
        ] {
            assert!(
                !prod.contains(forbidden),
                "Core boundary leak: `{}` contains forbidden Extension token `{forbidden}`",
                file.display()
            );
        }
    }

    // 4. Client must encapsulate Core's Project instead of re-exporting it to applications.
    let mut client_files = Vec::new();
    walk_rs_sources(&root.join("crates/evidence-client/src"), &mut client_files);
    for file in client_files {
        let text = std::fs::read_to_string(&file).unwrap();
        let prod = prod_source(&text);
        assert!(
            !prod.contains("pub fn project(") && !prod.contains("pub fn project_for_status("),
            "Client encapsulation leak: `{}` exposes Core `Project` directly",
            file.display()
        );
        for line in prod.lines() {
            assert!(
                !(line.contains("pub use") && line.contains("Project")),
                "Client encapsulation leak: `{}` re-exports `Project`: {line}",
                file.display()
            );
        }
    }

    // 5. Applications (CLI / GUI) must not import or invoke Core Project or internal assess report fns.
    for app_dir in ["crates/evidence-cli/src", "experimental/evidence-gui/src"] {
        let mut app_files = Vec::new();
        walk_rs_sources(&root.join(app_dir), &mut app_files);
        for file in app_files {
            if file
                .file_name()
                .is_some_and(|n| n.to_string_lossy().ends_with("_tests.rs"))
            {
                continue;
            }
            let text = std::fs::read_to_string(&file).unwrap();
            let prod = prod_source(&text);
            for forbidden in [
                "evidence_client::Project",
                "evidence_assess::report::coverage",
                "evidence_assess::report::usage",
                "AssessmentFile::read_pair",
            ] {
                assert!(
                    !prod.contains(forbidden),
                    "Application bypass leak: `{}` contains forbidden `{forbidden}`",
                    file.display()
                );
            }
        }
    }
}
