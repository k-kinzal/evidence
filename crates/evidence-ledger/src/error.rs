use std::path::PathBuf;

/// A failure to read, validate, exchange, or adopt ledger data.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// A local index operation failed.
    #[error("local state database: {0}")]
    Index(#[from] rusqlite::Error),
    /// I/O failed at a path.
    #[error("{path}: {source}")]
    Io {
        /// Path associated with the operation.
        path: PathBuf,
        /// Underlying I/O failure.
        #[source]
        source: std::io::Error,
    },
    /// Record, graph, or protocol data violated an invariant.
    #[error("{0}")]
    Invalid(String),
    /// The peer configuration is invalid.
    #[error("{0}")]
    Config(String),
    /// Another process holds the exclusive adoption lock.
    #[error("another writer holds {0}")]
    Locked(PathBuf),
    /// An object operation failed.
    #[error(transparent)]
    Object(#[from] crate::objects::Error),
}

impl Error {
    /// Attaches the failing path to an I/O error.
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}

/// Result of a ledger operation.
pub type Result<T> = std::result::Result<T, Error>;
