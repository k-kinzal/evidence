//! Fingerprints of claim and production definitions.
//!
//! A fingerprint is SHA-256 over a tag, a newline, and the definition as JSON with sorted
//! keys. The parsed definition includes every value, including notes. Parsing discards
//! whitespace and comments, and fingerprinting normalizes short and long references to
//! the same form. Generated claims and tool-managed state are excluded.

use evidence_ledger::objects::ObjectId;
use serde_json::{Value, json};

use crate::format::{Claim, EvidenceFile, Production, Reference};

const CLAIM_TAG: &str = "evidence-claim-v1";
const PRODUCTION_TAG: &str = "evidence-production-v1";

fn digest(tag: &str, value: &Value) -> ObjectId {
    // `serde_json::Map` keeps keys sorted, so the text is canonical.
    let mut bytes = tag.as_bytes().to_vec();
    bytes.push(b'\n');
    bytes.extend(value.to_string().as_bytes());
    ObjectId::of(&bytes)
}

fn reference(r: &Reference) -> Value {
    let mut detail = r.detail();
    detail.extensions.clear();
    serde_json::to_value(detail).unwrap_or(Value::Null)
}

/// Fingerprint of a claim's normalized definition.
pub(crate) fn claim(c: &Claim) -> ObjectId {
    let value = json!({
        "id": c.id,
        "select": serde_json::to_value(&c.select).unwrap_or(Value::Null),
        "evidence": c.evidence.iter().map(reference).collect::<Vec<_>>(),
        "note": c.note,
    });
    digest(CLAIM_TAG, &value)
}

/// Fingerprint of a production definition, excluding schedule/timeout knobs.
pub(crate) fn production(file: &EvidenceFile, p: &Production) -> ObjectId {
    let mut value = json!({
        "name": p.name,
        "writes": p.writes,
        "namespace": p.namespace,
        "run": p.run,
        "stdout": p.stdout,
        "stdin": p.stdin,
        "env": p.env,
        "cwd": p.cwd,
        "inputs": p.inputs.iter().map(reference).collect::<Vec<_>>(),
        "locator": serde_json::to_value(&p.locator).unwrap_or(Value::Null),
    });
    if let Value::Object(map) = &mut value {
        if p.acquisition {
            map.insert("acquisition".into(), Value::Bool(true));
        }
        if let Some(input) = &p.marker_input {
            map.insert("marker_input".into(), json!(input));
        }
        if !p.reconstruct.is_empty() {
            map.insert("reconstruct".into(), json!(p.reconstruct));
        }
        if let Some(format) = file.format {
            map.insert("format".into(), json!(format));
        }
        if let Some(storage) = &file.storage {
            if let Some(encryption) = storage.encryption {
                map.insert("storage_encryption".into(), Value::Bool(encryption));
            }
            if let Some(grant) = storage.grant {
                map.insert("storage_grant".into(), json!(grant));
            }
        }
        if p.writes_subject() {
            let verify = file.verify.as_ref().map(|v| {
                let mut normalized = v.clone();
                normalized.timeout = None;
                normalized
            });
            map.insert(
                "verify".into(),
                serde_json::to_value(&verify).unwrap_or(Value::Null),
            );
        }
    }
    digest(PRODUCTION_TAG, &value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> EvidenceFile {
        toml::from_str(text).unwrap()
    }

    #[test]
    fn claim_fingerprints_ignore_formatting_but_not_values() {
        let a = parse(
            "version = 1\nid = \"x\"\n[[claims]]\nid = \"c\"\nselect = { lines = \"1\" }\nevidence = [\"a\"]\n",
        );
        let b = parse(
            "version = 1\nid = \"x\"\n# a comment\n[[claims]]\nid   =   \"c\"\nselect = {lines=\"1\"}\nevidence = [{ ref = \"a\" }]\n",
        );
        assert_eq!(claim(&a.claims[0]), claim(&b.claims[0]));
        let noted = parse(
            "version = 1\nid = \"x\"\n[[claims]]\nid = \"c\"\nselect = { lines = \"1\" }\nevidence = [\"a\"]\nnote = \"n\"\n",
        );
        assert_ne!(claim(&a.claims[0]), claim(&noted.claims[0]));
    }

    #[test]
    fn production_fingerprints_ignore_interval_and_verify_timeout_but_track_grant_and_format() {
        let a = parse(
            "version = 1\nid = \"x\"\n[[productions]]\nname = \"p\"\nwrites = [\"subject\"]\nrun = [\"true\"]\n[verify]\nrun = [\"true\"]\ntimeout = \"10s\"\n",
        );
        let b = parse(
            "version = 1\nid = \"x\"\n[[productions]]\nname = \"p\"\nwrites = [\"subject\"]\nrun = [\"true\"]\ninterval = \"1h\"\n[verify]\nrun = [\"true\"]\ntimeout = \"60s\"\n",
        );
        assert_eq!(
            production(&a, &a.productions[0]),
            production(&b, &b.productions[0])
        );
        let c = parse(
            "version = 1\nid = \"x\"\nformat = \"json\"\n[[productions]]\nname = \"p\"\nwrites = [\"subject\"]\nrun = [\"true\"]\n",
        );
        assert_ne!(
            production(&a, &a.productions[0]),
            production(&c, &c.productions[0])
        );
        let d = parse(
            "version = 1\nid = \"x\"\n[storage]\ngrant = \"local_only\"\n[[productions]]\nname = \"p\"\nwrites = [\"subject\"]\nrun = [\"true\"]\n",
        );
        assert_ne!(
            production(&a, &a.productions[0]),
            production(&d, &d.productions[0])
        );
    }
}
