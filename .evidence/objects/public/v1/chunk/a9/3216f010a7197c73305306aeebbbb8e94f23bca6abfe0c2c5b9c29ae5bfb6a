//! `evidence-wiki build`: the whole site as static files.

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;

use crate::html::{Mode, Output, Site};
use crate::wiki::Wiki;
use crate::{assets, check};

/// What `build` wrote.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Built {
    /// Output directory.
    pub out: PathBuf,
    /// HTML pages written.
    pub pages: usize,
    /// Project files copied under `files/`.
    pub files: usize,
}

fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    std::fs::write(path, bytes).with_context(|| format!("writing {}", path.display()))
}

/// Writes the public site into `out`. A rebuild withdraws the files from its previous
/// export that are no longer public or referenced.
pub fn build(wiki: &Wiki, out: &Path) -> Result<Built> {
    let publication;
    let wiki = if wiki.publishing() {
        wiki
    } else {
        publication = Wiki::publication(wiki.project().root())?;
        &publication
    };
    let site = Site {
        wiki,
        mode: Mode::Static,
    };
    let root = wiki.project().root();
    if std::fs::canonicalize(out).is_ok_and(|o| o == root) {
        anyhow::bail!("the output directory must not be the project root");
    }
    let inventory = out.join(".evidence-wiki-output.json");
    let previous: BTreeSet<String> = match std::fs::read(&inventory) {
        Ok(bytes) => {
            serde_json::from_slice(&bytes).context("reading the previous wiki export inventory")?
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => BTreeSet::new(),
        Err(error) => return Err(error).context("reading the previous wiki export inventory"),
    };
    std::fs::create_dir_all(out)?;
    let stage = tempfile::tempdir_in(out)?;
    let mut replacements = BTreeSet::new();
    let mut publish = |name: &str, bytes: &[u8]| -> Result<()> {
        write(&stage.path().join(name), bytes)?;
        replacements.insert(name.to_owned());
        Ok(())
    };
    let mut published = BTreeSet::new();
    let mut built = Built {
        out: out.to_path_buf(),
        ..Built::default()
    };
    let mut files: BTreeSet<String> = BTreeSet::new();
    let mut emit = |name: &str, o: Output, built: &mut Built| -> Result<()> {
        publish(name, o.html.as_bytes())?;
        if name.starts_with("p/") || name.starts_with("history/") {
            published.insert(name.to_owned());
        }
        files.extend(o.files);
        built.pages += 1;
        Ok(())
    };
    emit("index.html", site.home(), &mut built)?;
    emit("all.html", site.all_pages(), &mut built)?;
    emit("categories.html", site.categories(), &mut built)?;
    emit("tags.html", site.tags(), &mut built)?;
    emit("search.html", site.search(), &mut built)?;
    emit(
        "maintenance.html",
        site.maintenance(&check::check(wiki)),
        &mut built,
    )?;
    for i in 0..wiki.pages().len() {
        let id = &wiki.page(i).id;
        emit(&format!("p/{id}.html"), site.page(i), &mut built)?;
        emit(&format!("history/{id}.html"), site.history(i), &mut built)?;
    }
    for a in assets::ASSETS {
        publish(&format!("assets/{}", a.path), a.bytes)?;
    }
    publish("search-index.js", site.search_index().as_bytes())?;
    for rel in &files {
        let Some(src) = wiki.file_bytes(rel) else {
            continue;
        };
        publish(&format!("files/{rel}"), &src)?;
        published.insert(format!("files/{rel}"));
        built.files += 1;
    }
    publish(
        ".evidence-wiki-output.json",
        &serde_json::to_vec(&published)?,
    )?;
    let mut changes = replacements.clone();
    for stale in previous.difference(&published) {
        let relative = Path::new(stale);
        if !["files/", "p/", "history/"]
            .iter()
            .any(|prefix| stale.starts_with(prefix))
            || relative
                .components()
                .any(|part| !matches!(part, Component::Normal(_)))
        {
            anyhow::bail!("invalid path in the previous wiki export inventory: {stale}");
        }
        changes.insert(stale.clone());
    }
    let backup = tempfile::tempdir_in(out)?;
    let root = out.canonicalize()?;
    let mut installed = Vec::new();
    let mut saved = Vec::new();
    let mut apply = || -> Result<()> {
        for name in &changes {
            let path = root.join(name);
            let mut parent = root.clone();
            for part in Path::new(name)
                .parent()
                .context("missing output parent")?
                .components()
            {
                anyhow::ensure!(
                    matches!(part, Component::Normal(_)),
                    "invalid output path {name}"
                );
                parent.push(part);
                match std::fs::symlink_metadata(&parent) {
                    Ok(meta) => {
                        anyhow::ensure!(meta.is_dir(), "{} is not a directory", parent.display());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        std::fs::create_dir(&parent)?;
                    }
                    Err(e) => return Err(e.into()),
                }
            }
            match std::fs::symlink_metadata(&path) {
                Ok(meta) => {
                    anyhow::ensure!(meta.is_file(), "{} is not a file", path.display());
                    let old = backup.path().join(saved.len().to_string());
                    std::fs::rename(&path, &old)?;
                    saved.push((path.clone(), old));
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
            if replacements.contains(name) {
                std::fs::rename(stage.path().join(name), &path)?;
                installed.push(path);
            }
        }
        Ok(())
    };
    if let Err(error) = apply() {
        for path in installed.into_iter().rev() {
            std::fs::remove_file(path)?;
        }
        for (path, old) in saved.into_iter().rev() {
            std::fs::rename(old, path)?;
        }
        return Err(error);
    }
    Ok(built)
}
