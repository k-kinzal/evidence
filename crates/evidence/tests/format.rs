#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use std::path::Path;

use evidence::format::{
    EVID_SCHEMA_URL, Format, FromRefs, KnowledgeOrigin, RefVersion, Selector, Severity, evid_path,
    parse, render, subject_path,
};

fn fixture(name: &str) -> String {
    std::fs::read_to_string(Path::new("tests/fixtures").join(name)).unwrap()
}

#[test]
fn parses_every_shape() {
    for (name, mode, label, verifier) in [
        (
            "source.json.evid",
            KnowledgeOrigin::Generated,
            "generated",
            Some("jq"),
        ),
        (
            "derived.json.evid",
            KnowledgeOrigin::Generated,
            "generated",
            None,
        ),
        (
            "authored.md.evid",
            KnowledgeOrigin::Written,
            "written",
            None,
        ),
        (
            "generated.md.evid",
            KnowledgeOrigin::Generated,
            "generated",
            None,
        ),
    ] {
        let parsed = parse(&fixture(name), Path::new(name));
        assert!(
            parsed.diagnostics.is_empty(),
            "{name}: {:?}",
            parsed.diagnostics
        );
        let file = parsed.file.unwrap();
        let found = file.origin();
        assert_eq!(found, mode, "{name}");
        assert_eq!(found.to_string(), label, "{name}");
        let actual_verifier = file
            .subject_producer()
            .and_then(|(_, _, cmd)| cmd)
            .and_then(|cmd| cmd.verify.as_ref())
            .map(evidence::format::VerifyCommand::program);
        assert_eq!(actual_verifier, verifier, "{name}");
    }
}

#[test]
fn infers_subject_formats_from_existing_files_and_directories() {
    let dir = tempfile::tempdir().unwrap();
    for (name, body, kind, text) in [
        ("records.JSON", b"{}".as_slice(), Format::Json, true),
        ("events.NDJSON", b"{}\n", Format::Jsonl, true),
        ("config.TOML", b"version = 1\n", Format::Toml, true),
        ("report.MARKDOWN", b"# Report\n", Format::Markdown, true),
        ("table.CSV", b"column\nvalue\n", Format::Csv, true),
        ("table.tsv", b"column\tvalue\n", Format::Tsv, true),
        ("config.yml", b"ready: true\n", Format::Yaml, true),
        ("feed.RSS", b"<rss/>", Format::Xml, true),
        ("page.HTM", b"<p>Page</p>", Format::Html, true),
        ("payload.bin", b"\0payload\0", Format::Binary, false),
        ("archive", b"\0archive\0", Format::Binary, false),
    ] {
        let path = dir.path().join(name);
        std::fs::write(&path, body).unwrap();
        let detected = Format::from_path(&path);
        assert_eq!(detected, kind, "{name}");
        assert_eq!(detected.is_text(), text, "{name}");
    }

    let directory = dir.path().join("folder.JSON");
    std::fs::create_dir(&directory).unwrap();
    let detected = Format::from_path(&directory);
    assert_eq!(detected, Format::Directory);
    assert!(!detected.is_text());
}

#[test]
fn evidence_entries_references_and_commands() {
    let file = parse(&fixture("authored.md.evid"), Path::new("a"))
        .file
        .unwrap();
    let citations = file.citations();
    assert_eq!(citations.len(), 2);
    let second = citations[1];
    assert_eq!(second.at, Some(Selector::Lines("40-58".parse().unwrap())));
    let refs = second.from.refs();
    assert!(matches!(refs[0].version(), RefVersion::Revision(_)));
    assert!(refs[0].key().starts_with("vulns-filtered@sha256:1111"));
    assert!(refs[0].key().ends_with("#json:/findings/12"));

    let derived = parse(&fixture("derived.json.evid"), Path::new("d"))
        .file
        .unwrap();
    let (entry, cmd_name, cmd) = derived.subject_producer().unwrap();
    assert_eq!(cmd_name, "transform");
    assert!(cmd.is_some());
    let entries = entry.from.entries();
    assert_eq!(entries.len(), 2);
    assert_eq!(FromRefs::input_name(entries[0].0, entries[0].1), "sbom");
    assert_eq!(FromRefs::input_name(entries[1].0, entries[1].1), "vulns");

    let generated = parse(&fixture("generated.md.evid"), Path::new("g"))
        .file
        .unwrap();
    assert_eq!(generated.citations().len(), 1);
    assert_eq!(generated.subject_producer().unwrap().1, "render");
}

#[test]
fn definitions_reject_missing_or_unknown_schema_url() {
    let missing = parse("id = \"subject\"\n", Path::new("subject.evid"));
    assert!(missing.file.is_none());
    assert!(missing.has_errors());

    let unknown = parse(
        "\"$schema\" = \"https://evidence-cli.github.io/schemas/v2/evid.schema.json\"\nid = \"subject\"\n",
        Path::new("subject.evid"),
    );
    assert!(unknown.file.is_none());
    assert!(
        unknown
            .diagnostics
            .iter()
            .any(|d| d.pointer.as_deref() == Some("/$schema")),
        "{:?}",
        unknown.diagnostics
    );
}

#[test]
fn semantic_and_schema_errors_have_lines_and_pointers() {
    let text = format!(
        "\"$schema\" = \"{EVID_SCHEMA_URL}\"\nid = \"x\"\n[evidence]\nby = \"p\"\n[commands.p]\nrun = [\"curl\"]\n[commands.p.refresh]\ninterval = 5\n"
    );
    let parsed = parse(&text, Path::new("bad.evid"));
    assert!(parsed.has_errors());
    assert_eq!(parsed.diagnostics[0].code, "schema");

    let invalid_id = parse(
        &format!("\"$schema\" = \"{EVID_SCHEMA_URL}\"\nid = 'Upper Case'\n"),
        Path::new("bad.evid"),
    );
    let id = invalid_id
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.pointer.as_deref() == Some("/id"))
        .unwrap();
    assert_eq!(id.line, Some(2));
    assert_eq!(id.severity, Severity::Error);
    assert!(id.message.contains("invalid id `Upper Case`"));
}

#[test]
fn environment_placeholders_are_allowed_in_commands_and_rejected_in_stored_locators() {
    let definition = format!(
        "\"$schema\" = \"{EVID_SCHEMA_URL}\"\n\
id = \"snapshot\"\n\
\n\
[evidence]\n\
by = \"fetch\"\n\
\n\
[commands.fetch]\n\
run = [\"cp\", \"{{env.INPUT_FILE}}\", \"{{output}}\"]\n\
\n\
[commands.fetch.reproduce]\n\
locate = {{ path = \"source.txt\" }}\n\
run = [\"cp\", \"{{locate.path}}\", \"{{output}}\"]\n"
    );
    let file = Path::new("snapshot.txt.evid");
    let parsed = parse(&definition, file);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let parsed_file = parsed.file.unwrap();
    let cmd = parsed_file.commands.get("fetch").unwrap();
    assert_eq!(cmd.run[1], "{env.INPUT_FILE}");
    assert_eq!(cmd.reproduce.as_ref().unwrap().run[1], "{locate.path}");

    let forbidden = definition.replace("path = \"source.txt\"", "path = \"{env.INPUT_FILE}\"");
    let parsed = parse(&forbidden, file);
    assert!(parsed.has_errors());
    assert_eq!(parsed.diagnostics.len(), 1, "{:?}", parsed.diagnostics);
    let diagnostic = &parsed.diagnostics[0];
    assert_eq!(diagnostic.code, "placeholder");
    assert_eq!(
        diagnostic.pointer.as_deref(),
        Some("/commands/fetch/reproduce/locate/path")
    );
    assert_eq!(diagnostic.file.as_deref(), Some(file));
    assert!(
        diagnostic.message.contains("locate") && diagnostic.message.contains("secrets"),
        "{}",
        diagnostic.message
    );
}

#[test]
fn unknown_fields_and_command_rules() {
    let parsed = parse(
        &format!("\"$schema\" = \"{EVID_SCHEMA_URL}\"\nid = \"x\"\ncolour = 1\n"),
        Path::new("x"),
    );
    assert!(parsed.diagnostics.iter().any(|d| d.code == "schema"));

    let two_producers = format!(
        "\"$schema\" = \"{EVID_SCHEMA_URL}\"\n\
[[evidence]]\nby = \"a\"\n\
[[evidence]]\nby = \"b\"\n\
[commands.a]\nrun = [\"true\"]\n\
[commands.b]\nrun = [\"true\"]\n"
    );
    let codes: Vec<_> = parse(&two_producers, Path::new("x"))
        .diagnostics
        .iter()
        .map(|d| d.code)
        .collect();
    assert!(codes.contains(&"subject-writers"), "{codes:?}");

    let unused_cmd =
        format!("\"$schema\" = \"{EVID_SCHEMA_URL}\"\n[commands.orphan]\nrun = [\"true\"]\n");
    assert!(
        parse(&unused_cmd, Path::new("x"))
            .diagnostics
            .iter()
            .any(|d| d.code == "command-unused")
    );
}

#[test]
fn evidence_entry_rules() {
    let text = format!(
        "\"$schema\" = \"{EVID_SCHEMA_URL}\"\n\
id = \"r\"\n\
\n\
[[evidence]]\n\
id = \"a\"\n\
at = \"lines:1-2\"\n\
from = []\n\
\n\
[[evidence]]\n\
id = \"a\"\n\
at = \"lines:3\"\n\
from = [\"x\"]\n"
    );
    let parsed = parse(&text, Path::new("r.md.evid"));
    let codes: Vec<_> = parsed.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"evidence"), "{:?}", parsed.diagnostics);
    assert!(codes.contains(&"duplicate"), "{:?}", parsed.diagnostics);
}

#[test]
fn definitions_reject_embedded_state() {
    let text = format!(
        "\"$schema\" = \"{EVID_SCHEMA_URL}\"\nid = \"source\"\n\n# ---- Managed by `evidence`. Do not edit below this line. ----\n[state]\n"
    );
    let parsed = parse(&text, Path::new("subject.evid"));
    assert!(parsed.file.is_none());
    assert!(
        parsed
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message.contains("state"))
    );
}

#[test]
fn subject_paths() {
    assert_eq!(
        subject_path(Path::new("a/data.json.evid")).unwrap(),
        Path::new("a/data.json")
    );
    assert_eq!(
        subject_path(Path::new("repo.evid")).unwrap(),
        Path::new("repo")
    );
    assert!(subject_path(Path::new(".evid")).is_none());
    assert_eq!(evid_path(Path::new("x/y.md")), Path::new("x/y.md.evid"));
}

#[test]
fn render_round_trips() {
    for name in [
        "derived.json.evid",
        "authored.md.evid",
        "generated.md.evid",
        "source.json.evid",
    ] {
        let file = parse(&fixture(name), Path::new("x")).file.unwrap();
        let rendered = render(&file).unwrap();
        let again = parse(&rendered, Path::new("x"));
        assert!(
            again.diagnostics.is_empty(),
            "{rendered}\n{:?}",
            again.diagnostics
        );
        assert_eq!(again.file.unwrap(), file, "{name}");
    }
}

#[test]
fn evidence_definition_strips_opaque_meta_while_render_preserves_it() {
    let path = Path::new("review.md.evid");
    let text = format!(
        "\"$schema\" = \"{EVID_SCHEMA_URL}\"\n\
id = \"review\"\n\
\n\
[[evidence]]\n\
id = \"checked\"\n\
at = \"lines:1\"\n\
from = [\"source\"]\n\
\n\
[meta]\n\
title = \"Review\"\n\
kind = \"term\"\n"
    );
    let original = parse(&text, path).file.unwrap();
    let view = original.evidence_definition();
    assert!(view.meta.is_empty());
    assert_eq!(view.citations().len(), 1);
    assert_eq!(view.citations()[0].from.refs()[0].target, "source");

    let rendered = render(&original).unwrap();
    let again = parse(&rendered, path).file.unwrap();
    assert_eq!(again.meta, original.meta);
    assert_eq!(again.evidence, original.evidence);
}

#[test]
fn published_schemas_have_ids_and_strip_nulls() {
    let evid = evidence::format::evid_schema();
    let config = evidence::format::config_schema();
    assert_eq!(evid["$id"], EVID_SCHEMA_URL);
    assert_eq!(
        config["$id"],
        "https://evidence-cli.github.io/schemas/config.schema.json"
    );
    let definition = &evid["$defs"]["Definition"];
    assert_eq!(
        definition["properties"]["$schema"]["const"],
        EVID_SCHEMA_URL
    );
    assert!(definition["properties"]["meta"].is_object());
    assert!(config["properties"]["store"].is_object());
}

#[test]
fn the_published_schema_accepts_placeholders_only_in_templates() {
    let validator = jsonschema::validator_for(&evidence::format::evid_schema()).unwrap();
    let template = serde_json::json!({
        "$schema": EVID_SCHEMA_URL,
        "id": "repo.${/name}",
        "subject": "repos/${/name}",
        "format": "${/format}",
        "visibility": "${/visibility}",
        "each": { "from": "./repos.json", "key": "/name" },
        "evidence": { "by": "clone" },
        "commands": { "clone": { "run": ["git", "clone", "${/url}", "{output}"], "stdout": "${/capture}" } },
    });
    assert!(validator.is_valid(&template));
    let mut definition = template.clone();
    definition.as_object_mut().unwrap().remove("each");
    assert!(!validator.is_valid(&definition));
    let mut unknown = template.clone();
    unknown["each"]["unknown"] = serde_json::json!(true);
    assert!(!validator.is_valid(&unknown));
    let mut no_subject = template;
    no_subject.as_object_mut().unwrap().remove("subject");
    assert!(!validator.is_valid(&no_subject));
}

#[test]
fn published_schemas_match_committed_files() {
    let schemas_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas");
    let expected = [
        ("evid.schema.json", evidence::format::evid_schema()),
        ("config.schema.json", evidence::format::config_schema()),
    ];
    for (name, schema) in &expected {
        let path = schemas_dir.join(name);
        let actual = std::fs::read_to_string(&path).unwrap_or_else(|e| {
            panic!(
                "missing published schema {}: {e}; run `cargo run -p evidence-schema`",
                path.display()
            )
        });
        let rendered = format!("{}\n", serde_json::to_string_pretty(schema).unwrap());
        assert_eq!(
            actual, rendered,
            "published schema schemas/{name} is out of date; run `cargo run -p evidence-schema`"
        );
    }
}

#[test]
fn configuration_omits_default_policies_and_round_trips_explicit_ones() {
    use evidence::format::Config;

    let defaults = serde_json::to_value(Config::default()).unwrap();
    assert!(defaults.get("daemon").is_none());
    assert!(defaults.get("gc").is_none());

    let configured = toml::from_str::<Config>(
        r#"
[extensions.daemon]
receive = true
push_bytes = 1024
peer_bytes = 8192

[extensions.daemon.write]
main = ["127.0.0.1/32"]

[gc]
auto = true
"#,
    )
    .unwrap();
    let saved = serde_json::to_value(&configured).unwrap();
    assert_eq!(saved["extensions"]["daemon"]["receive"], true);
    assert_eq!(saved["extensions"]["daemon"]["push_bytes"], 1024);
    assert_eq!(saved["extensions"]["daemon"]["peer_bytes"], 8192);
    assert_eq!(
        saved["extensions"]["daemon"]["write"]["main"],
        serde_json::json!(["127.0.0.1/32"])
    );
    assert_eq!(saved["gc"]["auto"], true);
    assert_eq!(serde_json::from_value::<Config>(saved).unwrap(), configured);
}

#[test]
fn diagnostics_report_clear_codes_and_locations() {
    let cases = [
        (
            "schema.json.evid",
            format!(
                "\"$schema\" = \"{EVID_SCHEMA_URL}\"\nid = \"raw\"\n[evidence]\nby = \"fetch\"\n[commands.fetch]\nrun = [\"curl\", \"-o\", \"{{output}}\", \"https://example.com\"]\n[commands.fetch.refresh]\ninterval = \"soon\"\n"
            ),
            "schema",
        ),
        (
            "semantic.md.evid",
            format!(
                "\"$schema\" = \"{EVID_SCHEMA_URL}\"\nid = \"Bad Id\"\n[[evidence]]\nid = \"c\"\nat = \"lines:1-2\"\nfrom = [\"x\"]\n[[evidence]]\nid = \"c\"\nat = \"lines:3\"\nfrom = [\"y\"]\n"
            ),
            "duplicate",
        ),
        ("syntax.json.evid", "\"$schema\" = \n".to_owned(), "toml"),
        (
            "command.json.evid",
            format!(
                "\"$schema\" = \"{EVID_SCHEMA_URL}\"\nid = \"c\"\n[evidence]\nfrom = [\"raw\"]\nby = \"t\"\n[commands.t]\nrun = [\"jq\", \".\", \"{{input.raw}}\", \"{{input.sbom}}\", \"{{outptu}}\"]\n[commands.t.reproduce]\nlocate = {{ token = \"{{env.TOKEN}}\", commit = [] }}\n"
            ),
            "placeholder",
        ),
        (
            "invalid-schema.json.evid",
            "\"$schema\" = \"https://example.com/unknown.json\"\nid = \"d\"\n".to_owned(),
            "version",
        ),
    ];
    for (name, text, expected_code) in cases {
        let parsed = evidence::format::parse(&text, Path::new(name));
        assert!(
            parsed.diagnostics.iter().any(|d| d.code == expected_code),
            "{name}: expected `{expected_code}`, got {:?}",
            parsed.diagnostics
        );
    }
}
