use std::path::{Path, PathBuf};

use evidence_client::{
    Client, Error, Extension, ExtensionCallError, RegistrationError, Result as EvResult,
};

struct Root;

impl Extension for Root {
    type Request = PathBuf;
    type Response = PathBuf;
    type Error = Error;

    fn call(&self, directory: &Path, path: PathBuf) -> EvResult<PathBuf> {
        Client::new(directory.join(path))
            .snapshot()
            .map(|snap| snap.root)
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

struct KnowledgeCount;

impl Extension for KnowledgeCount {
    type Request = ();
    type Response = usize;
    type Error = Error;

    fn call(&self, directory: &Path, (): ()) -> EvResult<usize> {
        Ok(Client::new(directory).snapshot()?.knowledge.len())
    }
}

#[test]
fn dispatches_a_typed_extension_in_the_clients_directory() -> Result<(), Box<dyn std::error::Error>>
{
    let temp = tempfile::tempdir()?;
    let mut client = Client::new(temp.path());
    let root = client.initialize(Some(Path::new("project")), false)?;
    let nested = root.join("nested");
    std::fs::create_dir(&nested)?;
    let mut nested_client = Client::new(nested);

    // Heterogeneous typed registration directly on Client
    let root_handle = nested_client.register(Root);
    let count_handle = nested_client.register(KnowledgeCount);
    assert_eq!(nested_client.call(root_handle, PathBuf::new())?, root);
    assert_eq!(nested_client.call(count_handle, ())?, 0);

    // Named dispatch on the same Client registry
    client.register_named("root", Root)?;

    assert!(matches!(
        nested_client.call_named::<PathBuf, PathBuf, Error>("root", PathBuf::new()),
        Err(ExtensionCallError::NotRegistered(_))
    ));
    let registered = nested_client.register_named("root", Root)?;
    assert!(matches!(
        nested_client.call(registered, "missing".into()),
        Err(ExtensionCallError::Failed(Error::Io { .. }))
    ));
    assert!(matches!(
        nested_client.call_named::<(), usize, Error>("root", ()),
        Err(ExtensionCallError::InterfaceMismatch(_))
    ));
    assert!(matches!(
        nested_client.register_named("root", Other),
        Err(RegistrationError::Duplicate(_))
    ));
    assert!(matches!(
        nested_client.register_named("../root", Root),
        Err(RegistrationError::InvalidName(_))
    ));
    nested_client.register_named("other", Other)?;
    assert_eq!(
        nested_client.call_named::<PathBuf, PathBuf, Error>("other", "file".into())?,
        root.join("nested/file")
    );
    assert!(matches!(
        nested_client.call_named::<PathBuf, PathBuf, Error>("root", "missing".into()),
        Err(ExtensionCallError::Failed(Error::Io { .. }))
    ));
    assert_eq!(
        client.call_named::<PathBuf, PathBuf, Error>("root", "project".into())?,
        root
    );
    assert_eq!(
        nested_client.call_named::<PathBuf, PathBuf, Error>("root", PathBuf::new())?,
        root
    );
    assert_eq!(nested_client.snapshot()?.root, root);
    Ok(())
}

#[test]
fn a_handle_selects_one_registration_on_its_issuing_client()
-> Result<(), Box<dyn std::error::Error>> {
    let mut first = Client::new(".");
    let mut second = Client::new(".");
    let handle = first.register(Other);
    assert!(matches!(
        second.call(handle, PathBuf::new()),
        Err(ExtensionCallError::ForeignHandle)
    ));
    let named = second.register_named("other", Other)?;
    let mut different = Client::new(".");
    different.register(KnowledgeCount);
    assert!(matches!(
        different.call(handle, PathBuf::new()),
        Err(ExtensionCallError::ForeignHandle)
    ));
    // Same directory, type and index, including zero-sized implementations.
    assert!(matches!(
        second.call(handle, PathBuf::new()),
        Err(ExtensionCallError::ForeignHandle)
    ));
    assert!(matches!(
        first.call(named, PathBuf::new()),
        Err(ExtensionCallError::ForeignHandle)
    ));
    let moved = Box::new(first);
    assert_eq!(moved.call(handle, "file".into())?, Path::new("./file"));
    assert_eq!(
        second.call(named, "file".into())?,
        second.call_named::<_, PathBuf, Error>("other", PathBuf::from("file"))?
    );
    drop(moved);
    let mut third = Client::new(".");
    third.register(Other);
    assert!(matches!(
        third.call(handle, PathBuf::new()),
        Err(ExtensionCallError::ForeignHandle)
    ));
    Ok(())
}

#[test]
fn extension_registry_rejects_empty_and_backslash_names() -> Result<(), Box<dyn std::error::Error>>
{
    let temp = tempfile::tempdir()?;
    let mut client = Client::new(temp.path());
    assert!(matches!(
        client.register_named("", Root),
        Err(RegistrationError::InvalidName(_))
    ));
    assert!(matches!(
        client.register_named(r"bad\name", Root),
        Err(RegistrationError::InvalidName(_))
    ));
    Ok(())
}

#[test]
fn a_project_listing_includes_empty_templates_and_a_review_can_include_healthy_subjects()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let client = Client::new(temp.path());
    let root = client.initialize(None, false)?;
    assert!(client.snapshot()?.templates.is_empty());
    let schema = "https://evidence-cli.github.io/schemas/v1/evid.schema.json";
    std::fs::write(root.join("items.json"), "[]")?;
    std::fs::write(
        root.join("items.json.evid"),
        format!("\"$schema\" = '{schema}'\nid = 'items'\n"),
    )?;
    std::fs::write(
        root.join("notes.evid"),
        format!(
            r#""$schema" = "{schema}"
subject = "${{/key}}.txt"
[each]
id = "notes"
from = "./items.json"
key = "/key"
"#
        ),
    )?;
    let snapshot = client.snapshot()?;
    assert_eq!(snapshot.templates.len(), 1);
    assert_eq!(snapshot.templates[0].id, "notes");
    assert_eq!(snapshot.knowledge.len(), 1);
    let all = client.checked_statuses()?;
    assert_eq!(all.knowledge.len(), 1);
    assert_eq!(all.knowledge[0].currency, evidence_client::Currency::Ok);
    assert!(client.status()?.knowledge.is_empty());
    Ok(())
}

#[test]
fn client_facade_covers_status_diff_filters_revert_and_config()
-> Result<(), Box<dyn std::error::Error>> {
    use evidence_client::{AddOptions, Layer, PinOptions, Scaffold, SyncOptions, UpdateOptions};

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

    // Add, pin, status filtering (Currency::Ok omitted), show, validate
    std::fs::write(root.join("notes.txt"), "first line\n")?;
    let added = client.add(&AddOptions {
        subject: PathBuf::from("notes.txt"),
        evid: None,
        scaffold: Scaffold::Authored,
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
    assert_eq!(client.validate(&[])?, []);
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
        status.knowledge.is_empty(),
        "Currency::Ok knowledge must be filtered out"
    );
    assert_eq!(status.diagnostics, []);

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

    let diff = client.version_diff(&format!("notes@{v1}"), Some(&format!("notes@{v2}")))?;
    assert_ne!(diff.definition, Vec::<String>::new());
    assert!(diff.subject.is_some());
    assert!(diff.changes.iter().any(|c| c == "subject"));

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
    assert!(pending.knowledge.is_empty());
    for err in [
        client.reproduce(&[]).unwrap_err(),
        client.branches().unwrap_err(),
        client.version_log("notes", None, false).unwrap_err(),
        client
            .version_diff(&format!("notes@{v1}"), None)
            .unwrap_err(),
    ] {
        assert!(
            matches!(err, Error::Conflict(ref msg) if msg.contains("recovery is pending")),
            "{err:?}"
        );
    }
    std::fs::remove_dir_all(&pending_dir)?;

    // gc + update + remove
    assert_eq!(client.gc()?.corrupt, Vec::<String>::new());
    let up = client.update(&UpdateOptions::default(), &SyncOptions::default())?;
    assert!(!up.has_failures());
    let removed = client.remove("notes", false, false)?;
    assert_eq!(removed.id, "notes");
    assert!(root.join("notes.txt").is_file());
    Ok(())
}

#[test]
fn both_dispatch_paths_share_one_instance_and_reject_foreign_calls_before_invocation()
-> Result<(), Box<dyn std::error::Error>> {
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Counter(AtomicUsize);

    impl Extension for Counter {
        type Request = ();
        type Response = usize;
        type Error = Error;

        fn call(&self, _: &Path, (): ()) -> EvResult<usize> {
            Ok(self.0.fetch_add(1, Ordering::Relaxed))
        }
    }

    let mut first = Client::new(".");
    let mut second = Client::new(".");
    let handle = first.register_named("counter", Counter(AtomicUsize::new(0)))?;
    let foreign = second.register_named("counter", Counter(AtomicUsize::new(0)))?;
    assert!(matches!(
        first.call(foreign, ()),
        Err(ExtensionCallError::ForeignHandle)
    ));
    assert_eq!(first.call(handle, ())?, 0);
    assert_eq!(first.call_named::<(), usize, Error>("counter", ())?, 1);
    assert_eq!(first.call(handle, ())?, 2);
    assert_eq!(second.call(foreign, ())?, 0);
    Ok(())
}

#[cfg(unix)]
#[test]
fn removing_an_extension_preserves_claims_pins_freshness_and_reproduction()
-> Result<(), Box<dyn std::error::Error>> {
    use evidence::format::EVID_SCHEMA_URL;
    use evidence_client::{Currency, PinOptions, RefVersion, SyncOptions, UpdateOptions};

    struct Annotate;

    impl Extension for Annotate {
        type Request = ();
        type Response = ();
        type Error = Error;

        fn call(&self, directory: &Path, (): ()) -> EvResult<()> {
            evidence::Project::open(directory)?.record(|tx| {
                let (span, _) = tx.select_span("note", RefVersion::Current, None, None)?;
                tx.record_derived(
                    "annotation",
                    ["note".to_owned()].into(),
                    b"reviewed",
                    vec![span.version()],
                )?;
                Ok(())
            })
        }
    }

    let temp = tempfile::tempdir()?;
    let mut client = Client::new(temp.path());
    let root = client.initialize(None, false)?;
    std::fs::write(root.join("source.txt"), "alpha\n")?;
    std::fs::write(root.join("note.txt"), "Based on alpha.\n")?;
    for (id, grounds) in [
        ("source", ""),
        (
            "copy",
            r#"[evidence]
from = ["source"]
by = "copy"
[commands.copy]
run = ["cp", "{input.source}", "{output}"]"#,
        ),
        (
            "note",
            r#"[evidence]
id = "claim"
from = ["copy"]"#,
        ),
    ] {
        std::fs::write(
            root.join(format!("{id}.txt.evid")),
            format!(
                "\"$schema\" = '{EVID_SCHEMA_URL}'\nid = '{id}'\nvisibility = 'public'\n{grounds}\n"
            ),
        )?;
    }
    let sync = SyncOptions {
        offline: true,
        ..SyncOptions::default()
    };
    assert!(
        !client
            .update(&UpdateOptions::default(), &sync)?
            .has_failures()
    );
    client.pin(
        &PinOptions {
            targets: vec!["note".into()],
            ..PinOptions::default()
        },
        true,
    )?;
    let before = client.show("note")?;
    assert_eq!(before.status.currency, Currency::Ok);
    assert_eq!(before.status.claims.len(), 1);
    assert!(before.state().pins.contains_key("claim"));
    let targets = ["copy".to_owned()];
    let reproduction = client.reproduce(&targets)?;
    assert!(reproduction.all_reproduced());

    let handle = client.register(Annotate);
    client.call(handle, ())?;
    drop(client);

    let reopened = Client::new(&root);
    let after = reopened.show("note")?;
    assert_eq!(after.status.claims, before.status.claims);
    assert_eq!(after.status.currency, before.status.currency);
    assert_eq!(after.state().pins, before.state().pins);
    assert_eq!(reopened.reproduce(&targets)?, reproduction);
    let annotations = evidence::Project::open(&root)?.derived_records("note", "annotation")?;
    assert_eq!(annotations.len(), 1);
    assert_eq!(annotations[0].bytes, b"reviewed");
    Ok(())
}
