#![allow(clippy::unwrap_used)]

use super::*;

#[test]
fn splits_names_into_words() {
    assert_eq!(words("HTTPServerData"), ["http", "server", "data"]);
    assert_eq!(words("base_dir"), ["base", "dir"]);
    assert_eq!(words("evidence-model"), ["evidence", "model"]);
    assert_eq!(words("RunContext"), ["run", "context"]);
    assert_eq!(words("sectionX"), ["section", "x"]);
}

#[test]
fn finds_banned_words_and_plurals() {
    assert_eq!(banned_word("UserManager"), Some("manager"));
    assert_eq!(banned_word("evidence-engine"), Some("engine"));
    assert_eq!(banned_word("helpers"), Some("helper"));
    assert_eq!(banned_word("Services"), Some("service"));
    assert_eq!(banned_word("database"), None, "whole words only");
    assert_eq!(banned_word("RunReport"), None);
    assert_eq!(banned_word("evidence"), None);
    assert_eq!(banned_word("core_utils"), Some("core"));
}

#[test]
fn finds_definitions_not_uses() {
    let file: syn::File = syn::parse_str(
        "use x::Model as M; use y::{Thing as DataThing};
         struct Pair { base_dir: u8 }
         fn run() { let info = other::core::thing(); handler(); }",
    )
    .unwrap();
    let mut names = Names::default();
    names.visit_file(&file);
    let banned: Vec<_> = names
        .0
        .iter()
        .filter_map(|(_, n)| banned_word(n).map(|w| (n.as_str(), w)))
        .collect();
    assert_eq!(
        banned,
        [
            ("DataThing", "data"),
            ("base_dir", "base"),
            ("info", "info")
        ]
    );
}

#[test]
fn checks_manifest_and_rust_definitions_with_file_and_line_numbers() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir(root.join("core")).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"wiki-core\"\n\n[[bin]]\nname = \"wiki-engine\"\n",
    )
    .unwrap();
    std::fs::write(root.join("core/notes.md"), "No Rust definitions.").unwrap();
    std::fs::write(
        root.join("wiki.rs"),
        concat!(
            "// ReaderModel is defined below\n",
            "use external::{ReaderModel_suffix, suffix_ReaderModel}; struct ReaderModelExtra;\n",
            "struct ReaderModel(u8);\n",
            "enum Input { Models }\n",
            "trait Service { fn manage(&self); }\n",
            "impl Input { fn base(&self) {} }\n",
            "type Helper = u32;\n",
            "const CORE: u8 = 0;\n",
            "static DATA: u8 = 0;\n",
            "mod service {}\n",
            "macro_rules! helpers { () => {} }\n",
            "fn run<Model, const BASE: usize>() {}\n",
        ),
    )
    .unwrap();
    for skipped in [
        "target",
        ".git",
        "corpus",
        "artifacts",
        "coverage",
        "snapshots",
    ] {
        let path = root.join(skipped);
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("bad.rs"), "invalid Rust syntax").unwrap();
    }
    let findings = check(root).unwrap();
    let lines: Vec<_> = findings
        .iter()
        .map(|finding| finding.to_string().replace('\\', "/"))
        .collect();
    assert_eq!(
        lines,
        [
            "Cargo.toml:2: package `wiki-core` uses `core`",
            "Cargo.toml:5: package `wiki-engine` uses `engine`",
            "core/notes.md: path `core` uses `core`",
            "wiki.rs:2: struct `ReaderModelExtra` uses `model`",
            "wiki.rs:3: struct `ReaderModel` uses `model`",
            "wiki.rs:4: variant `Models` uses `model`",
            "wiki.rs:5: trait `Service` uses `service`",
            "wiki.rs:5: fn `manage` uses `manage`",
            "wiki.rs:6: fn `base` uses `base`",
            "wiki.rs:7: type `Helper` uses `helper`",
            "wiki.rs:8: const `CORE` uses `core`",
            "wiki.rs:9: static `DATA` uses `data`",
            "wiki.rs:10: mod `service` uses `service`",
            "wiki.rs:11: macro `helpers` uses `helper`",
            "wiki.rs:12: type parameter `Model` uses `model`",
            "wiki.rs:12: const parameter `BASE` uses `base`",
        ]
    );
}

#[test]
fn reports_the_path_when_rust_or_manifest_syntax_is_invalid() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let source = root.join("wiki.rs");
    std::fs::write(&source, "fn {").unwrap();
    assert_eq!(check(root).unwrap_err().to_string(), "parsing wiki.rs");
    std::fs::remove_file(source).unwrap();
    std::fs::write(root.join("Cargo.toml"), "[package").unwrap();
    assert_eq!(check(root).unwrap_err().to_string(), "Cargo.toml");
}
