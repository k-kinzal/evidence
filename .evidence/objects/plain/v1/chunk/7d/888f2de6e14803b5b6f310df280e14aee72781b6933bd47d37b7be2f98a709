//! Evidence: provenance, freshness, and reproduction for a body of knowledge built from files.
//!
//! The Core exposes evidence operations through [`Project`] and defines how
//! [`Extension`] implementations are called. Open a project once; then ask it ([`Project::statuses`],
//! [`Project::inspect`], …) or change it
//! ([`Project::update`], [`Project::pin`], [`Project::add`],
//! [`Project::remove`]).
//!
//! ```no_run
//! # fn main() -> evidence::Result<()> {
//! use evidence::{Project, UpdateOptions};
//!
//! let mut project = Project::open(std::path::Path::new("."))?;
//! let report = project.update(&UpdateOptions::default())?; // due and stale pairs
//! for status in project.statuses() {
//!     println!("{} {}", status.health, status.id);
//! }
//! # let _ = report; Ok(()) }
//! ```
//!
//! Evidence runs the commands declared in evidence files (`[[productions]]`, `[verify]`)
//! and uses the object store and history files to track versions and changes.
//!
//! The file formats themselves are in [`format`].
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod add;
mod adoption;
mod attachments;
mod capture;
/// File-level records and peer synchronization.
pub mod distributed;
mod error;
mod exec;
mod extension;
mod fingerprint;
pub mod format;
#[cfg(test)]
mod graph_props;
mod history;
mod inspection;
mod layout;
mod membership;
mod output;
mod pin;
mod plain;
mod project;
mod protection;
mod remove;
mod replay;
mod replay_archive;
mod snapshot;
mod status;
mod storage_policy;
mod store;
mod subject_schema;
mod update;
mod validate;
mod workspace;

pub use add::{AddOptions, Template};
pub use attachments::{RecordTransaction, SnapshotRef};
pub use capture::{CapturedClaim, ClaimVersion, SelectedText};
pub use error::{Error, Result};
pub use extension::{Extension, ExtensionDirectory};
pub use history::{Event, PinEvent};
pub use inspection::{CitationView, ClaimSelection, Inspection, Subject};
pub use layout::{Layer, LoadedConfig};
pub use membership::{MemberAction, MemberChange};
pub use output::{JSON_VERSION, PairView};
pub use pin::{PairPins, PinFailure, PinOptions, PinReport, PinnedClaim, PinnedVersion};
pub use project::{DirEntry, Object, Project, Pruned, StoreCheck};
pub use remove::Removed;
pub use status::{
    ClaimHealth, ClaimReason, ClaimStatus, Health, Notice, PairStatus, ProductionStatus, Reason,
    ReferenceStatus,
};
pub use update::{
    ClaimChanges, ContentChange, InputUsed, RunReason, RunReport, SchemaIssue, Skipped,
    UpdateOptions, UpdateReport,
};
pub use workspace::{Edge, Membership, Pair, Relation};

/// The examples in README.md are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
