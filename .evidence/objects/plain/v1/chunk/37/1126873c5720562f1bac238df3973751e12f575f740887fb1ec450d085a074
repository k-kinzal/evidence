//! Serve an Evidence peer as a Core extension.

use std::path::Path;

use std::collections::BTreeMap;

use evidence::{Error, Extension, Result, distributed};

/// Serve the records of a worktree or bare peer over TCP.
/// The request is a listen address, and the call serves in the foreground.
#[derive(Debug, Default)]
pub struct Daemon;

impl Extension for Daemon {
    type Request = String;
    type Response = ();
    type Error = Error;

    fn call(&self, directory: &Path, listen: String) -> Result<()> {
        let directory = std::fs::canonicalize(directory).map_err(|source| Error::Io {
            path: directory.to_owned(),
            source,
        })?;
        let (ledger, config) = distributed::peer(&directory)?;
        let config: DaemonConfig = config
            .get("extensions.daemon")
            .or_else(|| config.get("daemon"))
            .map(serde_json::from_value)
            .transpose()
            .map_err(|error| Error::Config(format!("daemon: {error}")))?
            .unwrap_or_default();
        let policy = evidence_ledger::transport::Policy::new(
            config.receive,
            config.write,
            config.push_bytes,
            config.peer_bytes,
        )?;
        Ok(evidence_ledger::transport::serve(ledger, &listen, policy)?)
    }
}

/// TCP write policy. The listener is read-only by default.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
struct DaemonConfig {
    /// Enable incoming pushes for the addresses in `write`.
    pub receive: bool,
    /// Per-branch IP addresses or CIDRs. `*` is the fallback.
    pub write: BTreeMap<String, Vec<String>>,
    /// Maximum bytes accepted per push (default: 256 MiB).
    pub push_bytes: Option<u64>,
    /// Maximum cumulative bytes accepted from one IP address (default: 4 GiB).
    pub peer_bytes: Option<u64>,
}
