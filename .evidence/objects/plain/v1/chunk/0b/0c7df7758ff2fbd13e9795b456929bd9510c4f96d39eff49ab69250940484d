use std::fmt::Display;
use std::path::Path;

/// An independently implemented operation registered with an Evidence client.
///
/// Requests and responses are Rust types defined by the implementation. The directory is
/// the caller's starting point for project discovery. Use [`crate::Project`] for operations
/// on evidence records so Core's adoption and confidentiality rules apply.
pub trait Extension: Send + Sync + 'static {
    /// Input accepted by this extension.
    type Request;
    /// Output returned on success.
    type Response;
    /// Failure reported by the implementation.
    type Error: Display;

    /// Run one request in the caller's directory context.
    fn call(&self, directory: &Path, request: Self::Request)
    -> Result<Self::Response, Self::Error>;
}

/// Project-local paths owned by a registered extension. Ledger records and
/// snapshots are accessed through `Project` and its record transactions.
#[derive(Debug, Clone, Copy)]
pub struct ExtensionDirectory(&'static str);

impl ExtensionDirectory {
    /// Declares the extension's directory component. Extension crates can use
    /// this constructor in a constant so invalid components fail at build time.
    #[must_use]
    pub const fn new(owner: &'static str) -> Self {
        let name = owner.as_bytes();
        assert!(!name.is_empty() && name[0].is_ascii_lowercase());
        let mut i = 0;
        while i < name.len() {
            assert!(name[i].is_ascii_lowercase() || name[i].is_ascii_digit() || name[i] == b'-');
            i += 1;
        }
        assert!(
            !matches!(
                name,
                b"private"
                    | b"objects"
                    | b"distributed"
                    | b"journal"
                    | b"history"
                    | b"cache"
                    | b"tmp"
                    | b"lock"
                    | b"config"
            ),
            "reserved project directory"
        );
        Self(owner)
    }

    /// Directory for files owned and interpreted solely by this extension.
    pub fn data(&self, root: &Path) -> std::path::PathBuf {
        root.join(crate::layout::DIR).join(self.0)
    }

    /// Shared extension configuration in the project metadata directory.
    pub fn configuration(&self, root: &Path) -> std::path::PathBuf {
        root.join(crate::layout::DIR)
            .join(format!("{}.toml", self.0))
    }
}
