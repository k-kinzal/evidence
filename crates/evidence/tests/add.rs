#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::PathBuf;

use evidence::{AddOptions, Error, Project, Template};

fn options(subject: impl Into<PathBuf>, template: Template) -> AddOptions {
    AddOptions {
        subject: subject.into(),
        evid: None,
        template,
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
        let definition = project.add(&options(name, Template::Authored)).unwrap();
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
    let mut opts = options(filename, Template::Authored);
    opts.title = Some("The \"2026\" report".into());
    opts.tags = vec!["monthly".into(), "published".into()];
    let created = project.add(&opts).unwrap();
    assert_eq!(created, root.join("Report 2026.md.evid"));
    assert_eq!(
        fs::read_to_string(root.join(filename)).unwrap(),
        "# Existing report\n"
    );
    let parsed = project.pair("report-2026").unwrap();
    assert_eq!(parsed.file.title.as_deref(), Some("The \"2026\" report"));
    assert_eq!(parsed.file.tags, ["monthly", "published"]);
    assert_eq!(parsed.subject_path, root.join(filename));
    assert!(parsed.file.productions.is_empty());
    assert!(
        fs::read_to_string(created)
            .unwrap()
            .contains("# [[claims]]")
    );
    for (name, template) in [
        ("authored", Some(Template::Authored)),
        ("source", Some(Template::Source)),
        ("derived", Some(Template::Derived)),
        ("unsupported", None),
    ] {
        assert_eq!(Template::parse(name), template);
    }
}

#[cfg(unix)]
#[test]
fn authored_template_adds_a_production_for_a_command_or_for_inputs() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = Project::init(dir.path()).unwrap();
    let mut command = options("note.txt", Template::Authored);
    command.run = vec!["printf".into(), "generated note\n".into()];
    command.stdout = true;
    project.add(&command).unwrap();
    let writer = project.pair("note").unwrap().file.subject_writer().unwrap();
    assert_eq!(writer.name, "generate");
    assert!(writer.inputs.is_empty() && writer.stdout);
    let report = project.update(&evidence::UpdateOptions::default()).unwrap();
    assert!(!report.has_failures(), "{report:?}");
    assert_eq!(
        fs::read(project.root().join("note.txt")).unwrap(),
        b"generated note\n"
    );

    let mut scaffold = options("derived.txt", Template::Authored);
    scaffold.inputs = vec!["note".into()];
    project.add(&scaffold).unwrap();
    let writer = project
        .pair("derived")
        .unwrap()
        .file
        .subject_writer()
        .unwrap();
    assert_eq!(writer.name, "generate");
    assert_eq!(
        writer
            .inputs
            .iter()
            .map(evidence::format::Reference::id)
            .collect::<Vec<_>>(),
        ["note"]
    );
    assert_eq!(writer.run, ["program", "--write-to", "{output}"]);
    assert!(!project.root().join("derived.txt").exists());
}

#[cfg(unix)]
#[test]
fn a_derived_definition_with_a_separate_path_produces_its_subject() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = Project::init(dir.path()).unwrap();
    let root = project.root().to_path_buf();
    fs::write(root.join("source.txt"), "the input was preserved\n").unwrap();
    project
        .add(&options("source.txt", Template::Authored))
        .unwrap();
    let mut opts = options("out/result.txt", Template::Derived);
    opts.evid = Some("definitions/result.evid".into());
    opts.id = Some("result".into());
    opts.run = vec!["cat".into(), "{input.source}".into()];
    opts.stdout = true;
    opts.inputs = vec!["source".into()];
    opts.interval = Some("1h".into());
    let created = project.add(&opts).unwrap();
    assert_eq!(created, root.join("definitions/result.evid"));
    let pair = project.pair("result").unwrap();
    assert_eq!(pair.file.subject.as_deref(), Some("../out/result.txt"));
    assert_eq!(pair.subject_path, root.join("out/result.txt"));
    let production = pair.file.subject_writer().unwrap();
    assert_eq!(production.name, "transform");
    assert_eq!(
        production
            .inputs
            .iter()
            .map(evidence::format::Reference::id)
            .collect::<Vec<_>>(),
        ["source"]
    );
    assert!(production.stdout);
    assert!(production.interval.is_some());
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
    let existing = project
        .add(&options("notes.md", Template::Authored))
        .unwrap();
    let original = fs::read(&existing).unwrap();
    for (opts, message) in [
        (options("notes.md", Template::Authored), "already exists"),
        (
            AddOptions {
                id: Some("notes".into()),
                ..options("other.md", Template::Authored)
            },
            "already used",
        ),
        (
            AddOptions {
                evid: Some(".evid".into()),
                ..options("other.md", Template::Authored)
            },
            "evidence files are named",
        ),
        (
            AddOptions {
                evid: Some(external.path().join("escape.evid")),
                ..options("other.md", Template::Authored)
            },
            "outside the project",
        ),
        (
            AddOptions {
                id: Some("bad id".into()),
                ..options("other.md", Template::Authored)
            },
            "invalid id",
        ),
        (
            AddOptions {
                interval: Some("not a duration".into()),
                ..options("other.md", Template::Source)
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
    let mut opts = options(&subject, Template::Source);
    opts.evid = Some("incoming.evid".into());
    let created = project.add(&opts).unwrap();
    let pair = project.pair("evidence").unwrap();
    assert!(pair.outside_project);
    assert_eq!(pair.file.subject.as_deref(), subject.to_str());
    assert_eq!(pair.file.subject_writer().unwrap().name, "fetch");
    assert_eq!(
        pair.file.subject_writer().unwrap().run,
        ["program", "--write-to", "{output}"]
    );

    let removed = project.remove("evidence", false, false).unwrap();
    assert_eq!(removed.files, ["incoming.evid"]);
    assert_eq!(removed.kept_outside.as_deref(), subject.to_str());
    assert!(!created.exists());
    assert_eq!(fs::read_to_string(&subject).unwrap(), "outside content");
}
