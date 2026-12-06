//! Transport identities are provisioned locally, independently of the project content key.

use std::sync::Arc;

use rustls::{
    ClientConfig, RootCertStore, ServerConfig,
    pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
    server::WebPkiClientVerifier,
};

use crate::{Error, ObjectId, Result};

/// Locally provisioned mTLS identity (CA trust bundle, certificate chain, and private key).
pub struct TlsIdentity {
    roots: RootCertStore,
    chain: Vec<CertificateDer<'static>>,
    key: PrivateKeyDer<'static>,
}

impl std::fmt::Debug for TlsIdentity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TlsIdentity").finish_non_exhaustive()
    }
}

pub(super) type Identity = TlsIdentity;

pub(super) fn invalid(error: impl std::fmt::Display) -> Error {
    Error::Config(format!("peer TLS: {error}"))
}

/// Computes the SHA-256 fingerprint of a verified peer leaf certificate.
pub(super) fn peer_fingerprint(conn: &rustls::ServerConnection) -> Option<ObjectId> {
    conn.peer_certificates()
        .and_then(|certs| certs.first())
        .map(|cert| ObjectId::of(cert.as_ref()))
}

impl TlsIdentity {
    /// Loads a mTLS identity from `EVIDENCE_TLS_CA`, `EVIDENCE_TLS_CERT`, and `EVIDENCE_TLS_KEY`.
    pub fn from_env() -> Result<Option<Self>> {
        Self::load()
    }

    pub(super) fn load() -> Result<Option<Self>> {
        let get = |name| std::env::var_os(name).map(std::path::PathBuf::from);
        Self::from_env_tuple(
            get("EVIDENCE_TLS_CA"),
            get("EVIDENCE_TLS_CERT"),
            get("EVIDENCE_TLS_KEY"),
        )
    }

    pub(super) fn from_env_tuple(
        ca: Option<std::path::PathBuf>,
        cert: Option<std::path::PathBuf>,
        key: Option<std::path::PathBuf>,
    ) -> Result<Option<Self>> {
        match (ca, cert, key) {
            (None, None, None) => Ok(None),
            (Some(ca), Some(cert), Some(key)) => Ok(Some(Self::from_paths(&ca, &cert, &key)?)),
            _ => Err(invalid(
                "set EVIDENCE_TLS_CA, EVIDENCE_TLS_CERT and EVIDENCE_TLS_KEY together",
            )),
        }
    }

    /// Loads a mTLS identity explicitly from PEM files without reading environment variables.
    pub fn from_paths(
        ca: &std::path::Path,
        cert: &std::path::Path,
        key: &std::path::Path,
    ) -> Result<Self> {
        let mut roots = RootCertStore::empty();
        for cert in CertificateDer::pem_file_iter(ca).map_err(invalid)? {
            roots.add(cert.map_err(invalid)?).map_err(invalid)?;
        }
        let chain = CertificateDer::pem_file_iter(cert)
            .map_err(invalid)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(invalid)?;
        let key = PrivateKeyDer::from_pem_file(key).map_err(invalid)?;
        Ok(Self { roots, chain, key })
    }

    pub(super) fn client(self) -> Result<Arc<ClientConfig>> {
        let config =
            ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
                .with_protocol_versions(&[&rustls::version::TLS13])
                .map_err(invalid)?
                .with_root_certificates(self.roots)
                .with_client_auth_cert(self.chain, self.key)
                .map_err(invalid)?;
        Ok(Arc::new(config))
    }

    pub(super) fn server(self) -> Result<Arc<ServerConfig>> {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let clients =
            WebPkiClientVerifier::builder_with_provider(Arc::new(self.roots), provider.clone())
                .build()
                .map_err(invalid)?;
        let config = ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(invalid)?
            .with_client_cert_verifier(clients)
            .with_single_cert(self.chain, self.key)
            .map_err(invalid)?;
        Ok(Arc::new(config))
    }
}
