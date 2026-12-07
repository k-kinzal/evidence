//! The file formats: evidence files (`<subject>.evid`) and configuration files.
//!
//! An [`EvidenceFile`] contains a declarative evidence specification and separately loaded
//! [`State`]. [`parse`] validates syntax, structure, and file-local rules and reports
//! [`Diagnostic`]s.

mod config;
mod diagnostic;
pub(crate) mod document;
mod evid;
mod schema;
mod state;
pub(crate) mod template;

pub use config::{
    BranchConfig, Config, DiscoveryConfig, ExecutionConfig, GcConfig, RemoteConfig, StoreConfig,
    UserConfig,
};
pub use diagnostic::{Diagnostic, Severity};
pub use document::{Parsed, evid_path, parse, render, subject_path};
pub(crate) use evid::ExecSpec;
pub use evid::{
    Command, ContentMode, EVID_SCHEMA_URL, EvidenceEntry, EvidenceFile, EvidenceSet, Format,
    FromRefs, GraphQuery, Ground, Interval, LocatorValue, MetaData, RefVersion, Reference,
    RefreshPolicy, ReproduceCommand, SubjectSchema, VerifyCommand, VisibilityPolicy,
};
pub use evidence_ledger::objects::ObjectId;
pub use schema::{config_schema, evid_schema};
pub use span_select::{LineRange, Selector};
pub use state::{
    ContentRecord, FailedAttempt, InputVersion, PendingSnapshot, PinRecord, PinnedContent,
    PinnedReference, PinnedTarget, PlainSnapshot, ReplayState, RunRecord, RunStatus,
    SnapshotIdSchema, SnapshotStorage, State, SubjectObservation, TimestampSchema,
};

/// Namespaced values in configuration files, interpreted by their owning extensions.
pub type ExtensionData = std::collections::BTreeMap<String, serde_json::Value>;
