use std::any::Any;
use std::collections::{BTreeMap, btree_map::Entry};
use std::ffi::{OsStr, OsString};
use std::fmt::Display;
use std::marker::PhantomData;
use std::path::Path;
use std::sync::Arc;

use thiserror::Error;

use crate::{Client, Extension};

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

struct SharedExtension<E>(Arc<E>);

impl<E: Extension> Extension for SharedExtension<E> {
    type Request = E::Request;
    type Response = E::Response;
    type Error = E::Error;

    fn call(
        &self,
        directory: &Path,
        request: Self::Request,
    ) -> Result<Self::Response, Self::Error> {
        self.0.call(directory, request)
    }
}

type NamedHandler<Q, R, F> = Box<dyn Extension<Request = Q, Response = R, Error = F> + Send + Sync>;

struct RegisteredEntry {
    typed: Arc<dyn Any + Send + Sync>,
    /// Optional erased `NamedHandler<Q, R, F>` for name-based dispatch without knowing `E`.
    dispatch: Option<Box<dyn Any + Send + Sync>>,
}

/// Single extension registry owned by a [`Client`], supporting both heterogeneous typed handles
/// and homogeneous named dispatch.
#[derive(Default)]
pub(crate) struct ExtensionRegistry {
    entries: Vec<RegisteredEntry>,
    by_name: BTreeMap<OsString, usize>,
}

impl std::fmt::Debug for ExtensionRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExtensionRegistry")
            .field("count", &self.entries.len())
            .field("named", &self.by_name.keys().collect::<Vec<_>>())
            .finish()
    }
}

impl ExtensionRegistry {
    pub(crate) fn push<E: Extension + Send + Sync + 'static>(
        &mut self,
        ext: E,
    ) -> ExtensionHandle<E> {
        let index = self.entries.len();
        self.entries.push(RegisteredEntry {
            typed: Arc::new(ext),
            dispatch: None,
        });
        ExtensionHandle {
            index,
            _marker: PhantomData,
        }
    }

    pub(crate) fn push_named<E>(
        &mut self,
        name: OsString,
        ext: E,
    ) -> Result<ExtensionHandle<E>, RegistrationError>
    where
        E: Extension + Send + Sync + 'static,
        E::Request: 'static,
        E::Response: 'static,
        E::Error: Display + 'static,
    {
        if name.is_empty()
            || name
                .as_encoded_bytes()
                .iter()
                .any(|c| matches!(c, b'/' | b'\\'))
        {
            return Err(RegistrationError::InvalidName(name));
        }
        match self.by_name.entry(name) {
            Entry::Vacant(slot) => {
                let index = self.entries.len();
                let shared = Arc::new(ext);
                let handler: NamedHandler<E::Request, E::Response, E::Error> =
                    Box::new(SharedExtension(Arc::clone(&shared)));
                self.entries.push(RegisteredEntry {
                    typed: shared,
                    dispatch: Some(Box::new(handler)),
                });
                slot.insert(index);
                Ok(ExtensionHandle {
                    index,
                    _marker: PhantomData,
                })
            }
            Entry::Occupied(slot) => Err(RegistrationError::Duplicate(slot.key().clone())),
        }
    }

    pub(crate) fn get<E: Extension + 'static>(&self, handle: ExtensionHandle<E>) -> Option<&E> {
        self.entries
            .get(handle.index)
            .and_then(|entry| entry.typed.downcast_ref::<E>())
    }

    pub(crate) fn get_named<Q: 'static, R: 'static, F: Display + 'static>(
        &self,
        name: &OsStr,
    ) -> Option<&dyn Extension<Request = Q, Response = R, Error = F>> {
        let &index = self.by_name.get(name)?;
        let dispatch = self.entries.get(index)?.dispatch.as_deref()?;
        dispatch
            .downcast_ref::<NamedHandler<Q, R, F>>()
            .map(|boxed| &**boxed as &dyn Extension<Request = Q, Response = R, Error = F>)
    }
}

impl Client {
    /// Registers a typed extension implementation on this client and returns a handle to invoke it.
    pub fn register<E: Extension + Send + Sync + 'static>(
        &mut self,
        extension: E,
    ) -> ExtensionHandle<E> {
        self.extensions.push(extension)
    }

    /// Registers an extension under a unique name in this client's registry, returning its typed
    /// handle and also enabling homogeneous dispatch via [`Self::call_named`].
    pub fn register_named<E>(
        &mut self,
        name: impl Into<OsString>,
        extension: E,
    ) -> Result<ExtensionHandle<E>, RegistrationError>
    where
        E: Extension + Send + Sync + 'static,
        E::Request: 'static,
        E::Response: 'static,
        E::Error: Display + 'static,
    {
        self.extensions.push_named(name.into(), extension)
    }

    /// Invokes a previously registered extension, supplying this client's selected directory.
    pub fn call<E: Extension + 'static>(
        &self,
        handle: ExtensionHandle<E>,
        request: E::Request,
    ) -> Result<E::Response, E::Error> {
        let extension = self
            .extensions
            .get(handle)
            .unwrap_or_else(|| unreachable!("ExtensionHandle belongs to another Client"));
        extension.call(&self.directory, request)
    }

    /// Dispatches to an extension registered under `name` matching `(Q, R, F)`, supplying this
    /// client's selected directory.
    pub fn call_named<Q: 'static, R: 'static, F: Display + 'static>(
        &self,
        name: impl AsRef<OsStr>,
        request: Q,
    ) -> Result<R, ExtensionCallError<F>> {
        let name = name.as_ref();
        self.extensions
            .get_named::<Q, R, F>(name)
            .ok_or_else(|| ExtensionCallError::NotRegistered(name.to_owned()))?
            .call(&self.directory, request)
            .map_err(ExtensionCallError::Failed)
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
    /// The name has no registration in this client (or does not match the expected interface).
    #[error("extension `{}` is not registered", .0.to_string_lossy())]
    NotRegistered(OsString),
    /// The registered implementation failed while processing the request.
    #[error("{0:#}")]
    Failed(E),
}
