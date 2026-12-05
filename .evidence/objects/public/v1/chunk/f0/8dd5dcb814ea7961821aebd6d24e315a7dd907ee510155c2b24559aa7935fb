use std::any::Any;
use std::collections::{BTreeMap, btree_map::Entry};
use std::ffi::{OsStr, OsString};
use std::fmt::Display;
use std::marker::PhantomData;

use thiserror::Error;

use crate::{Client, Extension};

type Handler<Q, R, E> = Box<dyn Extension<Request = Q, Response = R, Error = E>>;

/// Typed handle to an extension instance registered on a [`Client`].
pub struct ExtensionHandle<E: Extension> {
    index: usize,
    _marker: PhantomData<fn() -> E>,
}

impl<E: Extension> std::fmt::Debug for ExtensionHandle<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExtensionHandle")
            .field("index", &self.index)
            .finish()
    }
}

impl<E: Extension> Clone for ExtensionHandle<E> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<E: Extension> Copy for ExtensionHandle<E> {}

#[derive(Default)]
pub(crate) struct RegisteredExtensions {
    entries: Vec<Box<dyn Any + Send + Sync>>,
}

impl std::fmt::Debug for RegisteredExtensions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RegisteredExtensions")
            .field("count", &self.entries.len())
            .finish()
    }
}

impl RegisteredExtensions {
    pub(crate) fn push<E: Extension + Send + Sync + 'static>(
        &mut self,
        ext: E,
    ) -> ExtensionHandle<E> {
        let index = self.entries.len();
        self.entries.push(Box::new(ext));
        ExtensionHandle {
            index,
            _marker: PhantomData,
        }
    }

    pub(crate) fn get<E: Extension + 'static>(&self, handle: ExtensionHandle<E>) -> Option<&E> {
        self.entries
            .get(handle.index)
            .and_then(|entry| entry.downcast_ref::<E>())
    }
}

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
    /// Creates a named registry for callers sharing one extension interface.
    pub fn extensions<Q, R, E: Display>(&self) -> ExtensionRegistry<'_, Q, R, E> {
        ExtensionRegistry {
            client: self,
            handlers: BTreeMap::new(),
        }
    }

    /// Registers a typed extension implementation on this client and returns a handle to invoke it.
    pub fn register<E: Extension + Send + Sync + 'static>(
        &mut self,
        extension: E,
    ) -> ExtensionHandle<E> {
        self.registered.push(extension)
    }

    /// Invokes a previously registered extension, supplying this client's selected directory.
    pub fn call<E: Extension + 'static>(
        &self,
        handle: ExtensionHandle<E>,
        request: E::Request,
    ) -> Result<E::Response, E::Error> {
        let extension = self
            .registered
            .get(handle)
            .unwrap_or_else(|| unreachable!("ExtensionHandle belongs to another Client"));
        extension.call(&self.directory, request)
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
