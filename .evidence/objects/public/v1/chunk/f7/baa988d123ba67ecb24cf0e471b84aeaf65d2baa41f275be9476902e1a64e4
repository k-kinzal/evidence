use std::fs;

use super::sync_schemas;

#[test]
fn an_occupied_schema_path_preserves_the_published_set() {
    let dir = tempfile::tempdir().unwrap();
    let previous = dir.path().join("evid.schema.json");
    fs::write(&previous, b"previous schema").unwrap();
    fs::create_dir(dir.path().join("asse.schema.json")).unwrap();
    assert!(sync_schemas(dir.path(), false).is_err());
    assert_eq!(fs::read(previous).unwrap(), b"previous schema");
    assert!(!dir.path().join("config.schema.json").exists());
}

#[test]
fn writes_current_schemas_and_checks_the_saved_files() {
    let workspace = tempfile::tempdir().unwrap();
    let dir = workspace.path().join("schemas");
    sync_schemas(&dir, false).unwrap();
    for (filename, expected) in [
        ("evid.schema.json", evidence::format::evid_schema()),
        ("asse.schema.json", evidence_assess::asse_schema()),
        ("config.schema.json", evidence::format::config_schema()),
        ("lineage.schema.json", evidence::format::lineage_schema()),
    ] {
        let saved = fs::read_to_string(dir.join(filename)).unwrap();
        assert!(saved.ends_with('\n'));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&saved).unwrap(),
            expected
        );
    }
    let before = fs::read(dir.join("evid.schema.json")).unwrap();
    sync_schemas(&dir, true).unwrap();
    assert_eq!(fs::read(dir.join("evid.schema.json")).unwrap(), before);
}

#[test]
fn check_reports_stale_schemas_and_write_repairs_only_published_outputs() {
    let workspace = tempfile::tempdir().unwrap();
    let dir = workspace.path().join("schemas");
    let orphan = dir.join("retired.schema.json");
    let orphan_dir = dir.join("retired-directory");
    fs::create_dir_all(&orphan_dir).unwrap();
    fs::write(orphan_dir.join("schema.json"), "{}").unwrap();
    fs::write(&orphan, "{}").unwrap();
    let notes = dir.join("README.md");
    fs::write(&notes, "Schema notes").unwrap();
    let evid = dir.join("evid.schema.json");
    let config = dir.join("config.schema.json");
    fs::write(&evid, "{}").unwrap();

    let error = sync_schemas(&dir, true).unwrap_err().to_string();
    for filename in [
        "schemas/evid.schema.json",
        "schemas/asse.schema.json",
        "schemas/config.schema.json",
        "schemas/lineage.schema.json",
        "schemas/retired.schema.json",
    ] {
        assert!(error.contains(filename), "{error}");
    }
    assert_eq!(fs::read(&evid).unwrap(), b"{}");
    assert!(!config.exists());
    assert!(orphan.exists());
    assert!(orphan_dir.is_dir());

    sync_schemas(&dir, false).unwrap();
    assert!(config.is_file());
    assert!(!orphan.exists());
    assert_eq!(fs::read(orphan_dir.join("schema.json")).unwrap(), b"{}");
    assert_eq!(fs::read(&notes).unwrap(), b"Schema notes");
    sync_schemas(&dir, true).unwrap();
}
