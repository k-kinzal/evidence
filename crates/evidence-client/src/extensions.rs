use std::collections::{BTreeMap, btree_map::Entry};
use std::ffi::{OsStr, OsString};
use std::fmt::Display;

use thiserror::Error;

use crate::{Client, Extension};

type Handler<Q, R, E> = Box<dyn Extension<Request = Q, Response = R, Error = E>>;

/// Named operations with one request/response interface in a client's directory.
/// Different implementations can be selected by name without a concrete type or a downcast.
pub struct ExtensionRegistry<'a, Q, R, E> {
    client: &'a Client,
    handlers: BTreeMap<OsString, Handler<Q, R, E>>,
}

impl<Q, R, E> std::fmt::Debug for ExtensionRegistry<'_, Q, R, E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.handlers.keys()).finish()
    }
}

impl Client {
    /// Creates a registry for callers sharing one extension interface.
    pub fn extensions<Q, R, E: Display>(&self) -> ExtensionRegistry<'_, Q, R, E> {
        ExtensionRegistry {
            client: self,
            handlers: BTreeMap::new(),
        }
    }
}

/// An extension could not be added to the client.
#[derive(Debug, Error)]
pub enum RegistrationError {
    /// The name was empty or contained a path separator.
    #[error("invalid extension name: {}", .0.to_string_lossy())]
    InvalidName(OsString),
    /// An extension was already registered under this name.
    #[error("extension `{}` is already registered", .0.to_string_lossy())]
    Duplicate(OsString),
}

/// An extension call could not be completed.
#[derive(Debug, Error)]
pub enum ExtensionCallError<E: Display> {
    /// The name has no registration in this client.
    #[error("extension `{}` is not registered", .0.to_string_lossy())]
    NotRegistered(OsString),
    /// The registered implementation failed while processing the request.
    #[error("{0:#}")]
    Failed(E),
}

impl<Q: 'static, R: 'static, F: Display + 'static> ExtensionRegistry<'_, Q, R, F> {
    /// Register an extension under a name. An existing registration is kept on error.
    pub fn register<E: Extension<Request = Q, Response = R, Error = F>>(
        &mut self,
        name: impl Into<OsString>,
        extension: E,
    ) -> Result<(), RegistrationError> {
        let name = name.into();
        if name.is_empty()
            || name
                .as_encoded_bytes()
                .iter()
                .any(|c| matches!(c, b'/' | b'\\'))
        {
            return Err(RegistrationError::InvalidName(name));
        }
        match self.handlers.entry(name) {
            Entry::Vacant(entry) => {
                entry.insert(Box::new(extension));
                Ok(())
            }
            Entry::Occupied(entry) => Err(RegistrationError::Duplicate(entry.key().clone())),
        }
    }

    /// Dispatches to the named implementation in the client's directory.
    pub fn call(&self, name: impl AsRef<OsStr>, request: Q) -> Result<R, ExtensionCallError<F>> {
        let name = name.as_ref();
        self.handlers
            .get(name)
            .ok_or_else(|| ExtensionCallError::NotRegistered(name.to_owned()))?
            .call(&self.client.directory, request)
            .map_err(ExtensionCallError::Failed)
    }
}
