//! Evidence: provenance, freshness, and reproduction for a body of knowledge built from files.
//!
//! The Core exposes evidence operations through [`Project`] and defines how
//! [`Extension`] implementations are called. Open a project once; then ask it ([`Project::statuses`],
//! [`Project::inspect`], [`Project::reproduce`], …) or change it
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
//! Evidence runs the commands declared in evidence files (`[commands.<name>]`)
//! and uses the object store and immutable ledger records to track versions and changes.
//!
//! The file formats themselves are in [`mod@format`].
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod add;
mod adoption;
mod attachments;
/// File-level records and peer synchronization.
pub mod distributed;
mod error;
mod exec;
mod extension;
mod fingerprint;
pub mod format;
mod graph;
#[cfg(test)]
mod graph_props;
mod inspection;
mod layout;
mod pin;
mod plain;
mod project;
mod protection;
mod remove;
mod replay;
mod replay_archive;
mod reproduce;
mod snapshot;
mod status;
mod storage_policy;
mod store;
mod subject_schema;
mod update;
mod validate;
mod workspace;

pub use add::{AddOptions, Template};
pub use attachments::{EvaluationRecord, RecordTransaction, SelectedSpan, SnapshotRef};
pub use error::{Error, Result};
pub use extension::Extension;
pub use graph::{GraphEdge, GraphNode, GraphReport, GraphTable};
pub use inspection::{CitationView, ClaimSelection, Inspection, PairView, Subject};
pub use layout::{Layer, LoadedConfig};
pub use pin::{PairPins, PinFailure, PinOptions, PinReport, PinnedClaim, PinnedVersion};
pub use project::{DirEntry, Object, Project, Pruned, StoreCheck};
pub use remove::Removed;
pub use reproduce::{PairReproduction, ReproductionOutcome, ReproductionReport};
pub use status::{
    ClaimHealth, ClaimReason, ClaimStatus, Health, Notice, PairStatus, ProductionStatus, Reason,
    ReferenceStatus,
};
pub use update::{
    ContentChange, InputUsed, RunReason, RunReport, Skipped, UpdateOptions, UpdateReport,
};
pub use workspace::{Edge, Pair, Relation};

/// The examples in README.md are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
