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
