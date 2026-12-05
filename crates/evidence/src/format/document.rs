//! Reading, validating, and writing evidence files.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::format::diagnostic::Diagnostic;
use crate::format::evid::{
    Action, EvidenceFile, FORMAT_VERSION, LocatorValue, Production, Reference, in_namespace,
    namespaces_overlap,
};
use crate::format::template::{self, Placeholder};

/// Suffix of evidence files.
pub(crate) const EVID_SUFFIX: &str = ".evid";

/// Returns the subject path of an evidence file (`data.json.evid` → `data.json`).
pub fn subject_path(evid_path: &Path) -> Option<PathBuf> {
    let name = evid_path.file_name()?.to_str()?;
    let subject = name.strip_suffix(EVID_SUFFIX)?;
    if subject.is_empty() {
        return None;
    }
    Some(evid_path.with_file_name(subject))
}

/// Returns the evidence file path for a subject (`data.json` → `data.json.evid`).
pub fn evid_path(subject: &Path) -> PathBuf {
    let mut name = subject
        .file_name()
        .map(std::ffi::OsStr::to_os_string)
        .unwrap_or_default();
    name.push(EVID_SUFFIX);
    subject.with_file_name(name)
}

/// Result of parsing an evidence file.
#[derive(Debug, Clone)]
pub struct Parsed {
    /// The parsed definition.
    pub file: Option<EvidenceFile>,
    /// Problems found (errors and warnings).
    pub diagnostics: Vec<Diagnostic>,
}

impl Parsed {
    /// Whether any diagnostic is an error.
    pub fn has_errors(&self) -> bool {
        self.diagnostics.iter().any(Diagnostic::is_error)
    }

    pub(crate) fn only(diagnostics: Vec<Diagnostic>) -> Self {
        Self {
            file: None,
            diagnostics,
        }
    }
}

/// Finds lines of JSON Pointers in a TOML document.
pub(crate) struct Lines<'a> {
    text: &'a str,
    doc: &'a toml_edit::Document<&'a str>,
}

impl Lines<'_> {
    /// Labels a diagnostic with `path` and the line of its pointer.
    pub(crate) fn locate(&self, d: Diagnostic, path: &Path) -> Diagnostic {
        let line = d
            .pointer
            .as_deref()
            .and_then(|p| span_of_pointer(self.doc, p))
            .map(|s| line_of(self.text, s));
        d.in_file(path).at_line(line)
    }
}

/// Parses and validates evidence file `text` (syntax, typed structure, and file-local rules).
///
/// `path` is only used to label diagnostics.
pub fn parse(text: &str, path: &Path) -> Parsed {
    let doc = match toml_edit::Document::parse(text) {
        Ok(doc) => doc,
        Err(e) => {
            let line = e.span().map(|s| line_of(text, s.start));
            return Parsed::only(vec![
                Diagnostic::error("toml", e.message().to_owned())
                    .in_file(path)
                    .at_line(line),
            ]);
        }
    };
    let lines = Lines { text, doc: &doc };
    let json = match toml_edit::de::from_document::<serde_json::Value>(doc.clone().into_mut()) {
        Ok(json) => json,
        Err(e) => {
            return Parsed::only(vec![Diagnostic::error("toml", e.to_string()).in_file(path)]);
        }
    };
    let mut diagnostics = Vec::new();
    let file = match serde_json::from_value::<EvidenceFile>(json) {
        Ok(file) => Some(file),
        Err(e) => {
            diagnostics.push(Diagnostic::error("schema", e.to_string()).in_file(path));
            None
        }
    };
    if let Some(file) = &file {
        diagnostics.extend(check(file).into_iter().map(|d| lines.locate(d, path)));
    }
    Parsed {
        file: file.filter(|_| !diagnostics.iter().any(Diagnostic::is_error)),
        diagnostics,
    }
}

/// File-local semantic rules.
pub(crate) fn check(file: &EvidenceFile) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let err = |code, msg: String, ptr: &str| Diagnostic::error(code, msg).at_pointer(ptr);

    if file.version != FORMAT_VERSION {
        out.push(err(
            "version",
            format!(
                "unsupported evidence file version `{}` (expected `{FORMAT_VERSION}`)",
                file.version
            ),
            "/version",
        ));
    }

    if !valid_id(&file.id) {
        out.push(err(
            "id",
            format!(
                "invalid id `{}`: {}",
                file.id,
                if file.id.len() > 128 {
                    "an evidence id can be at most 128 bytes"
                } else {
                    "use lowercase letters, digits, `.`, `_`, `-` (starting with a letter or digit)"
                }
            ),
            "/id",
        ));
    }
    if let Some(subject) = &file.subject
        && (subject.trim().is_empty() || subject.ends_with(EVID_SUFFIX))
    {
        out.push(err(
            "subject",
            format!("`subject` must name the file or directory described, not `{subject}`"),
            "/subject",
        ));
    }

    // Productions.
    let mut names = HashSet::new();
    let mut namespaces: Vec<(&str, usize)> = Vec::new();
    let writers: Vec<usize> = (0..file.productions.len())
        .filter(|&i| file.productions[i].writes_subject())
        .collect();
    if writers.len() > 1 {
        out.push(err(
            "subject-writers",
            format!(
                "{} productions write the subject ({}); at most one may",
                writers.len(),
                writers
                    .iter()
                    .map(|&i| format!("`{}`", file.productions[i].name))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            &format!("/productions/{}", writers[1]),
        ));
    }
    for (i, p) in file.productions.iter().enumerate() {
        let ptr = format!("/productions/{i}");
        if !valid_id(&p.name) {
            out.push(err(
                "id",
                format!(
                    "invalid production name `{}`: use lowercase letters, digits, `.`, `_`, `-`",
                    p.name
                ),
                &format!("{ptr}/name"),
            ));
        }
        if !names.insert(p.name.as_str()) {
            out.push(err(
                "duplicate",
                format!("production name `{}` is used twice", p.name),
                &format!("{ptr}/name"),
            ));
        }
        let mut seen = HashSet::new();
        for o in &p.writes {
            if !seen.insert(*o) {
                out.push(err(
                    "production",
                    format!("`writes` of `{}` lists an output twice", p.name),
                    &format!("{ptr}/writes"),
                ));
            }
        }
        if p.writes.is_empty() {
            out.push(err(
                "production",
                format!(
                    "`writes` of `{}` must name `subject`, `claims`, or both",
                    p.name
                ),
                &format!("{ptr}/writes"),
            ));
        }
        match (&p.namespace, p.writes_claims()) {
            (None, true) => out.push(err(
                "namespace",
                format!(
                    "production `{}` writes claims and needs a `namespace`",
                    p.name
                ),
                &ptr,
            )),
            (Some(_), false) => out.push(err(
                "namespace",
                format!(
                    "production `{}` has a `namespace` but does not write claims",
                    p.name
                ),
                &format!("{ptr}/namespace"),
            )),
            (Some(ns), true) => {
                if !valid_namespace(ns) {
                    out.push(err(
                        "namespace",
                        format!(
                            "invalid namespace `{ns}`: use dot-separated names of letters and digits"
                        ),
                        &format!("{ptr}/namespace"),
                    ));
                }
                for (other, j) in &namespaces {
                    if namespaces_overlap(ns, other) {
                        out.push(err(
                            "namespace",
                            format!(
                                "namespace `{ns}` overlaps `{other}` of production `{}`",
                                file.productions[*j].name
                            ),
                            &format!("{ptr}/namespace"),
                        ));
                    }
                }
                namespaces.push((ns, i));
            }
            (None, false) => {}
        }
        let mut input_names = HashSet::new();
        for (j, input) in p.inputs.iter().enumerate() {
            let iptr = format!("{ptr}/inputs/{j}");
            if !valid_id(input.id()) {
                out.push(err(
                    "reference",
                    format!("invalid input reference `{}`", input.id()),
                    &iptr,
                ));
            }
            if !input_names.insert(input.name()) {
                out.push(err(
                    "duplicate",
                    format!("input name `{}` is used twice", input.name()),
                    &iptr,
                ));
            }
            if input.id() == file.id && p.writes_subject() && !input.is_fixed() {
                out.push(err(
                    "cycle",
                    format!(
                        "production `{}` writes the subject and cannot read its current version \
                         as an input",
                        p.name
                    ),
                    &iptr,
                ));
            }
        }
        if let Some(name) = &p.marker_input
            && (!p.writes_subject()
                || p.is_acquisition()
                || !p
                    .inputs
                    .iter()
                    .any(|input| input.name() == name && input.selector().is_none()))
        {
            out.push(err(
                "marker-input",
                "`marker_input` requires a subject-writing derivation and must name an input file without a selector".into(),
                &format!("{ptr}/marker_input"),
            ));
        }
        check_action(p, &p.action(), &ptr, ActionKind::Production, &mut out);
        if !p.reconstruct.is_empty() {
            if !p.is_acquisition() || p.locator.is_empty() {
                out.push(
                    Diagnostic::error(
                        "reconstruct-acquisition",
                        "a reconstruction command needs an acquisition with public locator values",
                    )
                    .at_pointer(format!("{ptr}/reconstruct")),
                );
            }
            for (index, arg) in p.reconstruct.iter().enumerate() {
                if let Err(message) = template::expand(arg, |placeholder| {
                    if let Placeholder::Locator(name) = placeholder
                        && !p.locator.contains_key(name)
                    {
                        return Err(format!("unknown locator placeholder `{{locator.{name}}}`"));
                    }
                    Ok(String::new())
                }) {
                    out.push(
                        Diagnostic::error("reconstruct-placeholder", message)
                            .at_pointer(format!("{ptr}/reconstruct/{index}")),
                    );
                }
            }
        }
    }
    if let Some(verify) = &file.verify {
        let probe = Production {
            name: "verify".into(),
            writes: vec![crate::format::Output::Subject],
            namespace: None,
            run: verify.run.clone(),
            stdout: false,
            marker_input: None,
            stdin: None,
            env: std::collections::BTreeMap::new(),
            cwd: None,
            timeout: None,
            interval: None,
            inputs: Vec::new(),
            locator: std::collections::BTreeMap::new(),
            acquisition: false,
            reconstruct: Vec::new(),
        };
        check_action(&probe, verify, "/verify", ActionKind::Verify, &mut out);
        if writers.is_empty() {
            out.push(
                Diagnostic::warning(
                    "verify-unused",
                    "`[verify]` checks new subject versions, but no production writes the subject",
                )
                .at_pointer("/verify"),
            );
        }
    }

    // Claims.
    let mut seen_claims = HashSet::new();
    for (i, claim) in file.claims.iter().enumerate() {
        let ptr = format!("/claims/{i}");
        if !valid_claim_id(&claim.id) {
            out.push(err(
                "id",
                format!(
                    "invalid claim id `{}`: use letters, digits, `.`, `_`, `-` (starting with a letter or digit)",
                    claim.id
                ),
                &format!("{ptr}/id"),
            ));
        }
        if !seen_claims.insert(claim.id.as_str()) {
            out.push(err(
                "duplicate",
                format!("claim id `{}` is used twice", claim.id),
                &ptr,
            ));
        }
        if claim.evidence.is_empty() {
            out.push(err(
                "claim",
                format!(
                    "claim `{}` needs `evidence`; declare primary information with `[[primary]]`",
                    claim.id
                ),
                &ptr,
            ));
        }
        if let Some((ns, j)) = namespaces
            .iter()
            .find(|(ns, _)| in_namespace(ns, &claim.id))
        {
            out.push(err(
                "namespace",
                format!(
                    "claim `{}` lies in namespace `{ns}` of production `{}`; hand-written claims \
                     must use other ids",
                    claim.id, file.productions[*j].name
                ),
                &format!("{ptr}/id"),
            ));
        }
        for (j, r) in claim.evidence.iter().enumerate() {
            if !valid_id(r.id()) {
                out.push(err(
                    "reference",
                    format!("invalid evidence reference `{}`", r.id()),
                    &format!("{ptr}/evidence/{j}"),
                ));
            }
            if let Reference::Detailed(d) = r
                && d.alias.is_some()
            {
                out.push(err(
                    "reference",
                    "`as` belongs in production inputs, not claim references".into(),
                    &format!("{ptr}/evidence/{j}/as"),
                ));
            }
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActionKind {
    Production,
    Verify,
}

/// Rules for one command.
fn check_action(
    production: &Production,
    action: &Action,
    ptr: &str,
    kind: ActionKind,
    out: &mut Vec<Diagnostic>,
) {
    let err = |code, msg: String, field: &str| {
        Diagnostic::error(code, msg).at_pointer(format!("{ptr}{field}"))
    };
    if action.run.first().is_none_or(|p| p.trim().is_empty()) {
        out.push(err("run", "`run` needs a program".into(), "/run"));
    }
    if kind == ActionKind::Verify {
        if action.stdout {
            out.push(err(
                "action-field",
                "`stdout` is not allowed in `[verify]`: a check reads `{output}`".into(),
                "/stdout",
            ));
        }
        if !action.locator.is_empty() {
            out.push(err(
                "action-field",
                "`locator` is not allowed in `[verify]`".into(),
                "/locator",
            ));
        }
    }

    let names: Vec<&str> = production.inputs.iter().map(Reference::name).collect();
    // (pointer, template, is a stored locator value)
    let mut templates: Vec<(String, &str, bool)> = Vec::new();
    for (i, arg) in action.run.iter().enumerate() {
        templates.push((format!("/run/{i}"), arg, false));
    }
    for (k, v) in &action.env {
        templates.push((format!("/env/{k}"), v, false));
    }
    if let Some(cwd) = &action.cwd {
        templates.push(("/cwd".into(), cwd, false));
    }
    if let Some(stdin) = &action.stdin {
        templates.push(("/stdin".into(), stdin, false));
    }
    for (k, v) in &action.locator {
        match v {
            LocatorValue::Text(t) => templates.push((format!("/locator/{k}"), t, true)),
            LocatorValue::Command(c) => {
                if c.first().is_none_or(|p| p.trim().is_empty()) {
                    out.push(err(
                        "run",
                        format!("locator `{k}` needs a program"),
                        &format!("/locator/{k}"),
                    ));
                }
                for (i, arg) in c.iter().enumerate() {
                    // Locator commands produce public locator values and must not interpolate env secrets.
                    templates.push((format!("/locator/{k}/{i}"), arg, true));
                }
            }
        }
    }
    for (field, text, stored) in templates {
        let found = match template::placeholders(text) {
            Ok(found) => found,
            Err(e) => {
                out.push(err("placeholder", e, &field));
                continue;
            }
        };
        for p in found {
            match p {
                Placeholder::Input(n) | Placeholder::InputSnapshot(n) if !names.contains(&n) => {
                    out.push(err(
                        "placeholder",
                        format!(
                            "`{{input.{n}}}` does not name an input of `{}`",
                            production.name
                        ),
                        &field,
                    ));
                }
                Placeholder::Simple("output")
                    if kind == ActionKind::Production && !production.writes_subject() =>
                {
                    out.push(err(
                        "placeholder",
                        format!(
                            "`{{output}}`: production `{}` does not write the subject",
                            production.name
                        ),
                        &field,
                    ));
                }
                Placeholder::Simple("claims")
                    if kind == ActionKind::Verify || !production.writes_claims() =>
                {
                    out.push(err(
                        "placeholder",
                        "`{claims}` is only available to productions that write claims".into(),
                        &field,
                    ));
                }
                Placeholder::Locator(_) => out.push(err(
                    "placeholder",
                    "locator placeholders are only used in reconstruct".into(),
                    &field,
                )),
                Placeholder::Env(_) if stored => {
                    out.push(err(
                        "placeholder",
                        "`{env.NAME}` is not allowed in a locator value: locator values identify acquisition versions and environment variables may hold secrets"
                            .into(),
                        &field,
                    ));
                }
                _ => {}
            }
        }
    }
}

/// Whether `id` is a valid evidence id.
pub(crate) fn valid_id(id: &str) -> bool {
    if id.is_empty() || id.len() > 128 {
        return false;
    }
    let mut chars = id.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && chars
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
}

fn valid_claim_id(id: &str) -> bool {
    if id.is_empty() || id.len() > 128 {
        return false;
    }
    let mut chars = id.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn valid_namespace(ns: &str) -> bool {
    !ns.is_empty()
        && ns.split('.').all(|segment| {
            let mut chars = segment.chars();
            chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
                && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        })
}

/// Error writing an evidence file.
#[derive(Debug, thiserror::Error)]
pub enum WriteError {
    /// I/O failure.
    #[error("{0}: {1}")]
    Io(PathBuf, #[source] std::io::Error),
    /// The existing file is not valid TOML.
    #[error("{0}: {1}")]
    Toml(PathBuf, String),
}

/// Parses a definition as a comparable value.
pub(crate) fn definition_in(text: &str) -> Option<toml::Table> {
    toml::from_str(text).ok()
}

/// Renders a new evidence definition.
pub fn render(file: &EvidenceFile) -> Result<String, String> {
    toml::to_string(file).map_err(|e| e.to_string())
}

/// Writes `bytes` to `path` atomically.
pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), WriteError> {
    evidence_ledger::fs::atomic_write(path, bytes)
        .map_err(|error| WriteError::Io(path.into(), error))
}

/// 1-based line of byte `offset`.
pub(crate) fn line_of(text: &str, offset: usize) -> usize {
    text.as_bytes()[..offset.min(text.len())]
        .iter()
        .filter(|b| **b == b'\n')
        .count()
        + 1
}

/// Best-effort byte offset of the value a JSON Pointer refers to in a TOML document.
fn span_of_pointer(doc: &toml_edit::Document<&str>, pointer: &str) -> Option<usize> {
    let tokens: Vec<String> = pointer
        .split('/')
        .skip(1)
        .map(|t| t.replace("~1", "/").replace("~0", "~"))
        .collect();
    descend_table(doc.as_table(), &tokens, None)
}

fn descend_table(
    table: &toml_edit::Table,
    rest: &[String],
    mut best: Option<usize>,
) -> Option<usize> {
    if let Some(s) = table.span() {
        best = Some(s.start);
    }
    let Some((first, tail)) = rest.split_first() else {
        return best;
    };
    if let Some(key) = table.key(first) {
        best = key.span().map(|s| s.start).or(best);
    }
    match table.get(first) {
        Some(toml_edit::Item::Table(t)) => descend_table(t, tail, best),
        Some(toml_edit::Item::Value(v)) => {
            let found = match (v, tail.first()) {
                (toml_edit::Value::InlineTable(t), Some(k)) => t.get(k),
                (toml_edit::Value::Array(a), Some(k)) => {
                    k.parse::<usize>().ok().and_then(|i| a.get(i))
                }
                _ => None,
            };
            found
                .and_then(toml_edit::Value::span)
                .map(|s| s.start)
                .or(best)
        }
        Some(toml_edit::Item::ArrayOfTables(a)) => match tail.split_first() {
            Some((idx, tail)) => match idx.parse::<usize>().ok().and_then(|i| a.get(i)) {
                Some(t) => descend_table(t, tail, best),
                None => best,
            },
            None => best,
        },
        _ => best,
    }
}
