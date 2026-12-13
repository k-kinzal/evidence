//! Published JSON Schema generator for Evidence (`schemas/`).
//!
//! Usage: `cargo run -p evidence-schema [-- --check]`
#![forbid(unsafe_code)]

#[cfg(test)]
#[path = "tests/schemas.rs"]
mod tests;

use std::io::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let check = match args.as_slice() {
        [] => false,
        [flag] if flag == "--check" => true,
        _ => {
            let mut err = std::io::stderr().lock();
            writeln!(err, "usage: evidence-schema [--check]")?;
            bail!("unknown arguments")
        }
    };
    sync_schemas(&workspace_root().join("schemas"), check)
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

/// Every published schema: filename under `schemas/` and its JSON value.
fn all_schemas() -> Vec<(&'static str, serde_json::Value)> {
    vec![
        ("evid.schema.json", evidence::format::evid_schema()),
        ("asse.schema.json", evidence_assess::asse_schema()),
        ("config.schema.json", evidence::format::config_schema()),
    ]
}

fn sync_schemas(dir: &Path, check: bool) -> Result<()> {
    use std::fs;
    let mut changes = std::collections::BTreeMap::new();
    for (name, schema) in all_schemas() {
        let path = dir.join(name);
        let text = format!("{}\n", serde_json::to_string_pretty(&schema)?);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_file() => {
                if fs::read(&path)? == text.as_bytes() {
                    continue;
                }
            }
            Ok(_) => bail!("{} is not a regular file", path.display()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        changes.insert(name.to_owned(), Some(text));
    }
    // Schemas no longer generated are not published.
    let published: Vec<&str> = all_schemas().iter().map(|(name, _)| *name).collect();
    let mut orphans = Vec::new();
    if dir.exists() {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let file = entry.file_name().to_string_lossy().into_owned();
            if entry.file_type()?.is_file()
                && file.ends_with(".schema.json")
                && !published.contains(&file.as_str())
            {
                orphans.push(file);
            }
        }
    }
    changes.extend(orphans.into_iter().map(|name| (name, None)));
    if changes.is_empty() {
        return Ok(());
    }
    if check {
        bail!(
            "out of date: {}; run `cargo run -p evidence-schema`",
            changes
                .keys()
                .map(|s| format!("schemas/{s}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }

    fs::create_dir_all(dir)?;
    let stage = dir.join(".schema-update");
    fs::create_dir(&stage).context("reserving the schema update directory")?;
    let backup = stage.join("previous");
    let mut installed = Vec::new();
    let mut saved = Vec::new();
    let result = (|| -> Result<()> {
        fs::create_dir(&backup)?;
        for (name, text) in &changes {
            if let Some(text) = text {
                fs::write(stage.join(name), text)?;
            }
        }
        for (name, text) in &changes {
            let path = dir.join(name);
            if path.try_exists()? {
                fs::rename(&path, backup.join(name))?;
                saved.push(name);
            }
            if text.is_some() {
                fs::rename(stage.join(name), &path)?;
                installed.push(path);
            }
        }
        Ok(())
    })();
    if result.is_err() {
        for path in installed.into_iter().rev() {
            fs::remove_file(path)?;
        }
        for name in saved.into_iter().rev() {
            fs::rename(backup.join(name), dir.join(name))?;
        }
    }
    fs::remove_dir_all(stage)?;
    result
}
