//! Serve an Evidence peer as a Core extension.

use std::collections::BTreeMap;
use std::path::Path;

use evidence::{Error, Extension, Result, distributed};

/// Serve the records of a worktree or bare peer over TCP or mTLS.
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
        let loaded = distributed::peer_config(&directory)?;
        let config: DaemonConfig = loaded
            .get("extensions.daemon")
            .map(serde_json::from_value)
            .transpose()
            .map_err(|error| Error::Config(format!("daemon: {error}")))?
            .unwrap_or_default();
        let policy = distributed::PeerPolicy {
            receive: config.receive,
            read_allow: config.read,
            write_allow: config.write,
            push_bytes: config.push_bytes,
            peer_bytes: config.peer_bytes,
        };
        distributed::serve_peer(&directory, &listen, policy)
    }
}

/// Peer access policy. The listener is read-only by default.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
struct DaemonConfig {
    /// Enable incoming pushes for the principals in `write`.
    pub receive: bool,
    /// Optional read allow-list (`sha256:...` cert fingerprints, `loopback`, or IP/CIDR).
    pub read: Vec<String>,
    /// Per-branch principal allow-lists. `*` is the fallback.
    pub write: BTreeMap<String, Vec<String>>,
    /// Maximum bytes accepted per push (default: 256 MiB).
    pub push_bytes: Option<u64>,
    /// Maximum cumulative bytes accepted from one peer principal (default: 4 GiB).
    pub peer_bytes: Option<u64>,
}
