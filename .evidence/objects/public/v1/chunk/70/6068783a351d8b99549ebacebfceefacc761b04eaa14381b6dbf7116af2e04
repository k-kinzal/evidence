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
//! let report = project.update(&UpdateOptions::default())?; // due and stale knowledge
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
#![warn(missing_docs)]

mod add;
mod adoption;
mod derivation;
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
mod lineage;
mod pin;
mod plain;
mod project;
mod protection;
mod reliability;
mod remove;
mod replay;
mod reproduce;
mod snapshot;
/// Worktree runtime state for knowledge (runs, pins, adopted content).
pub mod state;
mod status;
mod storage_policy;
mod store;
mod subject_schema;
mod update;
mod validate;
mod workspace;

pub use add::{AddOptions, Scaffold};
pub use derivation::{Derivation, ItemReader, ItemReaders, Template};
pub use derived::{DerivedRecord, RecordTransaction, SelectedSpan, SnapshotRef};
pub use error::{Error, Result};
pub use extension::Extension;
pub use graph::{GraphEdge, GraphNode, GraphReport, GraphTable};
pub use history::{
    Difference, GcReport, LogEntry, PeerPolicy, Record, RecordKind, SyncIssue, SyncOptions,
    SyncReport, clone_peer, clone_peer_with_readers, initialize_bare, peer_config, serve_peer,
};
pub use inspection::{CitationView, ClaimSelection, Inspection, KnowledgeView, SubjectSnapshot};
pub use layout::{Layer, LoadedConfig};
pub use pin::{KnowledgePins, PinFailure, PinOptions, PinReport, PinnedClaim, PinnedVersion};
pub use project::{DirEntry, Object, Project, Pruned, StoreCheck};
pub use reliability::{UnreliableEntry, UnreliableGround};
pub use remove::Removed;
pub use reproduce::{KnowledgeReproduction, Reproducibility, ReproductionReport};
pub use state::{
    ByteRange, ConfidentialSnapshot, ContentRecord, FailedAttempt, InputVersion, Lineage,
    LineageLink, PendingSnapshot, PendingSource, PinRecord, PinnedContent, PinnedReference,
    PinnedTarget, PublicSnapshot, RunRecord, RunStatus, SnapshotStorage, State, SubjectObservation,
};
pub use status::{
    ClaimReason, ClaimState, ClaimStatus, CommandStatus, Currency, KnowledgeStatus, Notice, Reason,
    ReferenceStatus,
};
pub use update::{
    ContentChange, InputUsed, RunReason, RunReport, Skipped, UpdateOptions, UpdateReport,
};
pub use workspace::{DefinitionSource, Edge, Knowledge, Relation};

/// The examples in README.md are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
