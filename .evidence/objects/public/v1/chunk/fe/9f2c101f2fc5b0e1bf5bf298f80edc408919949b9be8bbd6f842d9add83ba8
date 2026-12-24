//! Fingerprints of manual evidence entries and command definitions.
//!
//! A fingerprint is SHA-256 over a tag, a newline, and the normalized definition as JSON
//! with sorted keys. Whitespace, comments, and shorthand vs. object reference forms
//! normalize identically. Schedule/timeout knobs and opaque `[meta]` are excluded.

use std::path::Path;

use evidence_ledger::objects::ObjectId;
use serde_json::{Value, json};

use crate::format::{Command, EvidenceEntry, EvidenceFile, FromRefs, Ground, Reference};
use crate::subject_schema;
use crate::workspace::Knowledge;

const DEFINITION_TAG: &str = "evidence-definition-v1";
const EVIDENCE_TAG: &str = "evidence-entry-v2";
const COMMAND_TAG: &str = "evidence-command-v2";

fn digest(tag: &str, value: &Value) -> ObjectId {
    // `serde_json::Map` keeps keys sorted, so the text is canonical.
    let mut bytes = tag.as_bytes().to_vec();
    bytes.push(b'\n');
    bytes.extend(value.to_string().as_bytes());
    ObjectId::of(&bytes)
}

fn reference(r: &Reference) -> Value {
    json!({
        "target": r.target,
        "path": r.path,
        "revision": r.revision.map(|id| id.to_string()),
        "at": r.at.as_ref().map(ToString::to_string),
    })
}

fn grounds(from: &FromRefs) -> Value {
    match from {
        FromRefs::Empty => json!([]),
        FromRefs::One(r) => json!([reference(r)]),
        FromRefs::List(list) => list
            .iter()
            .map(|ground| match ground {
                Ground::Reference(r) => reference(r),
                Ground::Query(q) => json!(q),
            })
            .collect(),
        FromRefs::Named(named) => named
            .iter()
            .map(|(alias, r)| (alias.clone(), reference(r)))
            .collect(),
    }
}

/// Fingerprint of an evidence file's normalized declaration (excluding `[meta]` and state).
pub(crate) fn evidence_file(file: &EvidenceFile) -> ObjectId {
    let entries: Vec<Value> = file
        .evidence
        .iter()
        .map(|entry| {
            let value = json!({
                "id": entry.id,
                "at": entry.at.as_ref().map(ToString::to_string),
                "from": grounds(&entry.from),
                "by": entry.by,
                "note": entry.note,
            });
            with_mark(value, entry)
        })
        .collect();
    let value = json!({
        "$schema": file.schema_url,
        "id": file.id,
        "subject": file.subject,
        "format": file.format,
        "schema": file.schema,
        "visibility": file.visibility,
        "evidence": entries,
        "commands": file.commands,
    });
    digest(DEFINITION_TAG, &value)
}

/// Fingerprint of a claim's normalized definition.
pub(crate) fn claim(entry: &EvidenceEntry) -> ObjectId {
    let value = json!({
        "id": entry.id,
        "at": entry.at.as_ref().map(ToString::to_string),
        "from": grounds(&entry.from),
        "note": entry.note,
    });
    digest(EVIDENCE_TAG, &with_mark(value, entry))
}

/// Adds `unreliable` only when declared, so entries without it keep the fingerprints that
/// existing pins and reports recorded.
fn with_mark(mut value: Value, entry: &EvidenceEntry) -> Value {
    if let (Value::Object(map), Some(reason)) = (&mut value, &entry.unreliable) {
        map.insert("unreliable".into(), json!(reason));
    }
    value
}

/// Fingerprint of a command definition, excluding schedule/timeout knobs and the entry's
/// `unreliable` mark, which does not change what the command yields.
pub(crate) fn command(
    knowledge: &Knowledge,
    entry: &EvidenceEntry,
    name: &str,
    cmd: &Command,
    project_root: &Path,
) -> ObjectId {
    command_with_schema(
        knowledge,
        entry,
        name,
        cmd,
        &subject_schema::command_signature(knowledge, project_root),
    )
}

/// Use the validator's own signature when recording a prepared execution.
pub(crate) fn command_with_schema(
    knowledge: &Knowledge,
    entry: &EvidenceEntry,
    name: &str,
    cmd: &Command,
    schema: &Value,
) -> ObjectId {
    let inputs: Vec<Value> = entry
        .from
        .entries()
        .into_iter()
        .map(|(alias, r)| {
            json!({
                "alias": alias,
                "ref": reference(r),
            })
        })
        .collect();
    let verify = cmd.verify.as_ref().map(|v| {
        json!({
            "run": v.run,
            "stdin": v.stdin,
            "env": v.env,
            "cwd": v.cwd,
        })
    });
    let reproduce = cmd.reproduce.as_ref().map(|r| {
        json!({
            "locate": r.locate,
            "run": r.run,
            "stdout": r.stdout,
            "stdin": r.stdin,
            "env": r.env,
            "cwd": r.cwd,
        })
    });
    let mut value = json!({
        "name": name,
        "run": cmd.run,
        "stdout": cmd.stdout,
        "stdin": cmd.stdin,
        "env": cmd.env,
        "cwd": cmd.cwd,
        "inputs": inputs,
        "verify": verify,
        "reproduce": reproduce,
        "schema": schema,
    });
    if let Value::Object(map) = &mut value {
        if let Some(format) = knowledge.definition.format {
            map.insert("format".into(), json!(format));
        }
        if let Some(visibility) = knowledge.definition.visibility {
            map.insert("visibility".into(), json!(visibility));
        }
    }
    digest(COMMAND_TAG, &value)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::format::{EVID_SCHEMA_URL, EvidenceFile};

    fn parse(text: &str) -> EvidenceFile {
        toml::from_str(&format!("\"$schema\" = \"{EVID_SCHEMA_URL}\"\n{text}")).unwrap()
    }

    fn dummy_knowledge(file: EvidenceFile) -> Knowledge {
        Knowledge {
            id: "x".into(),
            source: crate::DefinitionSource::File,
            evid_path: PathBuf::from("/tmp/x.txt.evid"),
            subject_path: PathBuf::from("/tmp/x.txt"),
            evid_rel: "x.txt.evid".into(),
            subject_rel: "x.txt".into(),
            definition: file,
            state: None,
            outside_project: false,
            edges: Vec::new(),
            resolved_targets: std::collections::BTreeMap::new(),
        }
    }

    #[test]
    fn claim_fingerprints_normalize_shorthand_and_object_refs() {
        let a = parse("[[evidence]]\nid = \"c\"\nat = \"lines:1\"\nfrom = [\"a\"]\n");
        let b = parse(
            "# comment\n[[evidence]]\nid = \"c\"\nat = { lines = \"1\" }\nfrom = [{ ref = \"a\" }]\n",
        );
        assert_eq!(
            claim(&a.evidence.as_slice()[0]),
            claim(&b.evidence.as_slice()[0])
        );
        let noted =
            parse("[[evidence]]\nid = \"c\"\nat = \"lines:1\"\nfrom = [\"a\"]\nnote = \"n\"\n");
        assert_ne!(
            claim(&a.evidence.as_slice()[0]),
            claim(&noted.evidence.as_slice()[0])
        );
    }

    #[test]
    fn command_fingerprints_ignore_refresh_and_timeouts_but_track_visibility_and_format() {
        let a = dummy_knowledge(parse(
            "[evidence]\nby = \"p\"\n[commands.p]\nrun = [\"true\"]\ntimeout = \"5s\"\n[commands.p.verify]\nrun = [\"true\"]\ntimeout = \"10s\"\n",
        ));
        let b = dummy_knowledge(parse(
            "[evidence]\nby = \"p\"\n[commands.p]\nrun = [\"true\"]\ntimeout = \"30s\"\n[commands.p.verify]\nrun = [\"true\"]\ntimeout = \"60s\"\n[commands.p.refresh]\ninterval = \"1h\"\n",
        ));
        let (_, name_a, cmd_a) = a.definition.subject_producer().unwrap();
        let (_, name_b, cmd_b) = b.definition.subject_producer().unwrap();
        assert_eq!(
            command(
                &a,
                &a.definition.evidence.as_slice()[0],
                name_a,
                cmd_a.unwrap(),
                Path::new("/tmp")
            ),
            command(
                &b,
                &b.definition.evidence.as_slice()[0],
                name_b,
                cmd_b.unwrap(),
                Path::new("/tmp")
            ),
        );

        let c = dummy_knowledge(parse(
            "format = \"json\"\n[evidence]\nby = \"p\"\n[commands.p]\nrun = [\"true\"]\n",
        ));
        let (_, name_c, cmd_c) = c.definition.subject_producer().unwrap();
        assert_ne!(
            command(
                &a,
                &a.definition.evidence.as_slice()[0],
                name_a,
                cmd_a.unwrap(),
                Path::new("/tmp")
            ),
            command(
                &c,
                &c.definition.evidence.as_slice()[0],
                name_c,
                cmd_c.unwrap(),
                Path::new("/tmp")
            ),
        );

        let d = dummy_knowledge(parse(
            "visibility = \"local\"\n[evidence]\nby = \"p\"\n[commands.p]\nrun = [\"true\"]\n",
        ));
        let (_, name_d, cmd_d) = d.definition.subject_producer().unwrap();
        assert_ne!(
            command(
                &a,
                &a.definition.evidence.as_slice()[0],
                name_a,
                cmd_a.unwrap(),
                Path::new("/tmp")
            ),
            command(
                &d,
                &d.definition.evidence.as_slice()[0],
                name_d,
                cmd_d.unwrap(),
                Path::new("/tmp")
            ),
        );
    }

    #[test]
    fn evidence_file_fingerprints_ignore_meta_and_normalize_forms() {
        let a = parse(
            "id = \"doc\"\n[evidence]\nid = \"c\"\nat = \"lines:1\"\nfrom = \"a#lines:2\"\n[meta]\ntitle = \"One\"\n",
        );
        let b = parse(
            "# comment\nid = \"doc\"\n[[evidence]]\nid = \"c\"\nat = { lines = 1 }\nfrom = [{ ref = \"a\", at = { lines = \"2\" } }]\n[meta]\ntitle = \"Two\"\n[meta.assess]\ncoverage = false\n",
        );
        assert_eq!(evidence_file(&a), evidence_file(&b));

        let c = parse(
            "id = \"doc\"\nvisibility = \"public\"\n[evidence]\nid = \"c\"\nat = \"lines:1\"\nfrom = \"a#lines:2\"\n",
        );
        assert_ne!(evidence_file(&a), evidence_file(&c));
    }
}
