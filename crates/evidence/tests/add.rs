#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::PathBuf;

use evidence::{AddOptions, Error, Project, Scaffold};

fn options(subject: impl Into<PathBuf>, scaffold: Scaffold) -> AddOptions {
    AddOptions {
        subject: subject.into(),
        evid: None,
        scaffold,
        id: None,
        title: None,
        run: Vec::new(),
        stdout: false,
        inputs: Vec::new(),
        interval: None,
        tags: Vec::new(),
    }
}

#[test]
fn removing_a_definition_honors_the_subject_retention_option() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = Project::init(dir.path()).unwrap();
    for (name, keep) in [("kept", true), ("removed", false)] {
        let path = project.root().join(name);
        fs::write(&path, name).unwrap();
        let definition = project.add(&options(name, Scaffold::Authored)).unwrap();
        project.remove(name, keep, false).unwrap();
        assert_eq!(path.exists(), keep);
        assert!(!definition.exists());
    }
}

#[test]
fn adds_an_editable_definition_without_changing_its_subject() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = Project::init(dir.path()).unwrap();
    let root = project.root().to_path_buf();
    let filename = "Report 2026.md";
    fs::write(root.join(filename), "# Existing report\n").unwrap();
    let mut opts = options(filename, Scaffold::Authored);
    opts.title = Some("The \"2026\" report".into());
    opts.tags = vec!["monthly".into(), "published".into()];
    let created = project.add(&opts).unwrap();
    assert_eq!(created, root.join("Report 2026.md.evid"));
    assert_eq!(
        fs::read_to_string(root.join(filename)).unwrap(),
        "# Existing report\n"
    );
    let parsed = project.find(filename).unwrap();
    assert!(
        parsed.id.starts_with("ev_"),
        "expected opaque Ledger ID, got {}",
        parsed.id
    );
    assert!(parsed.definition.id.is_none());
    assert_eq!(
        parsed
            .definition
            .meta
            .get("title")
            .and_then(serde_json::Value::as_str),
        Some("The \"2026\" report")
    );
    assert_eq!(
        parsed.definition.meta.get("tags"),
        Some(&serde_json::json!(["monthly", "published"]))
    );
    assert_eq!(parsed.subject_path, root.join(filename));
    assert!(parsed.definition.commands.is_empty());
    assert!(
        fs::read_to_string(created)
            .unwrap()
            .contains("# [[evidence]]")
    );
    for (name, scaffold) in [
        ("authored", Some(Scaffold::Authored)),
        ("source", Some(Scaffold::Source)),
        ("derived", Some(Scaffold::Derived)),
        ("unsupported", None),
    ] {
        assert_eq!(Scaffold::parse(name), scaffold);
    }
}

#[cfg(unix)]
#[test]
fn authored_template_adds_a_command_for_run_or_inputs() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = Project::init(dir.path()).unwrap();
    let mut command = options("note.txt", Scaffold::Authored);
    command.id = Some("note".into());
    command.run = vec!["printf".into(), "generated note\n".into()];
    command.stdout = true;
    project.add(&command).unwrap();
    let (entry, cmd_name, cmd) = project
        .get("note")
        .unwrap()
        .definition
        .subject_producer()
        .unwrap();
    let cmd = cmd.unwrap();
    assert_eq!(cmd_name, "generate");
    assert!(entry.from.is_empty() && cmd.stdout);
    let report = project.update(&evidence::UpdateOptions::default()).unwrap();
    assert!(!report.has_failures(), "{report:?}");
    assert_eq!(
        fs::read(project.root().join("note.txt")).unwrap(),
        b"generated note\n"
    );

    let mut scaffold = options("derived.txt", Scaffold::Authored);
    scaffold.id = Some("derived".into());
    scaffold.inputs = vec!["note".into()];
    project.add(&scaffold).unwrap();
    let (entry, cmd_name, cmd) = project
        .get("derived")
        .unwrap()
        .definition
        .subject_producer()
        .unwrap();
    let cmd = cmd.unwrap();
    assert_eq!(cmd_name, "generate");
    assert_eq!(
        entry
            .from
            .refs()
            .into_iter()
            .map(evidence::format::Reference::target)
            .collect::<Vec<_>>(),
        ["note"]
    );
    assert_eq!(cmd.run, ["program", "--write-to", "{output}"]);
    assert!(!project.root().join("derived.txt").exists());
}

#[cfg(unix)]
#[test]
fn a_derived_definition_with_a_separate_path_produces_its_subject() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = Project::init(dir.path()).unwrap();
    let root = project.root().to_path_buf();
    fs::write(root.join("source.txt"), "the input was preserved\n").unwrap();
    let mut src_opts = options("source.txt", Scaffold::Authored);
    src_opts.id = Some("source".into());
    project.add(&src_opts).unwrap();
    let mut opts = options("out/result.txt", Scaffold::Derived);
    opts.evid = Some("definitions/result.evid".into());
    opts.id = Some("result".into());
    opts.run = vec!["cat".into(), "{input.source}".into()];
    opts.stdout = true;
    opts.inputs = vec!["source".into()];
    opts.interval = Some("1h".into());
    let created = project.add(&opts).unwrap();
    assert_eq!(created, root.join("definitions/result.evid"));
    let knowledge = project.get("result").unwrap();
    assert_eq!(
        knowledge.definition.subject.as_deref(),
        Some("../out/result.txt")
    );
    assert_eq!(knowledge.subject_path, root.join("out/result.txt"));
    let (entry, cmd_name, cmd) = knowledge.definition.subject_producer().unwrap();
    let cmd = cmd.unwrap();
    assert_eq!(cmd_name, "transform");
    assert_eq!(
        entry
            .from
            .refs()
            .into_iter()
            .map(evidence::format::Reference::target)
            .collect::<Vec<_>>(),
        ["source"]
    );
    assert!(cmd.stdout);
    assert!(cmd.interval().is_some());
    let report = project.update(&evidence::UpdateOptions::default()).unwrap();
    assert!(!report.has_failures(), "{report:?}");
    assert_eq!(
        fs::read_to_string(root.join("out/result.txt")).unwrap(),
        "the input was preserved\n"
    );
}

#[test]
fn preserves_existing_files_and_refuses_invalid_definitions() {
    let dir = tempfile::tempdir().unwrap();
    let external = tempfile::tempdir().unwrap();
    let mut project = Project::init(dir.path()).unwrap();
    let root = project.root().to_path_buf();
    let mut first_opts = options("notes.md", Scaffold::Authored);
    first_opts.id = Some("notes".into());
    let existing = project.add(&first_opts).unwrap();
    let original = fs::read(&existing).unwrap();
    for (opts, message) in [
        (options("notes.md", Scaffold::Authored), "already exists"),
        (
            AddOptions {
                id: Some("notes".into()),
                ..options("other.md", Scaffold::Authored)
            },
            "already used",
        ),
        (
            AddOptions {
                evid: Some(".evid".into()),
                ..options("other.md", Scaffold::Authored)
            },
            "evidence files are named",
        ),
        (
            AddOptions {
                evid: Some(external.path().join("escape.evid")),
                ..options("other.md", Scaffold::Authored)
            },
            "outside the project",
        ),
        (
            AddOptions {
                id: Some("bad id".into()),
                ..options("other.md", Scaffold::Authored)
            },
            "invalid id",
        ),
        (
            AddOptions {
                interval: Some("not a duration".into()),
                ..options("other.md", Scaffold::Source)
            },
            "the new evidence file would be invalid",
        ),
    ] {
        let err = project.add(&opts).unwrap_err();
        assert!(
            matches!(&err, Error::Invalid(text) if text.contains(message)),
            "{err}"
        );
        assert_eq!(fs::read(&existing).unwrap(), original);
        assert!(!root.join("other.md.evid").exists());
        assert!(!external.path().join("escape.evid").exists());
        assert!(!root.join(".evid").exists());
    }
}

#[test]
fn adds_and_removes_a_definition_for_a_subject_outside_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let external = tempfile::tempdir().unwrap();
    let subject = external.path().canonicalize().unwrap().join("日本語");
    fs::write(&subject, "outside content").unwrap();
    let mut project = Project::init(dir.path()).unwrap();
    let mut opts = options(&subject, Scaffold::Source);
    opts.evid = Some("incoming.evid".into());
    let created = project.add(&opts).unwrap();
    let knowledge = project.find("incoming.evid").unwrap();
    assert!(knowledge.outside_project);
    assert_eq!(knowledge.definition.subject.as_deref(), subject.to_str());
    let (_, cmd_name, cmd) = knowledge.definition.subject_producer().unwrap();
    assert_eq!(cmd_name, "fetch");
    assert_eq!(cmd.unwrap().run, ["program", "--write-to", "{output}"]);

    let removed = project.remove("incoming.evid", false, false).unwrap();
    assert_eq!(removed.files, ["incoming.evid"]);
    assert_eq!(removed.kept_outside.as_deref(), subject.to_str());
    assert!(!created.exists());
    assert_eq!(fs::read_to_string(&subject).unwrap(), "outside content");
}
