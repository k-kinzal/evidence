//! The file formats: declarative evidence files (`<subject>.evid`) and configuration files.
//!
//! [`EvidenceFile`] is the pure declarative specification written in a `.evid` file.
//! [`parse`] validates syntax, structure, and file-local rules and reports [`Diagnostic`]s.
//! Runtime worktree state lives separately in [`crate::state`].

mod config;
mod diagnostic;
pub(crate) mod document;
mod evid;
pub(crate) mod lineage;
pub(crate) mod schema;
pub(crate) mod template;

pub use config::{
    BranchConfig, Config, DiscoveryConfig, ExecutionConfig, GcConfig, RemoteConfig, StoreConfig,
    UserConfig,
};
pub use diagnostic::{Diagnostic, Severity};
pub use document::{Parsed, evid_path, parse, render, subject_path, valid_id};
pub(crate) use evid::ExecSpec;
pub use evid::{
    Command, Definition, EVID_SCHEMA_URL, Each, Evidence, EvidenceEntry, EvidenceFile, EvidenceSet,
    Format, FromRefs, GraphQuery, Ground, Interval, KnowledgeOrigin, LocatorValue, MetaData,
    RefVersion, Reference, RefreshPolicy, ReproduceCommand, SubjectSchema, TemplateDocument,
    VerifyCommand, VisibilityPolicy,
};
pub use evidence_ledger::objects::ObjectId;
pub use schema::{SnapshotIdSchema, TimestampSchema, config_schema, evid_schema, lineage_schema};
pub use span_select::{LineRange, Selector, Span};

/// Namespaced values in configuration files, interpreted by their owning extensions.
pub type ExtensionData = std::collections::BTreeMap<String, serde_json::Value>;
