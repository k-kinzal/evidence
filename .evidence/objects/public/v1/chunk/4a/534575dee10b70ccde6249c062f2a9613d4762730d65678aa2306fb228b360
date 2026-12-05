use std::path::PathBuf;

/// Errors of [`crate::Project`] operations.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// No `.evidence` directory was found.
    #[error(
        "not inside an evidence project (no `.evidence` directory in {0} or its parents); run `evidence init`"
    )]
    NoProject(PathBuf),
    /// The project already exists.
    #[error("{0} is already an evidence project")]
    AlreadyInitialized(PathBuf),
    /// I/O failure.
    #[error("{path}: {source}")]
    Io {
        /// Path.
        path: PathBuf,
        /// Cause.
        #[source]
        source: std::io::Error,
    },
    /// Configuration could not be loaded.
    #[error("configuration: {0}")]
    Config(String),
    /// Object store failure.
    #[error(transparent)]
    Store(#[from] evidence_ledger::objects::Error),
    /// Writing an evidence file failed.
    #[error(transparent)]
    Write(#[from] crate::format::document::WriteError),
    /// The selected file does not contain text.
    #[error("{0}")]
    NonTextSubject(String),
    /// A target matched nothing.
    #[error("no evidence matches `{0}`")]
    NotFound(String),
    /// The dependency graph has a cycle.
    #[error("dependency cycle: {}", .0.join(" -> "))]
    Cycle(Vec<String>),
    /// Another `evidence` process holds the project lock.
    #[error("another `evidence` process is modifying this project (lock: {0})")]
    Locked(PathBuf),
    /// The request is invalid.
    #[error("{0}")]
    Invalid(String),
    /// The command line is wrong (conflicting or missing options).
    #[error("{0}")]
    Usage(String),
    /// A file changed while it was being updated; nothing was recorded.
    #[error("{0}")]
    Conflict(String),
}

impl Error {
    /// Whether reading an identified object failed because its bytes are absent.
    pub fn missing_object(&self) -> bool {
        matches!(
            self,
            Self::Store(evidence_ledger::objects::Error::NotFound(_))
        )
    }

    /// Whether stored bytes failed their content-address check.
    pub fn digest_mismatch(&self) -> bool {
        matches!(
            self,
            Self::Store(evidence_ledger::objects::Error::DigestMismatch(_))
        )
    }

    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}

impl From<evidence_ledger::Error> for Error {
    fn from(error: evidence_ledger::Error) -> Self {
        match error {
            evidence_ledger::Error::Io { path, source } => Self::Io { path, source },
            evidence_ledger::Error::Invalid(message) => Self::Invalid(message),
            evidence_ledger::Error::Config(message) => Self::Config(message),
            evidence_ledger::Error::Locked(path) => Self::Locked(path),
            evidence_ledger::Error::Object(error) => Self::Store(error),
            other => Self::Invalid(other.to_string()),
        }
    }
}

/// Result alias.
pub type Result<T, E = Error> = std::result::Result<T, E>;
