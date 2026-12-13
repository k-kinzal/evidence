use std::any::Any;
use std::collections::{BTreeMap, btree_map::Entry};
use std::ffi::{OsStr, OsString};
use std::fmt::Display;
use std::marker::PhantomData;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use thiserror::Error;

use crate::{Client, Extension};

/// Typed handle to an extension instance registered on a [`Client`].
pub struct ExtensionHandle<E: Extension> {
    registration: u64,
    _marker: PhantomData<fn() -> E>,
}

impl<E: Extension> std::fmt::Debug for ExtensionHandle<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExtensionHandle")
            .field("registration", &self.registration)
            .finish()
    }
}

impl<E: Extension> Clone for ExtensionHandle<E> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<E: Extension> Copy for ExtensionHandle<E> {}

// A handle can outlive its client. Never recycle a registration ID, even after a drop.
// The counter only assigns IDs. Each client owns and looks up its own implementations.
fn register<E: Extension>(
    entries: &mut BTreeMap<u64, Arc<dyn Any + Send + Sync>>,
    implementation: Arc<E>,
) -> ExtensionHandle<E> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let mut registration = NEXT.load(Ordering::Relaxed);
    loop {
        let next = registration
            .checked_add(1)
            .unwrap_or_else(|| std::process::abort());
        match NEXT.compare_exchange_weak(registration, next, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => break,
            Err(current) => registration = current,
        }
    }
    entries.insert(registration, implementation);
    ExtensionHandle {
        registration,
        _marker: PhantomData,
    }
}

type NamedHandler<Q, R, F> = Arc<dyn Extension<Request = Q, Response = R, Error = F>>;

/// Both indexes point to the same implementation. A name erases the implementation type,
/// keeping the interface so callers can select it by request, response and error types.
#[derive(Default)]
pub(crate) struct ExtensionRegistry {
    entries: BTreeMap<u64, Arc<dyn Any + Send + Sync>>,
    by_name: BTreeMap<OsString, Box<dyn Any + Send + Sync>>,
}

impl std::fmt::Debug for ExtensionRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExtensionRegistry")
            .field("count", &self.entries.len())
            .field("named", &self.by_name.keys().collect::<Vec<_>>())
            .finish()
    }
}

impl Client {
    /// Registers a typed extension implementation on this client and returns a handle to invoke it.
    pub fn register<E: Extension>(&mut self, extension: E) -> ExtensionHandle<E> {
        register(&mut self.extensions.entries, Arc::new(extension))
    }

    /// Registers an extension under a unique name in this client's registry, returning its typed
    /// handle and also enabling homogeneous dispatch via [`Self::call_named`].
    pub fn register_named<E>(
        &mut self,
        name: impl Into<OsString>,
        extension: E,
    ) -> Result<ExtensionHandle<E>, RegistrationError>
    where
        E: Extension,
        E::Request: 'static,
        E::Response: 'static,
        E::Error: 'static,
    {
        let name = name.into();
        if name.is_empty()
            || name
                .as_encoded_bytes()
                .iter()
                .any(|c| matches!(c, b'/' | b'\\'))
        {
            return Err(RegistrationError::InvalidName(name));
        }
        match self.extensions.by_name.entry(name) {
            Entry::Vacant(slot) => {
                let shared = Arc::new(extension);
                let handle = register(&mut self.extensions.entries, Arc::clone(&shared));
                let handler: NamedHandler<E::Request, E::Response, E::Error> = shared;
                slot.insert(Box::new(handler));
                Ok(handle)
            }
            Entry::Occupied(slot) => Err(RegistrationError::Duplicate(slot.key().clone())),
        }
    }

    /// Invokes a previously registered extension, supplying this client's selected directory.
    /// A handle issued by another client fails before invoking any implementation.
    pub fn call<E: Extension>(
        &self,
        handle: ExtensionHandle<E>,
        request: E::Request,
    ) -> Result<E::Response, ExtensionCallError<E::Error>> {
        self.extensions
            .entries
            .get(&handle.registration)
            .and_then(|entry| entry.downcast_ref::<E>())
            .ok_or(ExtensionCallError::ForeignHandle)?
            .call(&self.directory, request)
            .map_err(ExtensionCallError::Failed)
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
            .by_name
            .get(name)
            .ok_or_else(|| ExtensionCallError::NotRegistered(name.to_owned()))?
            .downcast_ref::<NamedHandler<Q, R, F>>()
            .ok_or_else(|| ExtensionCallError::InterfaceMismatch(name.to_owned()))?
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
    /// A typed handle was issued by another client.
    #[error("extension handle belongs to a different client")]
    ForeignHandle,
    /// A name was found but the requested interface differs.
    #[error("extension `{}` has a different interface", .0.to_string_lossy())]
    InterfaceMismatch(OsString),
    /// The name has no registration in this client.
    #[error("extension `{}` is not registered", .0.to_string_lossy())]
    NotRegistered(OsString),
    /// The registered implementation failed while processing the request.
    #[error("{0:#}")]
    Failed(E),
}
