//! `evidence add`: scaffolding a new evidence file.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{Error, Result};
use crate::format::EVID_SCHEMA_URL;
use crate::format::document::{self, valid_id};
use crate::layout::Layout;
use crate::workspace::{Workspace, inside, normalize};

/// Starting point of a new evidence file. A scaffold only decides what is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Scaffold {
    /// A command `fetch` with a reproduction lifecycle (`[commands.fetch.reproduce]`).
    Source,
    /// A command `transform` that derives the subject from inputs.
    Derived,
    /// An editable subject with commented example evidence (with `run`: a command
    /// `generate` that produces the subject).
    #[default]
    Authored,
}

impl Scaffold {
    /// Parses `source`, `derived`, or `authored`.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "source" => Some(Self::Source),
            "derived" => Some(Self::Derived),
            "authored" => Some(Self::Authored),
            _ => None,
        }
    }
}

/// Options of [`crate::Project::add`].
#[derive(Debug, Clone)]
pub struct AddOptions {
    /// Subject path (absolute, or relative to the directory the project was opened from).
    pub subject: PathBuf,
    /// Where to write the evidence file. Defaults to `<subject>.evid` next to the subject;
    /// elsewhere, the file records the subject's location in `subject`.
    pub evid: Option<PathBuf>,
    /// Scaffold.
    pub scaffold: Scaffold,
    /// Optional explicit id / alias (when omitted, Ledger issues an opaque ID).
    pub id: Option<String>,
    /// Title (written under `[meta]`).
    pub title: Option<String>,
    /// Command (program and arguments).
    pub run: Vec<String>,
    /// Capture the command's standard output as the subject.
    pub stdout: bool,
    /// Inputs of the command.
    pub inputs: Vec<String>,
    /// Refresh interval of the command.
    pub interval: Option<String>,
    /// Tags (written under `[meta]`).
    pub tags: Vec<String>,
}

/// Creates a new evidence file and returns its path. The result is validated before writing.
pub(crate) fn add(layout: &Layout, cwd: &Path, opts: &AddOptions) -> Result<PathBuf> {
    let _lock = layout.lock()?;
    let layout = &layout.writable()?;
    layout.journal().recover()?;
    let subject = normalize(&cwd.join(&opts.subject));
    let evid = match &opts.evid {
        Some(path) => normalize(&cwd.join(path)),
        None => document::evid_path(&subject),
    };
    if !evid
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.ends_with(document::EVID_SUFFIX) && n != document::EVID_SUFFIX)
    {
        return Err(Error::Invalid(format!(
            "{}: evidence files are named `<name>.evid`",
            evid.display()
        )));
    }
    if evid.exists() {
        return Err(Error::Invalid(format!("{} already exists", evid.display())));
    }
    // Evidence files are found by scanning the project, so they must be inside it. The subject
    // may live elsewhere (with a warning).
    if !inside(layout.root(), &evid) {
        return Err(Error::Invalid(format!(
            "{} is outside the project {}; use --evid to put the evidence file inside it",
            evid.display(),
            layout.root().display()
        )));
    }
    let declared_subject = (document::subject_path(&evid).as_ref() != Some(&subject))
        .then(|| subject_entry(layout, &evid, &subject));

    let ws = Workspace::load(layout)?;
    if let Some(template) = ws.templates().iter().find(|t| t.path == evid) {
        return Err(Error::Invalid(format!(
            "{} is already a template",
            template.rel
        )));
    }
    if let Some(knowledge) = ws.knowledge().iter().find(|p| p.subject_path == subject) {
        return Err(Error::Invalid(format!(
            "subject already declared in {}",
            knowledge.evid_rel
        )));
    }
    if evid.starts_with(&subject)
        || ws
            .knowledge()
            .iter()
            .any(|p| evid.starts_with(&p.subject_path))
    {
        return Err(Error::Invalid(format!(
            "{} is inside a subject",
            evid.display()
        )));
    }
    let ledger_id = match &opts.id {
        Some(explicit) => {
            if !valid_id(explicit) {
                return Err(Error::Invalid(format!("invalid id `{explicit}`")));
            }
            if let Some(existing) = ws.get(explicit) {
                return Err(Error::Invalid(format!(
                    "id `{explicit}` is already used by {}",
                    existing.evid_rel
                )));
            }
            explicit.clone()
        }
        None => evidence_ledger::issue_id("ev_")?,
    };

    let q = |s: &str| toml_edit::Value::from(s).to_string();
    let mut text = String::new();
    text.push_str(&format!("\"$schema\" = {}\n", q(EVID_SCHEMA_URL)));
    if let Some(explicit) = &opts.id {
        text.push_str(&format!("id = {}\n", q(explicit)));
    }
    if let Some(s) = &declared_subject {
        text.push_str(&format!("subject = {}\n", q(s)));
    }
    let emit_command = |text: &mut String, name: &str| {
        text.push_str("\n[evidence]\n");
        if opts.inputs.len() == 1 {
            text.push_str(&format!("from = {}\n", q(&opts.inputs[0])));
        } else if !opts.inputs.is_empty() {
            let inputs: Vec<String> = opts.inputs.iter().map(|t| q(t)).collect();
            text.push_str(&format!("from = [{}]\n", inputs.join(", ")));
        }
        text.push_str(&format!("by = {}\n", q(name)));
        text.push_str(&format!("\n[commands.{name}]\n"));
        if opts.run.is_empty() {
            text.push_str(
                "run = [\"program\", \"--write-to\", \"{output}\"]   # TODO: the command\n",
            );
        } else {
            let run: Vec<String> = opts.run.iter().map(|a| q(a)).collect();
            text.push_str(&format!("run = [{}]\n", run.join(", ")));
        }
        if opts.stdout {
            text.push_str("stdout = true\n");
        }
        if matches!(opts.scaffold, Scaffold::Source) {
            text.push_str(&format!("\n[commands.{name}.reproduce]\nlocate = {{}}\n"));
        }
        if let Some(i) = &opts.interval {
            text.push_str(&format!(
                "\n[commands.{name}.refresh]\ninterval = {}\n",
                q(i)
            ));
        }
    };
    match opts.scaffold {
        Scaffold::Source => emit_command(&mut text, "fetch"),
        Scaffold::Derived => emit_command(&mut text, "transform"),
        Scaffold::Authored => {
            if !opts.run.is_empty() || !opts.inputs.is_empty() {
                emit_command(&mut text, "generate");
            }
            text.push_str(
                "\n# Declare manual evidence entries and pin them with `evidence update --pin`:\n\
                 # [[evidence]]\n\
                 # at = \"heading:## Summary\"          # or \"lines:10-20\", \"marker:name\"\n\
                 # from = [\"other.md\"]                # or \"other.md@sha256:...#heading:## Section\"\n",
            );
        }
    }
    if opts.title.is_some() || !opts.tags.is_empty() {
        text.push_str("\n[meta]\n");
        if let Some(t) = &opts.title {
            text.push_str(&format!("title = {}\n", q(t)));
        }
        if !opts.tags.is_empty() {
            let tags: Vec<String> = opts.tags.iter().map(|t| q(t)).collect();
            text.push_str(&format!("tags = [{}]\n", tags.join(", ")));
        }
    }

    let parsed = document::parse(&text, &evid);
    if let Some(d) = parsed.diagnostics.iter().find(|d| d.is_error()) {
        return Err(Error::Invalid(format!(
            "the new evidence file would be invalid: {d}"
        )));
    }
    let evid_dir = evid.parent().unwrap_or(layout.root());
    let dependencies: BTreeSet<String> = parsed
        .file
        .iter()
        .flat_map(|f| f.evidence.iter())
        .flat_map(|entry| entry.from.refs())
        .map(|r| match ws.resolve_target(evid_dir, &r.target) {
            Some(knowledge) => Ok(knowledge.id.clone()),
            None if valid_id(&r.target) => Ok(r.target.clone()),
            None => Err(Error::Invalid(format!(
                "cannot resolve dependency path {}",
                r.target
            ))),
        })
        .collect::<Result<_>>()?;
    let mut tx = layout.journal().begin("add")?;
    tx.stage_bytes(&evid, text.as_bytes())?;
    let mut work = crate::history::Worktree::open(layout)?;
    work.stage_definition(
        crate::history::DefinitionRevision {
            id: &ledger_id,
            path: &evid,
            text: &text,
            dependencies,
        },
        false,
        jiff::Timestamp::now(),
        &mut tx,
    )?;
    tx.commit()?;
    Ok(evid)
}

/// The `subject` value for an evidence file at `evid`: relative to its directory inside the
/// project, absolute outside it.
fn subject_entry(layout: &Layout, evid: &Path, subject: &Path) -> String {
    let dir = evid.parent().unwrap_or(Path::new("."));
    if !inside(layout.root(), subject) {
        return subject.display().to_string();
    }
    let dir: Vec<_> = dir.components().collect();
    let target: Vec<_> = subject.components().collect();
    let shared_prefix = dir.iter().zip(&target).take_while(|(a, b)| a == b).count();
    let mut parts: Vec<String> = vec!["..".into(); dir.len() - shared_prefix];
    parts.extend(
        target[shared_prefix..]
            .iter()
            .map(|c| c.as_os_str().to_string_lossy().into_owned()),
    );
    parts.join("/")
}
