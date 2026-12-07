//! Structural invariant: verifies workspace package dependency directions against `AGENTS.md`.
//!
//! Target architecture (strict one-way DAG):
//! - `evidence-ledger`: no internal workspace dependencies
//! - `span-select`: no internal workspace dependencies
//! - `evidence` (Core): `evidence-ledger`, `span-select`
//! - Extensions (`assess`, `daemon`, `reconcile`, `completions`, `graph`, `wiki`, `knowledge`):
//!   `evidence` (plus utilities like `span-select`), never `evidence-client` or `evidence-ledger`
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
        ("evidence", &["evidence-ledger", "span-select"]),
        ("evidence-client", &["evidence"]),
        ("evidence-cli", &["evidence-client"]),
        // Extensions -> Core (`evidence`)
        ("evidence-assess", &["evidence", "span-select"]),
        ("evidence-completions", &["evidence"]),
        ("evidence-daemon", &["evidence"]),
        ("evidence-reconcile", &["evidence"]),
        ("evidence-graph", &["evidence"]),
        ("evidence-wiki", &["evidence"]),
        ("evidence-knowledge", &["evidence", "span-select"]),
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
                        "`evidence-client` must not depend on `frogql`; graph queries live in `evidence-graph`"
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
