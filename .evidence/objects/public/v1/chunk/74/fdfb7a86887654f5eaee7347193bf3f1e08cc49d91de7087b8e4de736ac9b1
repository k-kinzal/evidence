#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use std::path::Path;

use evidence::format::{ContentMode, Format, Output, RefVersion, Selector, Severity};
use evidence::format::{evid_path, parse, render, subject_path};

fn fixture(name: &str) -> String {
    std::fs::read_to_string(Path::new("tests/fixtures").join(name)).unwrap()
}

#[test]
fn parses_every_shape() {
    for (name, mode, label, verifier) in [
        (
            "source.json.evid",
            ContentMode::Produced,
            "produced",
            Some("jq"),
        ),
        ("derived.json.evid", ContentMode::Produced, "produced", None),
        ("authored.md.evid", ContentMode::Editable, "editable", None),
        ("generated.md.evid", ContentMode::Produced, "produced", None),
    ] {
        let parsed = parse(&fixture(name), Path::new(name));
        assert!(
            parsed.diagnostics.is_empty(),
            "{name}: {:?}",
            parsed.diagnostics
        );
        let file = parsed.file.unwrap();
        let found = file.content_mode();
        assert_eq!(found, mode, "{name}");
        assert_eq!(found.to_string(), label, "{name}");
        assert_eq!(
            file.verify.as_ref().map(evidence::format::Action::program),
            verifier,
            "{name}"
        );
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
fn claims_references_and_inputs() {
    let file = parse(&fixture("authored.md.evid"), Path::new("a"))
        .file
        .unwrap();
    assert_eq!(
        file.claim_ref_ids(false),
        vec!["service-map", "vulns-filtered"]
    );
    assert_eq!(
        file.claim_ref_ids(true),
        vec!["service-map", "vulns-filtered"]
    );
    let claim = &file.claims[1];
    assert_eq!(claim.select, Selector::Lines("40-58".parse().unwrap()));
    assert!(matches!(
        claim.evidence[0].version(),
        RefVersion::Revision(_)
    ));
    assert!(
        claim.evidence[0]
            .key()
            .starts_with("vulns-filtered#json_pointer=/findings/12@sha256:1111")
    );
    assert_eq!(file.primary.len(), 1);

    let derived = parse(&fixture("derived.json.evid"), Path::new("d"))
        .file
        .unwrap();
    assert_eq!(derived.input_ids(), vec!["vulns-raw", "sbom-app"]);
    assert_eq!(derived.productions[0].inputs[1].name(), "sbom");

    let generated = parse(&fixture("generated.md.evid"), Path::new("g"))
        .file
        .unwrap();
    let render = generated.production("render").unwrap();
    assert_eq!(render.writes, vec![Output::Subject, Output::Claims]);
    assert!(render.owns("api.get-users") && !render.owns("intro"));

    let mixed = parse(
        r"version = 1
id = 'report'

[[productions]]
name = 'build'
writes = ['subject']
inputs = [
  { ref = 'fixed-only', revision = 'sha256:1111111111111111111111111111111111111111111111111111111111111111' },
  'current',
  { ref = 'current', as = 'duplicate' },
  'other',
]
run = ['cp', '{input.current}', '{output}']

[[claims]]
id = 'sample'
select = { lines = '1' }
evidence = [
  { ref = 'fixed-only', revision = 'sha256:1111111111111111111111111111111111111111111111111111111111111111' },
  'current',
]
",
        Path::new("report.txt.evid"),
    );
    assert!(mixed.diagnostics.is_empty(), "{:?}", mixed.diagnostics);
    let mixed = mixed.file.unwrap();
    assert_eq!(mixed.input_ids(), ["current", "other"]);
    assert_eq!(mixed.claim_ref_ids(false), ["fixed-only", "current"]);
    assert_eq!(mixed.claim_ref_ids(true), ["current"]);
}

#[test]
fn definitions_reject_unknown_versions() {
    let parsed = parse("version = 2\nid = \"subject\"\n", Path::new("subject.evid"));
    assert!(parsed.file.is_none());
    assert!(
        parsed
            .diagnostics
            .iter()
            .any(|d| d.pointer.as_deref() == Some("/version")),
        "{:?}",
        parsed.diagnostics
    );
}

#[test]
fn semantic_and_schema_errors_have_lines_and_pointers() {
    let text = "version = 1\nid = \"x\"\n\n[[productions]]\nname = \"p\"\nwrites = [\"subject\"]\nrun = [\"curl\"]\ninterval = 5\n";
    let parsed = parse(text, Path::new("bad.evid"));
    assert!(parsed.has_errors());
    assert_eq!(parsed.diagnostics[0].code, "schema");

    let invalid_id = parse("version = 1\nid = 'Upper Case'\n", Path::new("bad.evid"));
    let id = invalid_id
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.pointer.as_deref() == Some("/id"))
        .unwrap();
    assert_eq!(id.line, Some(2));
    assert_eq!(id.severity, Severity::Error);
    assert!(id.message.contains("invalid id `Upper Case`"));

    let invalid = parse(
        r"version = 1
id = 'Upper Case'
[[productions]]
name = 'build'
writes = ['claims']
namespace = 'bad..segment'
run = ['printf', 'data']
",
        Path::new("bad.evid"),
    );
    assert!(invalid.file.is_none());
    let id = invalid
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.pointer.as_deref() == Some("/id"))
        .unwrap();
    assert_eq!(id.line, Some(2));
    let namespace = invalid
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.pointer.as_deref() == Some("/productions/0/namespace"))
        .unwrap();
    assert_eq!(namespace.line, Some(6));
    assert!(
        namespace
            .message
            .contains("invalid namespace `bad..segment`")
    );
}

#[test]
fn environment_placeholders_are_allowed_in_commands_and_rejected_in_stored_locators() {
    let definition = r#"version = 1
id = "snapshot"

[[productions]]
name = "fetch"
acquisition = true
writes = ["subject"]
run = ["cp", "{env.INPUT_FILE}", "{output}"]
reconstruct = ["cp", "{locator.path}", "{output}"]
locator = { path = "source.txt" }
"#;
    let file = Path::new("snapshot.txt.evid");
    let parsed = parse(definition, file);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let parsed_file = parsed.file.unwrap();
    let production = parsed_file.production("fetch").unwrap();
    assert_eq!(production.run[1], "{env.INPUT_FILE}");
    assert_eq!(production.reconstruct[1], "{locator.path}");

    let forbidden = definition.replace("path = \"source.txt\"", "path = \"{env.INPUT_FILE}\"");
    let parsed = parse(&forbidden, file);
    assert!(parsed.has_errors());
    assert_eq!(parsed.diagnostics.len(), 1, "{:?}", parsed.diagnostics);
    let diagnostic = &parsed.diagnostics[0];
    assert_eq!(diagnostic.code, "placeholder");
    assert_eq!(
        diagnostic.pointer.as_deref(),
        Some("/productions/0/locator/path")
    );
    assert_eq!(diagnostic.file.as_deref(), Some(file));
    assert!(
        diagnostic
            .message
            .contains("not allowed in a locator value")
    );
    assert!(
        diagnostic
            .message
            .contains("environment variables may hold secrets")
    );
}

#[test]
fn unknown_fields_and_production_rules() {
    let parsed = parse("version = 1\nid = \"x\"\ncolour = 1\n", Path::new("x"));
    assert!(parsed.diagnostics.iter().any(|d| d.code == "schema"));
    let parsed = parse(
        "version = 1\nid = \"x\"\nkind = \"source\"\n",
        Path::new("x"),
    );
    assert!(
        parsed.diagnostics.iter().any(|d| d.code == "schema"),
        "the definition schema rejects kind"
    );

    let two_writers = "version = 1\nid = \"x\"\n[[productions]]\nname = \"a\"\nwrites = [\"subject\"]\nrun = [\"true\"]\n[[productions]]\nname = \"b\"\nwrites = [\"subject\"]\nrun = [\"true\"]\n";
    let codes: Vec<_> = parse(two_writers, Path::new("x"))
        .diagnostics
        .iter()
        .map(|d| d.code)
        .collect();
    assert!(codes.contains(&"subject-writers"), "{codes:?}");

    let no_namespace = "version = 1\nid = \"x\"\n[[productions]]\nname = \"a\"\nwrites = [\"claims\"]\nrun = [\"true\"]\n";
    assert!(parse(no_namespace, Path::new("x")).has_errors());
}

#[test]
fn claim_rules() {
    let text = "version = 1\nid = \"r\"\n\n[[claims]]\nid = \"a\"\nselect = { lines = \"1-2\" }\nevidence = []\n\n[[claims]]\nid = \"a\"\nselect = { lines = \"3\" }\nevidence = [\"x\"]\n";
    let parsed = parse(text, Path::new("r.md.evid"));
    let msgs: Vec<_> = parsed
        .diagnostics
        .iter()
        .map(|d| (d.code, d.line))
        .collect();
    assert!(
        msgs.iter().any(|(c, l)| *c == "claim" && *l == Some(4)),
        "{msgs:?}"
    );
    assert!(msgs.contains(&("duplicate", Some(9))), "{msgs:?}");
}

#[test]
fn rejects_misconfigured_productions_and_references_at_the_offending_fields() {
    let text = r#"version = 1
id = "report"
subject = "report.md.evid"

[[productions]]
name = "render"
writes = ["subject", "subject"]
namespace = "derived"
inputs = ["report", { ref = "other", as = "report", extensions.assess.satisfies = "ready" }]
run = [" "]
reconstruct = ["cp", "{locator.version}", "{output}"]

[[productions]]
name = "render"
writes = ["claims"]
namespace = "claims"
run = ["echo", "{output}"]
cwd = "{locator.home}"
stdin = "{input.source.snapshot}"
env = { REQUEST = "{input.other}" }

[[productions]]
name = "empty"
writes = []
run = ["echo"]

[[extensions.assess.requirements]]
id = "ready"
select = { lines = "1" }

[[extensions.assess.requirements]]
id = "ready"
select = { lines = "3" }

[[claims]]
id = "remark"
select = { lines = "2" }
evidence = [{ ref = "source", extensions.assess.satisfies = "" }]
"#;
    let path = Path::new("reports/broken.md.evid");
    let parsed = parse(text, path);
    assert!(parsed.file.is_none());
    for (code, pointer, line, message) in [
        (
            "subject",
            "/subject",
            3,
            "must name the file or directory described",
        ),
        (
            "production",
            "/productions/0/writes",
            7,
            "lists an output twice",
        ),
        (
            "namespace",
            "/productions/0/namespace",
            8,
            "does not write claims",
        ),
        (
            "cycle",
            "/productions/0/inputs/0",
            9,
            "cannot read its current version",
        ),
        (
            "duplicate",
            "/productions/0/inputs/1",
            9,
            "input name `report` is used twice",
        ),
        ("run", "/productions/0/run", 10, "needs a program"),
        (
            "reconstruct-acquisition",
            "/productions/0/reconstruct",
            11,
            "needs an acquisition with public locator values",
        ),
        (
            "reconstruct-placeholder",
            "/productions/0/reconstruct/1",
            11,
            "unknown locator placeholder `{locator.version}`",
        ),
        (
            "duplicate",
            "/productions/1/name",
            14,
            "production name `render` is used twice",
        ),
        (
            "placeholder",
            "/productions/1/run/1",
            17,
            "does not write the subject",
        ),
        (
            "placeholder",
            "/productions/1/cwd",
            18,
            "only used in reconstruct",
        ),
        (
            "placeholder",
            "/productions/1/stdin",
            19,
            "does not name an input",
        ),
        (
            "placeholder",
            "/productions/1/env/REQUEST",
            20,
            "does not name an input",
        ),
        (
            "production",
            "/productions/2/writes",
            24,
            "must name `subject`, `claims`, or both",
        ),
    ] {
        let diagnostic = parsed
            .diagnostics
            .iter()
            .find(|d| d.code == code && d.pointer.as_deref() == Some(pointer));
        assert!(
            diagnostic.is_some_and(|d| {
                d.severity == Severity::Error
                    && d.file.as_deref() == Some(path)
                    && d.line == Some(line)
                    && d.message.contains(message)
            }),
            "expected {code} at {path:?}:{line} {pointer}: {message}; got {diagnostic:?}\n{:?}",
            parsed.diagnostics
        );
    }
}

#[test]
fn definitions_reject_embedded_state() {
    let text = "version = 1\nid = \"source\"\n\n# ---- Managed by `evidence`. Do not edit below this line. ----\n[state]\n";
    let parsed = parse(text, Path::new("subject.evid"));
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
fn evidence_inspection_preserves_core_fields_and_keeps_wire_annotations_intact() {
    let path = Path::new("review.md.evid");
    let text = r#"version = 1
id = "review"
title = "Review"

[[claims]]
id = "checked"
select = { lines = 1 }
evidence = [{ ref = "source", extensions.assess.satisfies = "signoff" }]
extensions.assess.broad = "A cross-cutting claim."

[extensions.example]
summary = "Added by an extension"

[extensions.wiki]
kind = "term"
"#;
    let mut original = parse(text, path).file.unwrap();
    let mut generated = original.claims[0].clone();
    generated.id = "findings.generated".into();
    original
        .state
        .get_or_insert_default()
        .generated
        .insert("scan".into(), vec![generated]);

    let view = original.evidence_definition();
    assert_eq!(view.title.as_deref(), Some("Review"));
    assert!(view.extensions.is_empty());
    assert!(serde_json::to_value(&view).unwrap().get("wiki").is_none());
    for (claim, _) in view.all_claims() {
        assert_eq!(claim.evidence[0].id(), "source");
        assert!(claim.extensions.is_empty());
        assert!(claim.evidence[0].extension("assess").is_none());
    }
    assert!(view.claim("findings.generated").is_some());

    let rendered = render(&original).unwrap();
    let original_doc: toml::Table = toml::from_str(text).unwrap();
    let rendered_doc: toml::Table = toml::from_str(&rendered).unwrap();
    assert_eq!(rendered_doc["extensions"], original_doc["extensions"]);
    assert_eq!(parse(&rendered, path).file.unwrap().claims, original.claims);
}

#[test]
fn published_schemas_have_ids_and_strip_nulls() {
    let evid = evidence::format::evid_schema();
    let config = evidence::format::config_schema();
    assert_eq!(
        evid["$id"],
        "https://evidence-cli.github.io/schemas/evid.schema.json"
    );
    assert_eq!(
        config["$id"],
        "https://evidence-cli.github.io/schemas/config.schema.json"
    );
    assert_eq!(evid["properties"]["version"]["const"], 1);
    assert!(evid["properties"]["title"]["type"] == "string");
    assert!(config["properties"]["store"].is_object());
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
    let published: Vec<&str> = expected.iter().map(|(name, _)| *name).collect();
    for entry in std::fs::read_dir(&schemas_dir).unwrap() {
        let entry = entry.unwrap();
        let file = entry.file_name().to_string_lossy().into_owned();
        assert!(
            !entry.file_type().unwrap().is_dir(),
            "unexpected directory schemas/{file}; run `cargo run -p evidence-schema`"
        );
        if file.ends_with(".schema.json") {
            assert!(
                published.contains(&file.as_str()),
                "orphan schema schemas/{file}; run `cargo run -p evidence-schema`"
            );
        }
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

/// Diagnostics are a user interface: their codes, locations, and wording are snapshot-tested.
#[test]
fn diagnostics_snapshot() {
    let cases = [
        (
            "schema.json.evid",
            "version = 1\nid = \"raw\"\n\n[[productions]]\nname = \"fetch\"\nwrites = [\"subject\"]\nrun = [\"curl\", \"-o\", \"{output}\", \"https://example.com\"]\ninterval = \"soon\"\n",
        ),
        (
            "semantic.md.evid",
            "version = 1\nid = \"Bad Id\"\n\n[[claims]]\nid = \"c\"\nselect = { lines = \"1-2\" }\nevidence = [\"x\"]\n\n[[claims]]\nid = \"c\"\nselect = { lines = \"3\" }\nevidence = [{ ref = \"x\", as = \"y\" }]\n",
        ),
        ("syntax.json.evid", "version = 1\nid = \n"),
        (
            "command.json.evid",
            "version = 1\nid = \"c\"\n[[productions]]\nname = \"t\"\nwrites = [\"subject\"]\ninputs = [\"raw\"]\nrun = [\"jq\", \".\", \"{input.raw}\", \"{input.sbom}\", \"{outptu}\", \"{claims}\"]\nlocator = { token = \"{env.TOKEN}\", commit = [] }\n[verify]\nrun = [\"test\", \"-s\", \"{output}\"]\nstdout = true\n",
        ),
        (
            "namespaces.json.evid",
            "version = 1\nid = \"n\"\n[[productions]]\nname = \"a\"\nwrites = [\"claims\"]\nnamespace = \"gen\"\nrun = [\"true\"]\n[[productions]]\nname = \"b\"\nwrites = [\"claims\"]\nnamespace = \"gen.sub\"\nrun = [\"true\"]\n[[claims]]\nid = \"gen.mine\"\nselect = { lines = \"1\" }\nevidence = [\"x\"]\n",
        ),
        ("invalid-version.json.evid", "version = 2\nid = \"d\"\n"),
    ];
    let mut out = String::new();
    for (name, text) in cases {
        let parsed = evidence::format::parse(text, Path::new(name));
        out.push_str(&format!("## {name}\n"));
        for d in &parsed.diagnostics {
            out.push_str(&format!("{d}\n"));
        }
    }
    insta::assert_snapshot!(out);
}
