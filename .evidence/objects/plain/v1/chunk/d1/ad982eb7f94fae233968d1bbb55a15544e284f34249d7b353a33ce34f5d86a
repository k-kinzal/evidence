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
    /// Project-relative path associated with the record.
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

    /// Returns the structural fields used for graph validation and synchronization.
    fn links(&self) -> RecordLinks<'_>;

    /// Checks client-specific invariants before a record can enter the ledger.
    fn validate(&self) -> Result<()> {
        Ok(())
    }

    /// Names the shareable objects required to restore this record, if any.
    fn objects(&self) -> Vec<ObjectRoot> {
        Vec::new()
    }

    /// Additional project path that selects this record, if any.
    fn path_alias(&self) -> Option<&str> {
        None
    }
}

/// Validates a record and encodes the exact bytes used to calculate its identity.
pub fn encode_record(record: &impl Record) -> Result<Vec<u8>> {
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
    record.validate()?;
    let bytes = serde_json::to_vec(record).map_err(invalid_json)?;
    if bytes.len() > MAX_RECORD {
        return Err(Error::Invalid(
            "evidence record exceeds the size limit".into(),
        ));
    }
    Ok(bytes)
}

/// Checks a record's identity, canonical encoding, and structure before returning it.
pub fn decode_record<R: Record>(id: ObjectId, bytes: &[u8]) -> Result<R> {
    if bytes.len() > MAX_RECORD || ObjectId::of(bytes) != id {
        return Err(Error::Invalid(format!("invalid record hash {id}")));
    }
    let record: R = serde_json::from_slice(bytes).map_err(invalid_json)?;
    if encode_record(&record)? != bytes {
        return Err(Error::Invalid(format!("noncanonical record {id}")));
    }
    Ok(record)
}

pub(crate) fn invalid_json(error: serde_json::Error) -> Error {
    Error::io("distributed record", io::Error::from(error))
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

fn valid_record_id(id: &str) -> bool {
    !id.is_empty() && !id.chars().any(char::is_control)
}

/// Checks a portable relative path without traversal.
pub fn portable_path(path: &str) -> bool {
    !path.is_empty()
        && !path.contains(['\\', ':'])
        && !path.chars().any(char::is_control)
        && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
}
