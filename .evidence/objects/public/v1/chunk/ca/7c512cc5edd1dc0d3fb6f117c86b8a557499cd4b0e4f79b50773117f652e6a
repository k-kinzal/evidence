//! Immutable record histories, content-addressed storage, confidentiality, and peer synchronization.
//!
//! A client supplies its record type through [`Record`]. The Ledger validates structural links,
//! addresses records by their canonical bytes, enforces confidentiality propagation and key
//! isolation, and synchronizes records and objects over replaceable [`FactStorage`] and
//! [`transport::PeerTransport`] ports without interpreting client record semantics.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod confidentiality;
pub mod fs;
mod heads;
pub mod index;
pub mod journal;
pub mod objects;
pub mod storage;
pub mod transport;

mod error;
mod ledger;
mod local;
mod record;
mod shared;

pub use error::{Error, Result};
pub use ledger::{BranchManifest, History, Ledger};
pub use local::{create_key, prepare_key_directory, read_key};
pub use objects::ObjectId;
pub use record::{
    MAIN, MAX_RECORD, Record, RecordLinks, decode_record, encode_record, issue_id, portable_path,
    transfer_bytes, valid_name,
};
pub use shared::{
    ObjectRoot, Part, SharedObjects, SharedVerifyReport, Visibility,
    validate_tree as validate_shared_tree,
};
pub use storage::{FactStorage, FsFactStorage, MemoryFactStorage};

#[cfg(test)]
#[path = "tests/record.rs"]
mod test_record;

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
