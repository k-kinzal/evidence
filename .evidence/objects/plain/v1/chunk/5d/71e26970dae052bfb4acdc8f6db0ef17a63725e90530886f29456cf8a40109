//! Immutable record histories, object storage, and peer synchronization.
//!
//! A client supplies its record type through [`Record`]. The Ledger validates the
//! structural links, addresses records by their canonical bytes, and transfers the
//! objects named by the client. The client chooses what to record and which versions
//! to adopt.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod fs;
pub mod journal;
pub mod objects;
pub mod transport;

mod error;
mod ledger;
mod local;
mod record;
mod shared;

pub use error::{Error, Result};
pub use ledger::{History, Ledger};
pub use local::{create_key, prepare_key_directory, read_key};
pub use objects::ObjectId;
pub use record::{
    MAIN, MAX_RECORD, Record, RecordLinks, decode_record, encode_record, portable_path, valid_name,
};
pub use shared::{Domain, ObjectRoot, Part, SharedObjects, validate_tree as validate_shared_tree};

#[cfg(test)]
#[path = "tests/record.rs"]
mod test_record;

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
