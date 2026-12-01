//! The file formats: evidence files (`<subject>.evid`) and configuration files.
//!
//! An [`EvidenceFile`] contains a human/AI-written *definition* and separately loaded [`State`].
//! [`parse`] checks a file against the published
//! JSON Schema ([`evid_schema`]) and the semantic rules (ids, placeholders, namespaces, …) and
//! reports [`Diagnostic`]s instead of failing on the first problem.

mod config;
mod diagnostic;
pub(crate) mod document;
mod evid;
mod member;
mod schema;
mod state;
pub(crate) mod template;

pub use config::{
    BranchConfig, Config, DiscoveryConfig, ExecutionConfig, GcConfig, RemoteConfig, StoreConfig,
    UserConfig,
};
pub use diagnostic::{Diagnostic, Severity};
pub use document::{Parsed, evid_path, parse, render, subject_path};
pub use evid::{
    Action, Claim, ClaimSource, ColumnType, ContentMode, EvidenceFile, Format, Grant, Interval,
    LocatorValue, Output, Primary, Production, RefVersion, Reference, ReferenceDetail,
    SchemaSource, SchemaSpec, StoragePolicy,
};
pub use evidence_ledger::objects::ObjectId;
pub(crate) use member::{Entry, List, compose_file, entries};
pub use member::{MemberFile, Members, OnRemoved};
pub use schema::{config_schema, evid_schema};
pub use span_select::{LineRange, Selector};
pub use state::{
    ContentRecord, FailedAttempt, InputVersion, MemberState, PendingSnapshot, PinRecord,
    PinnedContent, PinnedReference, PlainSnapshot, ReplayState, RunRecord, RunStatus,
    SnapshotStorage, State, SubjectObservation,
};

/// Namespaced values carried by Core and interpreted by their owning extensions.
pub type ExtensionData = std::collections::BTreeMap<String, serde_json::Value>;
