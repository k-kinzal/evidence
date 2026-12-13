use std::collections::BTreeSet;
use std::io;

use serde::{Serialize, de::DeserializeOwned};

use crate::{Error, ObjectId, ObjectRoot, Result};

/// Maximum size of a canonical record, in bytes.
pub const MAX_RECORD: usize = 4 * 1024 * 1024;
/// Name and line identifier of the initial branch.
pub const MAIN: &str = "main";

/// Structural fields of a record used by the ledger.
#[derive(Debug, Clone, Copy)]
pub struct RecordLinks<'a> {
    /// Identifier whose history this record extends.
    pub id: &'a str,
    /// Display name of the branch.
    pub branch: &'a str,
    /// Immutable identifier of the branch.
    pub line: &'a str,
    /// Direct predecessors in this identifier's history.
    pub parents: &'a [ObjectId],
    /// Optional common ancestor of the parents.
    pub ancestor: Option<ObjectId>,
    /// Portable relative path associated with the record.
    pub path: &'a str,
    /// Other identifiers required by this record.
    pub dependencies: &'a BTreeSet<String>,
}

/// A client-defined record stored as canonical JSON.
///
/// Implementations must serialize deterministically, including any collection ordering.
/// The serialized representation is the identity and must remain stable across versions
/// that share a store or use the same protocol.
pub trait Record: Clone + Serialize + DeserializeOwned {
    /// Path components reserved by this client when exchanging directory objects.
    const RESERVED_NAMES: &'static [&'static str] = &[];

    /// Projects unlocked process-local payloads back to their stored representation.
    fn wire(&self) -> std::borrow::Cow<'_, Self> {
        std::borrow::Cow::Borrowed(self)
    }

    /// Returns the structural fields used for graph validation and synchronization.
    fn links(&self) -> RecordLinks<'_>;

    /// Checks the supported wire version and public metadata without parsing a client payload.
    fn validate_wire(&self) -> Result<()> {
        Ok(())
    }

    /// Checks client-specific invariants before a record can enter the ledger.
    fn validate(&self) -> Result<()> {
        Ok(())
    }

    /// Names the shareable objects required to restore this record, if any.
    fn objects(&self) -> Vec<ObjectRoot> {
        Vec::new()
    }

    /// Additional portable path alias that selects this record, if any.
    fn path_alias(&self) -> Option<&str> {
        None
    }
}

/// Validates a record and encodes the exact bytes used to calculate its identity.
pub fn encode_record(record: &impl Record) -> Result<Vec<u8>> {
    let record = record.wire();
    record.validate()?;
    canonical_bytes(record.as_ref())
}

/// Encodes a stored record for relay, checking only the versioned wire format and links.
pub fn transfer_bytes(record: &impl Record) -> Result<Vec<u8>> {
    canonical_bytes(record.wire().as_ref())
}

fn canonical_bytes(record: &impl Record) -> Result<Vec<u8>> {
    record.validate_wire()?;
    let links = record.links();
    if !valid_record_id(links.id)
        || !valid_name(links.branch)
        || (links.line == MAIN) != (links.branch == MAIN)
        || (links.line != MAIN && links.line.parse::<ObjectId>().is_err())
        || !portable_path(links.path)
        || links.parents.windows(2).any(|p| p[0] >= p[1])
        || links
            .dependencies
            .iter()
            .any(|id| !valid_record_id(id) || id == links.id)
    {
        return Err(Error::Invalid(format!(
            "invalid version record for `{}`",
            links.id
        )));
    }
    let value = serde_json::to_value(record).map_err(invalid_json)?;
    let bytes = canonical_json(&value)?;
    if bytes.len() > MAX_RECORD {
        return Err(Error::Invalid("record exceeds the size limit".into()));
    }
    Ok(bytes)
}

/// Serializes a JSON value using RFC 8785 (JCS) canonical encoding and enforces the
/// interoperable integer range `-(2^53 - 1) ..= (2^53 - 1)`.
pub fn canonical_json(value: &serde_json::Value) -> Result<Vec<u8>> {
    fn interoperable(value: &serde_json::Value) -> bool {
        const MAX_SAFE: u64 = (1 << 53) - 1;
        match value {
            serde_json::Value::Object(map) => map.values().all(interoperable),
            serde_json::Value::Array(values) => values.iter().all(interoperable),
            serde_json::Value::Number(n) if n.is_u64() => n.as_u64().is_some_and(|v| v <= MAX_SAFE),
            serde_json::Value::Number(n) if n.is_i64() => {
                n.as_i64().is_some_and(|v| v.unsigned_abs() <= MAX_SAFE)
            }
            _ => true,
        }
    }
    if !interoperable(value) {
        return Err(Error::Invalid(
            "record integer exceeds the interoperable JSON range".into(),
        ));
    }
    serde_json_canonicalizer::to_vec(value).map_err(invalid_json)
}

/// Checks a record's identity, canonical encoding, and structure before returning it.
pub fn decode_record<R: Record>(id: ObjectId, bytes: &[u8]) -> Result<R> {
    if bytes.len() > MAX_RECORD || ObjectId::of(bytes) != id {
        return Err(Error::Invalid(format!("invalid record hash {id}")));
    }
    let record: R = serde_json::from_slice(bytes).map_err(invalid_json)?;
    if canonical_bytes(&record)? != bytes {
        return Err(Error::Invalid(format!("noncanonical record {id}")));
    }
    Ok(record)
}

pub(crate) fn invalid_json(error: serde_json::Error) -> Error {
    Error::io("distributed record", io::Error::from(error))
}

/// Issues a fresh opaque identifier for a new record history stream (`<prefix><32 hex>`).
pub fn issue_id(prefix: &str) -> Result<String> {
    issue_id_with(prefix, &mut crate::entropy::OsEntropy)
}

/// Issues a fresh opaque identifier with a custom prefix using an injected [`crate::Entropy`] source.
pub fn issue_id_with(prefix: &str, entropy: &mut dyn crate::Entropy) -> Result<String> {
    let mut bytes = [0u8; 16];
    entropy.fill(&mut bytes)?;
    let id = format!("{prefix}{}", hex::encode(bytes));
    if !valid_record_id(&id) {
        return Err(Error::Invalid("invalid issued identifier prefix".into()));
    }
    Ok(id)
}

/// Checks an identifier's ASCII spelling.
fn valid_identifier(id: &str) -> bool {
    let mut chars = id.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && chars
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
}

/// Checks a branch or receipt name.
pub fn valid_name(name: &str) -> bool {
    valid_identifier(name) && name.len() <= 128
}

pub(crate) fn valid_record_id(id: &str) -> bool {
    !id.is_empty() && !id.chars().any(char::is_control)
}

/// Checks a portable relative path without traversal.
pub fn portable_path(path: &str) -> bool {
    !path.is_empty()
        && !path.contains(['\\', ':'])
        && !path.chars().any(char::is_control)
        && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

#[cfg(test)]
mod canonical_tests {
    use super::canonical_json;

    #[test]
    fn issued_ids_are_opaque_unique_and_valid() {
        let a = super::issue_id("id_").unwrap();
        let b = super::issue_id("id_").unwrap();
        assert_ne!(a, b);
        assert!(a.starts_with("id_"));
        assert_eq!(a.len(), 35);
        assert!(super::valid_name(&a));
        assert!(super::valid_record_id(&a));
    }

    #[test]
    fn utf16_key_order_and_interoperable_numbers() {
        let value = serde_json::json!({"\u{e000}": -0.0, "\u{10000}": 4.5});
        assert_eq!(
            canonical_json(&value).ok().as_deref(),
            Some("{\"\u{10000}\":4.5,\"\u{e000}\":0}".as_bytes())
        );
        assert!(canonical_json(&serde_json::json!({"n": [9_007_199_254_740_993_u64]})).is_err());
    }
}
