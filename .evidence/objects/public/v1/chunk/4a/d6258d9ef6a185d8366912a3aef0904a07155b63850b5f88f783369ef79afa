//! Placeholders in command lifecycles (`run`, `env`, `cwd`, `stdin`, `locate`).
//!
//! | Placeholder | Value |
//! |-------------|-------|
//! | `{output}` | path the command writes the new subject to (in `verify`: the candidate) |
//! | `{subject}` | read-only copy of the subject version the run sees |
//! | `{root}` | project root |
//! | `{dir}` | directory of the evidence file |
//! | `{id}` | evidence id |
//! | `{cache}` | persistent cache directory of this evidence |
//! | `{context}` | JSON file describing the run: id, command, inputs with paths and snapshots |
//! | `{input}` | read-only copy of the single declared input |
//! | `{input.snapshot}` | snapshot id of the single declared input |
//! | `{input.NAME}` | read-only copy of input `NAME` at the captured version |
//! | `{input.NAME.snapshot}` | snapshot id of input `NAME` |
//! | `{env.NAME}` | environment variable `NAME` (error if unset) |
//! | `{locate.KEY}` | recorded locator value `KEY` (in `reproduce.run` only) |
//! | `{{` / `}}` | literal `{` / `}` |

/// Names of the placeholders without a dot.
pub(crate) const SIMPLE: &[&str] = &[
    "output", "subject", "root", "dir", "id", "cache", "context", "input",
];

/// A parsed placeholder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Placeholder<'a> {
    /// One of [`SIMPLE`].
    Simple(&'a str),
    /// `{input.snapshot}` for single-input commands.
    SingleInputSnapshot,
    /// `{input.NAME}`.
    Input(&'a str),
    /// `{input.NAME.snapshot}`.
    InputSnapshot(&'a str),
    /// `{env.NAME}`.
    Env(&'a str),
    /// `{locate.KEY}`, in `reproduce.run` commands.
    Locate(&'a str),
}

impl<'a> Placeholder<'a> {
    /// Parses the text between the braces.
    pub(crate) fn parse(name: &'a str) -> Result<Self, String> {
        if SIMPLE.contains(&name) {
            return Ok(Self::Simple(name));
        }
        if name == "input.snapshot" {
            return Ok(Self::SingleInputSnapshot);
        }
        if let Some(var) = name.strip_prefix("env.").filter(|v| !v.is_empty()) {
            return Ok(Self::Env(var));
        }
        if let Some(input) = name.strip_prefix("input.").filter(|v| !v.is_empty()) {
            return Ok(match input.strip_suffix(".snapshot") {
                Some(n) if !n.is_empty() => Self::InputSnapshot(n),
                _ => Self::Input(input),
            });
        }
        if let Some(key) = name.strip_prefix("locate.").filter(|key| !key.is_empty()) {
            return Ok(Self::Locate(key));
        }
        Err(format!(
            "unknown placeholder `{{{name}}}` (known: {}, input.snapshot, input.NAME, input.NAME.snapshot, env.NAME, locate.KEY)",
            SIMPLE.join(", ")
        ))
    }
}

/// Every placeholder in `template`, or a syntax error.
pub(crate) fn placeholders(template: &str) -> Result<Vec<Placeholder<'_>>, String> {
    let mut out = Vec::new();
    walk(template, |p| {
        out.push(p);
        Ok(String::new())
    })?;
    Ok(out)
}

/// Expands every placeholder in `template` with `lookup`.
pub(crate) fn expand(
    template: &str,
    lookup: impl FnMut(Placeholder<'_>) -> Result<String, String>,
) -> Result<String, String> {
    walk(template, lookup)
}

fn walk<'t>(
    template: &'t str,
    mut f: impl FnMut(Placeholder<'t>) -> Result<String, String>,
) -> Result<String, String> {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(pos) = rest.find(['{', '}']) {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        if let Some(after) = tail.strip_prefix("{{") {
            out.push('{');
            rest = after;
            continue;
        }
        if let Some(after) = tail.strip_prefix("}}") {
            out.push('}');
            rest = after;
            continue;
        }
        if tail.starts_with('}') {
            return Err(format!(
                "unmatched `}}` in `{template}` (use `}}}}` for a literal brace)"
            ));
        }
        let Some(end) = tail.find('}') else {
            return Err(format!("unterminated placeholder in `{template}`"));
        };
        out.push_str(&f(Placeholder::parse(&tail[1..end])?)?);
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(clippy::unnecessary_wraps)]
    fn lookup(p: Placeholder<'_>) -> Result<String, String> {
        Ok(match p {
            Placeholder::Simple(n) => format!("<{n}>"),
            Placeholder::SingleInputSnapshot => "<snap:single>".into(),
            Placeholder::Input(n) => format!("<in:{n}>"),
            Placeholder::InputSnapshot(n) => format!("<snap:{n}>"),
            Placeholder::Env(n) => format!("<env:{n}>"),
            Placeholder::Locate(n) => format!("<locate:{n}>"),
        })
    }

    #[test]
    fn expands_placeholders_and_escapes() {
        assert_eq!(expand("-o={output}", lookup).unwrap(), "-o=<output>");
        assert_eq!(expand("{input}", lookup).unwrap(), "<input>");
        assert_eq!(expand("{input.snapshot}", lookup).unwrap(), "<snap:single>");
        assert_eq!(expand("{input.raw}", lookup).unwrap(), "<in:raw>");
        assert_eq!(
            expand("{input.a.b.snapshot}", lookup).unwrap(),
            "<snap:a.b>"
        );
        assert_eq!(expand("{env.TOKEN}", lookup).unwrap(), "<env:TOKEN>");
        assert_eq!(expand("{locate.ver}", lookup).unwrap(), "<locate:ver>");
        assert_eq!(expand("{{x}} {id}", lookup).unwrap(), "{x} <id>");
        assert_eq!(expand("plain", lookup).unwrap(), "plain");
    }

    #[test]
    fn rejects_unknown_and_malformed() {
        for bad in [
            "{nope}",
            "{output",
            "a}b",
            "{input.}",
            "{env.}",
            "{locate.}",
            "{}",
        ] {
            assert!(expand(bad, lookup).is_err(), "{bad}");
        }
    }
}
