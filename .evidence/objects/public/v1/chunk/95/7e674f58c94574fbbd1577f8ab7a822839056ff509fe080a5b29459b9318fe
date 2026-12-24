//! Reading, validating, and writing evidence files (`*.evid`).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::format::diagnostic::Diagnostic;
use crate::format::evid::{
    Command, EVID_SCHEMA_URL, Each, EvidenceFile, ExecSpec, FromRefs, LocatorValue,
    ReproduceCommand, SubjectSchema, TemplateDocument,
};
use crate::format::template::{self, Placeholder};
use span_select::Selector;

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
    /// The parsed definition, when the document is a valid definition.
    pub file: Option<EvidenceFile>,
    /// The parsed template, when the document is a valid template (`[each]`).
    pub template: Option<TemplateDocument>,
    /// Problems found (errors and warnings).
    pub diagnostics: Vec<Diagnostic>,
}

impl Parsed {
    /// Whether any diagnostic is an error.
    pub fn has_errors(&self) -> bool {
        self.diagnostics.iter().any(Diagnostic::is_error)
    }

    /// Whether the document is a valid definition or template.
    pub fn is_valid(&self) -> bool {
        self.file.is_some() || self.template.is_some()
    }

    /// The identifier or alias the document declares for itself: `each.id` of a template,
    /// `id` of a definition.
    pub fn declared_id(&self) -> Option<&str> {
        match (&self.file, &self.template) {
            (Some(file), _) => file.id.as_deref(),
            (None, Some(template)) => template.each.id.as_deref(),
            (None, None) => None,
        }
    }

    pub(crate) fn only(diagnostics: Vec<Diagnostic>) -> Self {
        Self {
            file: None,
            template: None,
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
    let mut json = match toml_edit::de::from_document::<serde_json::Value>(doc.clone().into_mut()) {
        Ok(json) => json,
        Err(e) => {
            return Parsed::only(vec![Diagnostic::error("toml", e.to_string()).in_file(path)]);
        }
    };
    let mut diagnostics = Vec::new();
    let evidence_array = json
        .get("evidence")
        .is_some_and(serde_json::Value::is_array);
    if let Some(fields) = json.as_object_mut()
        && let Some(each) = fields.remove("each")
    {
        let template = match serde_json::from_value::<Each>(each) {
            Ok(each) => Some(TemplateDocument {
                each,
                body: std::mem::take(fields),
            }),
            Err(e) => {
                diagnostics.push(
                    Diagnostic::error("template", format!("each: {e}"))
                        .in_file(path)
                        .at_pointer("/each"),
                );
                None
            }
        };
        if let Some(template) = &template {
            diagnostics.extend(
                check_template_document(template, evidence_array)
                    .into_iter()
                    .map(|d| lines.locate(d, path)),
            );
        }
        return Parsed {
            file: None,
            template: template.filter(|_| !diagnostics.iter().any(Diagnostic::is_error)),
            diagnostics,
        };
    }
    let file = match serde_json::from_value::<EvidenceFile>(json) {
        Ok(file) => Some(file),
        Err(e) => {
            diagnostics.push(Diagnostic::error("schema", e.to_string()).in_file(path));
            None
        }
    };
    if let Some(file) = &file {
        diagnostics.extend(
            check(file, evidence_array)
                .into_iter()
                .map(|d| lines.locate(d, path)),
        );
    }
    Parsed {
        file: file.filter(|_| !diagnostics.iter().any(Diagnostic::is_error)),
        template: None,
        diagnostics,
    }
}

/// Rules of a template document (`[each]`).
fn check_each(template: &TemplateDocument, out: &mut Vec<Diagnostic>) {
    let each = &template.each;
    let err = |msg: String, ptr: &str| Diagnostic::error("template", msg).at_pointer(ptr);
    if let Some(id) = &each.id
        && !valid_id(id)
    {
        out.push(err(format!("invalid template id `{id}`"), "/each/id"));
    }
    match (&each.key, &each.by) {
        (Some(key), None) => {
            if let Err(message) = evidence_template::check_pointer(key) {
                out.push(err(message, "/each/key"));
            }
            if each
                .from
                .at
                .as_ref()
                .is_some_and(|at| !matches!(at, Selector::Json(_)))
            {
                out.push(err(
                    "`each.key` reads JSON items; select them with a `json:` selector".into(),
                    "/each/from",
                ));
            }
        }
        (None, Some(by)) => {
            if by.trim().is_empty() {
                out.push(err("`each.by` names no item reader".into(), "/each/by"));
            }
            if each.from.at.is_some() {
                out.push(err(
                    "an item reader receives the whole input; remove the selector".into(),
                    "/each/from",
                ));
            }
        }
        _ => out.push(err(
            "set exactly one of `each.key` and `each.by`".into(),
            "/each",
        )),
    }
    if template
        .body
        .get("subject")
        .and_then(serde_json::Value::as_str)
        .is_none_or(|s| s.trim().is_empty())
    {
        out.push(err(
            "a template needs an explicit `subject`, usually with a `${/pointer}` placeholder"
                .into(),
            "/subject",
        ));
    }
}

/// Rules of a template: `[each]`, and the definition it renders, with each placeholder
/// standing for an arbitrary item value.
fn check_template_document(template: &TemplateDocument, evidence_array: bool) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    check_each(template, &mut out);
    match probe(&template.body) {
        Ok(probe) => out.extend(check(&probe, evidence_array)),
        Err((message, pointer)) => {
            let error = Diagnostic::error("schema", message);
            out.push(match pointer {
                Some(pointer) => error.at_pointer(&pointer),
                None => error,
            });
        }
    }
    out
}

/// The definition a template renders when every placeholder reads `item`. A placeholder
/// where the definition expects another type or value is left out: it is checked once an
/// item is substituted.
fn probe(
    body: &serde_json::Map<String, serde_json::Value>,
) -> Result<EvidenceFile, (String, Option<String>)> {
    let mut value = serde_json::Value::Object(body.clone());
    let placeholders = evidence_template::placeholder_paths(&value);
    evidence_template::erase(&mut value, "item");
    if let Ok(file) = serde_json::from_value(value.clone()) {
        return Ok(file);
    }
    let mismatches = crate::format::schema::definition_mismatches(&value);
    for path in placeholders.iter().filter(|p| mismatches.contains(p)) {
        let Some((parent, name)) = path.rsplit_once('/') else {
            continue;
        };
        if let Some(serde_json::Value::Object(fields)) = value.pointer_mut(parent) {
            fields.remove(&name.replace("~1", "/").replace("~0", "~"));
        }
    }
    serde_json::from_value(value).map_err(|e| {
        let pointer = mismatches
            .into_iter()
            .filter(|m| !placeholders.contains(m))
            .max_by_key(String::len);
        (e.to_string(), pointer)
    })
}

/// File-local semantic rules of a definition.
pub(crate) fn check(file: &EvidenceFile, evidence_array: bool) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let err = |code, msg: String, ptr: &str| Diagnostic::error(code, msg).at_pointer(ptr);

    if file.schema_url != EVID_SCHEMA_URL {
        out.push(err(
            "version",
            format!(
                "unsupported `$schema` `{}` (expected `{EVID_SCHEMA_URL}`)",
                file.schema_url
            ),
            "/$schema",
        ));
    }

    if let Some(id) = &file.id
        && !valid_id(id)
    {
        out.push(err(
            "id",
            format!(
                "invalid id `{id}`: {}",
                if id.len() > 128 {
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

    if let Some(SubjectSchema::File(path)) = &file.schema
        && path.trim().is_empty()
    {
        out.push(err(
            "schema-definition",
            "`schema` file path cannot be empty".into(),
            "/schema",
        ));
    }

    let mut automated_indices = Vec::new();
    let mut used_commands = HashSet::new();
    let mut seen_citation_keys = HashSet::new();
    let mut producer_inputs: Option<Vec<String>> = None;

    for (i, entry) in file.evidence.iter().enumerate() {
        let ptr = if evidence_array {
            format!("/evidence/{i}")
        } else {
            "/evidence".to_owned()
        };
        if let Some(id) = &entry.id
            && !valid_entry_id(id)
        {
            out.push(err(
                "id",
                format!(
                    "invalid evidence entry id `{id}`: use letters, digits, `.`, `_`, `-` (starting with a letter or digit)"
                ),
                &format!("{ptr}/id"),
            ));
        }

        if entry
            .unreliable
            .as_ref()
            .is_some_and(|reason| reason.trim().is_empty())
        {
            out.push(err(
                "evidence",
                "`unreliable` needs the reason the evidence cannot be relied on".into(),
                &format!("{ptr}/unreliable"),
            ));
        }

        if let Some(cmd_name) = &entry.by {
            automated_indices.push((i, cmd_name.as_str()));
            if !valid_id(cmd_name) {
                out.push(err(
                    "id",
                    format!(
                        "invalid command name `{cmd_name}`: use lowercase letters, digits, `.`, `_`, `-`"
                    ),
                    &format!("{ptr}/by"),
                ));
            }
            if entry.at.is_some() {
                out.push(err(
                    "evidence",
                    format!(
                        "automated evidence entry `by = \"{cmd_name}\"` produces the whole subject and cannot set `at`"
                    ),
                    &format!("{ptr}/at"),
                ));
            }
            if file.commands.contains_key(cmd_name) {
                used_commands.insert(cmd_name.as_str());
            } else {
                out.push(err(
                    "command",
                    format!("`by` references unknown command `{cmd_name}` (declare `[commands.{cmd_name}]`)"),
                    &format!("{ptr}/by"),
                ));
            }

            if entry.from.queries().next().is_some() {
                out.push(err(
                    "reference",
                    "a command takes references as inputs; `query` is only for manual evidence"
                        .into(),
                    &format!("{ptr}/from"),
                ));
            }

            let mut names = Vec::new();
            let mut seen_names = HashSet::new();
            for (alias, reference) in entry.from.entries() {
                let name = FromRefs::input_name(alias, reference);
                if !seen_names.insert(name.clone()) {
                    out.push(err(
                        "duplicate",
                        format!(
                            "input name `{name}` is used twice; use a named `from = {{ ... }}` map"
                        ),
                        &format!("{ptr}/from"),
                    ));
                }
                names.push(name);
            }
            if producer_inputs.is_none() {
                producer_inputs = Some(names);
            }
        } else {
            if entry.from.is_empty() && entry.unreliable.is_none() {
                out.push(err(
                    "evidence",
                    "manual evidence entry needs `from` (or set `by` for automated generation, or `unreliable` with the reason it has no grounds to cite)"
                        .into(),
                    &ptr,
                ));
            }
            if entry.from.is_named() {
                out.push(err(
                    "reference",
                    "named `from = { ... }` maps are only for automated commands with `by`".into(),
                    &format!("{ptr}/from"),
                ));
            }
            let key = entry.key();
            if !seen_citation_keys.insert(key.clone()) {
                out.push(err(
                    "duplicate",
                    format!(
                        "duplicate evidence entry `{key}`; combine `from` references or give each entry a distinct `id`"
                    ),
                    &ptr,
                ));
            }
        }
    }

    if automated_indices.len() > 1 {
        let names = automated_indices
            .iter()
            .map(|(_, name)| format!("`{name}`"))
            .collect::<Vec<_>>()
            .join(", ");
        let second_ptr = format!("/evidence/{}", automated_indices[1].0);
        out.push(err(
            "subject-writers",
            format!(
                "{} evidence entries produce the subject ({names}); at most one may",
                automated_indices.len()
            ),
            &second_ptr,
        ));
    }

    let input_names = producer_inputs.unwrap_or_default();
    for (name, command) in &file.commands {
        let ptr = format!("/commands/{}", pointer_token(name));
        if !valid_id(name) {
            out.push(err(
                "id",
                format!(
                    "invalid command name `{name}`: use lowercase letters, digits, `.`, `_`, `-`"
                ),
                &ptr,
            ));
        }
        if !used_commands.contains(name.as_str()) {
            out.push(
                Diagnostic::warning(
                    "command-unused",
                    format!("`[commands.{name}]` is not referenced by any `evidence.by`"),
                )
                .at_pointer(&ptr),
            );
        }
        check_command(name, command, &input_names, &ptr, &mut out);
    }

    out
}

fn pointer_token(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

fn check_command(
    name: &str,
    command: &Command,
    input_names: &[String],
    ptr: &str,
    out: &mut Vec<Diagnostic>,
) {
    check_exec_spec(
        name,
        command.exec_spec(),
        input_names,
        TemplateUse::Run,
        ptr,
        out,
    );

    if let Some(verify) = &command.verify {
        let vptr = format!("{ptr}/verify");
        check_exec_spec(
            name,
            verify.exec_spec(),
            input_names,
            TemplateUse::Command,
            &vptr,
            out,
        );
    }

    if let Some(repro) = &command.reproduce {
        let rptr = format!("{ptr}/reproduce");
        if repro.locate.is_empty() && !repro.run.is_empty() {
            out.push(
                Diagnostic::error(
                    "reproduce-locate",
                    "a `reproduce.run` command needs at least one `reproduce.locate` value",
                )
                .at_pointer(format!("{rptr}/run")),
            );
        }
        for (k, v) in &repro.locate {
            let lptr = format!("{rptr}/locate/{}", pointer_token(k));
            match v {
                LocatorValue::Text(t) => {
                    check_template(name, t, input_names, TemplateUse::Locator, &lptr, out);
                }
                LocatorValue::Command(args) => {
                    if args.first().is_none_or(|p| p.trim().is_empty()) {
                        out.push(
                            Diagnostic::error("run", format!("locator `{k}` needs a program"))
                                .at_pointer(&lptr),
                        );
                    }
                    for (i, arg) in args.iter().enumerate() {
                        check_template(
                            name,
                            arg,
                            input_names,
                            TemplateUse::Locator,
                            &format!("{lptr}/{i}"),
                            out,
                        );
                    }
                }
            }
        }
        if !repro.run.is_empty() {
            check_exec_spec(
                name,
                repro.exec_spec(command),
                input_names,
                TemplateUse::Reproduce(repro),
                &rptr,
                out,
            );
        }
    }
}

/// Locator values are stored, and only the reproduction command may read them.
#[derive(Clone, Copy)]
enum TemplateUse<'a> {
    /// The command that produces the subject.
    Run,
    Command,
    Locator,
    Reproduce(&'a ReproduceCommand),
}

fn check_exec_spec(
    name: &str,
    spec: ExecSpec<'_>,
    input_names: &[String],
    usage: TemplateUse<'_>,
    ptr: &str,
    out: &mut Vec<Diagnostic>,
) {
    if spec.run.first().is_none_or(|p| p.trim().is_empty()) {
        out.push(
            Diagnostic::error("run", "`run` needs a program").at_pointer(format!("{ptr}/run")),
        );
    }
    for (i, arg) in spec.run.iter().enumerate() {
        check_template(
            name,
            arg,
            input_names,
            usage,
            &format!("{ptr}/run/{i}"),
            out,
        );
    }
    let usage = match usage {
        TemplateUse::Run => TemplateUse::Command,
        usage => usage,
    };
    let mut check = |text: &str, pointer: &str| {
        check_template(name, text, input_names, usage, pointer, out);
    };
    for (k, v) in spec.env {
        check(v, &format!("{ptr}/env/{}", pointer_token(k)));
    }
    if let Some(cwd) = spec.cwd {
        check(cwd, &format!("{ptr}/cwd"));
    }
    if let Some(stdin) = spec.stdin {
        check(stdin, &format!("{ptr}/stdin"));
    }
}

fn check_template(
    name: &str,
    text: &str,
    input_names: &[String],
    usage: TemplateUse<'_>,
    ptr: &str,
    out: &mut Vec<Diagnostic>,
) {
    let found = match template::placeholders(text) {
        Ok(found) => found,
        Err(e) => {
            out.push(Diagnostic::error("placeholder", e).at_pointer(ptr));
            return;
        }
    };
    for p in found {
        match p {
            Placeholder::SingleInputSnapshot
                if input_names.len() > 1 && input_names.iter().any(|n| n == "snapshot") => {}
            Placeholder::Simple("input") | Placeholder::SingleInputSnapshot
                if input_names.len() != 1 =>
            {
                out.push(
                    Diagnostic::error(
                        "placeholder",
                        format!(
                            "`{{input}}` requires exactly one declared `from` input (command `{name}` has {})",
                            input_names.len()
                        ),
                    )
                    .at_pointer(ptr),
                );
            }
            Placeholder::Input(n) | Placeholder::InputSnapshot(n)
                if !input_names.iter().any(|known| known == n) =>
            {
                out.push(
                    Diagnostic::error(
                        "placeholder",
                        format!("`{{input.{n}}}` does not name an input of `{name}`"),
                    )
                    .at_pointer(ptr),
                );
            }
            Placeholder::Simple("lineage") if !matches!(usage, TemplateUse::Run) => {
                out.push(
                    Diagnostic::error(
                        "placeholder",
                        format!("`{{lineage}}` is only available in `commands.{name}.run`"),
                    )
                    .at_pointer(ptr),
                );
            }
            Placeholder::Locate(k) if !matches!(usage, TemplateUse::Reproduce(_)) => {
                out.push(
                    Diagnostic::error(
                        "placeholder",
                        format!("`{{locate.{k}}}` is only available in `reproduce.run`"),
                    )
                    .at_pointer(ptr),
                );
            }
            Placeholder::Locate(k) if matches!(usage, TemplateUse::Reproduce(repro) if !repro.locate.contains_key(k)) =>
            {
                out.push(
                    Diagnostic::error(
                        "reproduce-placeholder",
                        format!("unknown locate placeholder `{{locate.{k}}}`"),
                    )
                    .at_pointer(ptr),
                );
            }
            Placeholder::Env(_) if matches!(usage, TemplateUse::Locator) => {
                out.push(
                    Diagnostic::error(
                        "placeholder",
                        "`{env.NAME}` is not allowed in a `locate` value: locator values are recorded and environment variables may hold secrets",
                    )
                    .at_pointer(ptr),
                );
            }
            _ => {}
        }
    }
}

/// Whether `id` is a valid explicit evidence id or command name.
pub fn valid_id(id: &str) -> bool {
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

fn valid_entry_id(id: &str) -> bool {
    if id.is_empty() || id.len() > 128 {
        return false;
    }
    let mut chars = id.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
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

/// Parses a declaration as a comparable value.
pub(crate) fn definition_in(text: &str) -> Option<toml::Table> {
    toml::from_str(text).ok()
}

/// Renders a new evidence declaration.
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
        .split(|&byte| byte == b'\n')
        .count()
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
