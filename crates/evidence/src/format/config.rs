//! Configuration file types (`config.toml`).

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::format::evid::Interval;

/// Effective configuration (all layers merged).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(
    title = "Evidence configuration",
    description = "Configuration of the `evidence` command (global, project, or project-local layer)."
)]
pub struct Config {
    /// Identity recorded in reviews.
    #[serde(default)]
    pub user: UserConfig,
    /// How runs are executed.
    #[serde(default)]
    pub execution: ExecutionConfig,
    /// Snapshot object store.
    #[serde(default)]
    pub store: StoreConfig,
    /// Discovery of evidence files.
    #[serde(default)]
    pub discovery: DiscoveryConfig,
    /// Opaque configuration keyed by its owning extension.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: crate::format::ExtensionData,
    #[serde(default, rename = "coverage", skip_serializing_if = "Option::is_none")]
    legacy_coverage: Option<serde_json::Value>,
    #[serde(default, rename = "daemon", skip_serializing_if = "Option::is_none")]
    legacy_daemon: Option<serde_json::Value>,
    /// Named peers for P2P synchronization.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub remote: BTreeMap<String, RemoteConfig>,
    /// Optional upstream for each branch.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub branch: BTreeMap<String, BranchConfig>,
    /// Object maintenance settings.
    #[serde(default, skip_serializing_if = "GcConfig::is_default")]
    pub gc: GcConfig,
}

/// `[user]`
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UserConfig {
    /// Name recorded on authored versions and pins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// `[execution]`
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExecutionConfig {
    /// Maximum number of pairs updated in parallel. Defaults to the number of CPUs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jobs: Option<usize>,
    /// Default timeout of a single command (e.g. `10m`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout: Option<Interval>,
}

/// `[store]`
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StoreConfig {
    /// Object store directory. Relative paths are resolved against the project root.
    /// Defaults to `.evidence/objects`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Encrypt newly written snapshots and managed metadata. Defaults to `true`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encryption: Option<bool>,
}

impl StoreConfig {
    /// Whether new objects and metadata are encrypted.
    pub fn encryption_enabled(&self) -> bool {
        self.encryption.unwrap_or(true)
    }
}

/// `[discovery]`
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryConfig {
    /// Additional gitignore-style patterns of paths to skip when looking for evidence files.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ignore: Vec<String>,
}

/// A peer configured under `[remote.NAME]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RemoteConfig {
    /// A project-relative path, absolute path, or `tcp://HOST[:PORT]`.
    pub url: String,
}

/// Upstream policy under `[branch.NAME]`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BranchConfig {
    /// Only adopt remote records observed through this named peer.
    pub remote: Option<String>,
}

/// Local maintenance policy.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct GcConfig {
    /// Verify and collect eligible objects periodically after updates.
    pub auto: bool,
}

impl GcConfig {
    fn is_default(&self) -> bool {
        self == &Self::default()
    }
}
