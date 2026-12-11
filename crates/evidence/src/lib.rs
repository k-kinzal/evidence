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
//!     println!("{} {}", status.currency, status.id);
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
mod definition_rule;
mod derived;
mod error;
mod exec;
mod extension;
mod fingerprint;
pub mod format;
mod graph;
#[cfg(test)]
mod graph_props;
mod history;
mod inspection;
mod layout;
mod pin;
mod plain;
mod project;
mod protection;
mod remove;
mod replay;
mod reproduce;
mod snapshot;
/// Worktree runtime state for pairs (runs, pins, adopted content).
pub mod state;
mod status;
mod storage_policy;
mod store;
mod subject_schema;
mod update;
mod validate;
mod workspace;

pub use add::{AddOptions, Template};
pub use definition_rule::DefinitionDerivation;
pub use derived::{DerivedRecord, RecordTransaction, SelectedSpan, SnapshotRef};
pub use error::{Error, Result};
pub use extension::Extension;
pub use graph::{GraphEdge, GraphNode, GraphReport, GraphTable};
pub use history::{
    Difference, GcReport, LogEntry, PeerPolicy, Record, RecordKind, SyncIssue, SyncOptions,
    SyncReport, clone_peer, initialize_bare, peer_config, serve_peer,
};
pub use inspection::{CitationView, ClaimSelection, Inspection, PairView, SubjectSnapshot};
pub use layout::{Layer, LoadedConfig};
pub use pin::{PairPins, PinFailure, PinOptions, PinReport, PinnedClaim, PinnedVersion};
pub use project::{DirEntry, Object, Project, Pruned, StoreCheck};
pub use remove::Removed;
pub use reproduce::{PairReproduction, Reproducibility, ReproductionReport};
pub use state::{
    ConfidentialSnapshot, ContentRecord, FailedAttempt, InputVersion, PendingSnapshot,
    PendingSource, PinRecord, PinnedContent, PinnedReference, PinnedTarget, PublicSnapshot,
    RunRecord, RunStatus, SnapshotStorage, State, SubjectObservation,
};
pub use status::{
    ClaimReason, ClaimState, ClaimStatus, CommandStatus, Currency, Notice, PairStatus, Reason,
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
