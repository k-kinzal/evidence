use std::any::Any;
use std::collections::{BTreeMap, btree_map::Entry};
use std::ffi::{OsStr, OsString};
use std::fmt::Display;

use thiserror::Error;

use crate::{Client, Extension};

pub(super) type Extensions = BTreeMap<OsString, Box<dyn Any + Send + Sync>>;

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
    /// The extension under this name has a different implementation type.
    #[error("extension `{}` is registered with a different type", .0.to_string_lossy())]
    WrongType(OsString),
    /// The registered implementation failed while processing the request.
    #[error("{0:#}")]
    Failed(E),
}

impl Client {
    /// Register an extension under a name. An existing registration is kept on error.
    pub fn register_extension<E: Extension>(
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
        match self.extensions.entry(name) {
            Entry::Vacant(entry) => {
                entry.insert(Box::new(extension));
                Ok(())
            }
            Entry::Occupied(entry) => Err(RegistrationError::Duplicate(entry.key().clone())),
        }
    }

    /// Call a registered extension of type `E` with its own request and response types.
    ///
    /// The request is passed the client's directory without changing the working directory
    /// of the process. The extension is responsible for any side effects of the request.
    pub fn call_extension<E: Extension>(
        &self,
        name: impl AsRef<OsStr>,
        request: E::Request,
    ) -> Result<E::Response, ExtensionCallError<E::Error>> {
        let name = name.as_ref();
        let extension = self
            .extensions
            .get(name)
            .ok_or_else(|| ExtensionCallError::NotRegistered(name.to_owned()))?
            .downcast_ref::<E>()
            .ok_or_else(|| ExtensionCallError::WrongType(name.to_owned()))?;
        extension
            .call(&self.directory, request)
            .map_err(ExtensionCallError::Failed)
    }
}
