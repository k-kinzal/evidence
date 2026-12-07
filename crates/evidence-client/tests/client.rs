use std::path::{Path, PathBuf};

use evidence_client::{
    Client, Error, Extension, ExtensionCallError, Project, RegistrationError, Result as EvResult,
};

struct Root;

impl Extension for Root {
    type Request = PathBuf;
    type Response = PathBuf;
    type Error = Error;

    fn call(&self, directory: &Path, path: PathBuf) -> EvResult<PathBuf> {
        Project::open(&directory.join(path)).map(|project| project.root().to_owned())
    }
}

struct Other;

impl Extension for Other {
    type Request = PathBuf;
    type Response = PathBuf;
    type Error = Error;

    fn call(&self, directory: &Path, path: PathBuf) -> EvResult<PathBuf> {
        Ok(directory.join(path))
    }
}

struct PairCount;

impl Extension for PairCount {
    type Request = ();
    type Response = usize;
    type Error = Error;

    fn call(&self, directory: &Path, (): ()) -> EvResult<usize> {
        Ok(Project::open(directory)?.pairs().len())
    }
}

#[test]
fn dispatches_a_typed_extension_in_the_clients_directory() -> Result<(), Box<dyn std::error::Error>>
{
    let temp = tempfile::tempdir()?;
    let client = Client::new(temp.path());
    let root = client.initialize(Some(Path::new("project")), false)?;
    let nested = root.join("nested");
    std::fs::create_dir(&nested)?;
    let mut nested_client = Client::new(nested);

    // Heterogeneous typed registration directly on Client
    let root_handle = nested_client.register(Root);
    let count_handle = nested_client.register(PairCount);
    assert_eq!(nested_client.call(root_handle, PathBuf::new())?, root);
    assert_eq!(nested_client.call(count_handle, ())?, 0);

    // Homogeneous named registry on Client
    let mut extensions = client.extensions();
    let mut nested_extensions = nested_client.extensions();
    extensions.register("root", Root)?;

    assert!(matches!(
        nested_extensions.call("root", PathBuf::new()),
        Err(ExtensionCallError::NotRegistered(_))
    ));
    nested_extensions.register("root", Root)?;
    assert!(matches!(
        nested_extensions.register("root", Other),
        Err(RegistrationError::Duplicate(_))
    ));
    assert!(matches!(
        nested_extensions.register("../root", Root),
        Err(RegistrationError::InvalidName(_))
    ));
    nested_extensions.register("other", Other)?;
    assert_eq!(
        nested_extensions.call("other", "file".into())?,
        root.join("nested/file")
    );
    assert!(matches!(
        nested_extensions.call("root", "missing".into()),
        Err(ExtensionCallError::Failed(Error::Io { .. }))
    ));
    assert_eq!(extensions.call("root", "project".into())?, root);
    assert_eq!(nested_extensions.call("root", PathBuf::new())?, root);
    assert_eq!(nested_client.project()?.root(), root);
    Ok(())
}

#[test]
fn extension_registry_rejects_empty_and_backslash_names() -> Result<(), Box<dyn std::error::Error>>
{
    let temp = tempfile::tempdir()?;
    let client = Client::new(temp.path());
    let mut extensions = client.extensions();
    assert!(matches!(
        extensions.register("", Root),
        Err(RegistrationError::InvalidName(_))
    ));
    assert!(matches!(
        extensions.register(r"bad\name", Root),
        Err(RegistrationError::InvalidName(_))
    ));
    Ok(())
}

#[test]
fn client_facade_covers_status_diff_filters_revert_and_config()
-> Result<(), Box<dyn std::error::Error>> {
    use evidence_client::{
        AddOptions, DiffFilter, Layer, PinOptions, SyncOptions, Template, UpdateOptions,
    };

    let temp = tempfile::tempdir()?;
    let outside = Client::new(temp.path());
    assert!(matches!(
        outside.config_set(Layer::Local, "execution.jobs", "2"),
        Err(Error::Invalid(_))
    ));
    assert!(
        outside
            .config_paths()?
            .iter()
            .any(|(l, _, _)| *l == Layer::Global)
    );

    let root = outside.initialize(Some(Path::new("work")), false)?;
    let bare = outside.initialize(Some(Path::new("relay")), true)?;
    assert!(bare.join(".evidence/bare").is_file());

    let client = Client::new(&root);
    assert_eq!(client.directory(), root.as_path());

    // Add, pin, status filtering (Health::Ok omitted), show, validate
    std::fs::write(root.join("notes.txt"), "first line\n")?;
    let added = client.add(&AddOptions {
        subject: PathBuf::from("notes.txt"),
        evid: None,
        template: Template::Authored,
        id: Some("notes".into()),
        title: None,
        run: vec![],
        stdout: false,
        inputs: vec![],
        interval: None,
        tags: vec![],
    })?;
    // Explicitly opt into plaintext so text diffing exercises plain storage too.
    let initial_evid = std::fs::read_to_string(&added)?;
    std::fs::write(&added, format!("{initial_evid}\nvisibility = \"public\"\n"))?;
    assert!(added.is_file());
    assert!(client.validate(&[])?.is_empty());
    assert_eq!(client.show("notes")?.id, "notes");

    let pin1 = client.pin(
        &PinOptions {
            targets: vec!["notes".into()],
            by: Some("tester".into()),
            dry_run: false,
        },
        true,
    )?;
    assert!(pin1.recorded);
    let status = client.status()?;
    assert_eq!(status.pending_adoptions, 0);
    assert!(
        status.pairs.is_empty(),
        "Health::Ok pairs must be filtered out"
    );
    assert!(status.diagnostics.is_empty());

    // Edit both subject and definition, pin v2, then test DiffFilter & revert_version("id@ver")
    let log1 = client.version_log("notes", None, false)?;
    assert!(!log1.is_empty());
    let v1 = log1[0].version.to_string();

    std::fs::write(root.join("notes.txt"), "second line\n")?;
    let evid_text = std::fs::read_to_string(&added)?;
    std::fs::write(
        &added,
        format!("{evid_text}\n[meta]\ntitle = \"Updated\"\n"),
    )?;
    let pin2 = client.pin(
        &PinOptions {
            targets: vec!["notes".into()],
            by: Some("tester".into()),
            dry_run: false,
        },
        true,
    )?;
    assert!(pin2.recorded);
    let log2 = client.version_log("notes", None, false)?;
    assert!(log2.len() > log1.len());
    let v2 = log2[0].version.to_string();

    let def_only = client.version_diff(
        &format!("notes@{v1}"),
        Some(&format!("notes@{v2}")),
        DiffFilter {
            definition: true,
            subject: false,
            stat: false,
        },
    )?;
    assert!(def_only.subject.is_none());
    assert!(!def_only.definition.is_empty());
    assert!(
        def_only
            .changes
            .iter()
            .all(|c| c.starts_with(['+', '-', '~']))
    );

    let subj_only = client.version_diff(
        &format!("notes@{v1}"),
        Some(&format!("notes@{v2}")),
        DiffFilter {
            definition: false,
            subject: true,
            stat: false,
        },
    )?;
    assert!(subj_only.definition.is_empty());
    assert!(subj_only.subject.is_some());
    assert_eq!(subj_only.changes, ["subject"]);

    let stat_only = client.version_diff(
        &format!("notes@{v1}"),
        Some(&format!("notes@{v2}")),
        DiffFilter {
            definition: false,
            subject: false,
            stat: true,
        },
    )?;
    assert!(stat_only.definition.is_empty());
    assert!(stat_only.subject.is_none());
    assert!(!stat_only.changes.is_empty());

    let (reverted_id, _created) = client.revert_version(&format!("notes@{v1}"))?;
    assert_eq!(reverted_id, "notes");
    assert_eq!(
        std::fs::read_to_string(root.join("notes.txt"))?,
        "first line\n"
    );

    // Config facade inside project
    client.config_set(Layer::Local, "execution.jobs", "3")?;
    assert_eq!(
        client.config_get("execution.jobs")?,
        Some(serde_json::json!(3))
    );
    assert!(
        client
            .config_list()?
            .iter()
            .any(|(k, _, _)| k == "execution.jobs")
    );

    // Invalid local config surfaces via status() without failing, while strict config_get fails
    std::fs::write(
        root.join(".evidence/config.local.toml"),
        "not = [valid toml",
    )?;
    let broken_status = client.status()?;
    assert!(
        broken_status
            .diagnostics
            .iter()
            .any(|d| matches!(d.code, "config" | "toml")),
        "{broken_status:?}"
    );
    assert!(client.config_get("execution.jobs").is_err());
    std::fs::remove_file(root.join(".evidence/config.local.toml"))?;

    // Pending adoption journal entry: status short-circuits, read-only queries return Conflict
    let pending_dir = root.join(".evidence/journal/pending-test");
    std::fs::create_dir_all(&pending_dir)?;
    std::fs::write(pending_dir.join("COMMITTED"), b"")?;
    let pending = client.status()?;
    assert_eq!(pending.pending_adoptions, 1);
    assert!(pending.pairs.is_empty());
    for err in [
        client.reproduce(&[]).unwrap_err(),
        client.branches().unwrap_err(),
        client.version_log("notes", None, false).unwrap_err(),
        client
            .version_diff(&format!("notes@{v1}"), None, DiffFilter::default())
            .unwrap_err(),
    ] {
        assert!(
            matches!(err, Error::Conflict(ref msg) if msg.contains("recovery is pending")),
            "{err:?}"
        );
    }
    std::fs::remove_dir_all(&pending_dir)?;

    // gc + update + remove
    assert!(client.gc()?.corrupt.is_empty());
    let up = client.update(&UpdateOptions::default(), &SyncOptions::default())?;
    assert!(!up.has_failures());
    let removed = client.remove("notes", false, false)?;
    assert_eq!(removed.id, "notes");
    assert!(root.join("notes.txt").is_file());
    Ok(())
}
