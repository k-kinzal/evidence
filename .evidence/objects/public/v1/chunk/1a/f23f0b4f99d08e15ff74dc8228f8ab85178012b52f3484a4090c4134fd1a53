//! Confidentiality propagation, purpose-scoped key hierarchy, authenticated record envelopes,
//! and possession-based content sharing.
//!
//! All mechanisms in this module operate strictly on structural metadata, dependency graphs,
//! and opaque byte streams without interpreting client record semantics.

use std::collections::BTreeMap;
use std::io::{self, Read, Seek, Write};

use argon2::{Algorithm, Argon2, Block, Params, Version};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use zeroize::Zeroizing;

use crate::objects::{EncryptionKey, Hasher, ObjectId};
use crate::{Error, Result, SharedObjects, Visibility};

/// Number of random salt bytes for possession-based key derivation.
pub const SALT_LEN: usize = 16;

const GRANT_MAGIC: &[u8; 8] = b"EVGRNT01";
const MAX_GRANT_METADATA: u64 = 4 * 1024 * 1024;

/// Visibility of a dependency as observed by the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DependencyVisibility {
    /// Confirmed public.
    Public,
    /// Confirmed confidential.
    Confidential,
    /// Unknown or unresolved; treated as confidential by propagation rules.
    Unknown,
}

impl From<Option<Visibility>> for DependencyVisibility {
    fn from(value: Option<Visibility>) -> Self {
        match value {
            Some(Visibility::Public) => Self::Public,
            Some(Visibility::Confidential) => Self::Confidential,
            None => Self::Unknown,
        }
    }
}

/// Reason a requested public visibility violates confidentiality propagation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropagationConflict {
    /// Dependency identifier (or label) that blocks public disclosure.
    pub blocker: String,
    /// Whether the blocker is explicitly confidential (`true`) or unknown (`false`).
    pub confidential: bool,
}

impl PropagationConflict {
    /// Human-readable description of the propagation blocker.
    pub fn reason(&self) -> String {
        if self.confidential {
            format!("`{}` is encrypted", self.blocker)
        } else {
            format!("`{}` has unknown storage", self.blocker)
        }
    }
}

/// Computes effective visibility along the dependency graph with explicit encryption availability
/// and default visibility policy.
///
/// Enforces `AGENTS.md`:
/// - Any confidential or unknown dependency forces `Confidential` (or fails if encryption is unavailable).
/// - `Public` is permitted only when all dependencies are confirmed `Public` and `Confidential` was not requested.
pub fn propagate_with_policy<'a>(
    requested: Option<Visibility>,
    encryption_available: bool,
    default_visibility: Visibility,
    dependencies: impl IntoIterator<Item = (&'a str, DependencyVisibility)>,
) -> std::result::Result<Visibility, PropagationConflict> {
    let mut blocker: Option<PropagationConflict> = None;
    for (id, vis) in dependencies {
        if vis != DependencyVisibility::Public && blocker.is_none() {
            blocker = Some(PropagationConflict {
                blocker: id.to_owned(),
                confidential: vis == DependencyVisibility::Confidential,
            });
        }
    }
    if !encryption_available {
        if requested == Some(Visibility::Confidential) {
            return Err(PropagationConflict {
                blocker: "the definition requires encryption".into(),
                confidential: true,
            });
        }
        if let Some(conflict) = blocker {
            return Err(conflict);
        }
        return Ok(Visibility::Public);
    }
    match requested {
        Some(Visibility::Public) => match blocker {
            None => Ok(Visibility::Public),
            Some(conflict) => Err(conflict),
        },
        Some(Visibility::Confidential) => Ok(Visibility::Confidential),
        None => match (default_visibility, blocker) {
            (Visibility::Public, None) => Ok(Visibility::Public),
            _ => Ok(Visibility::Confidential),
        },
    }
}

/// Computes effective visibility along the dependency graph.
///
/// Enforces `AGENTS.md`:
/// - Any confidential or unknown dependency forces `Confidential`.
/// - `Public` is permitted only when all dependencies are confirmed `Public`.
pub fn propagate<'a>(
    requested: Option<Visibility>,
    default_encrypted: bool,
    dependencies: impl IntoIterator<Item = (&'a str, DependencyVisibility)>,
) -> std::result::Result<Visibility, PropagationConflict> {
    let default_visibility = if default_encrypted {
        Visibility::Confidential
    } else {
        Visibility::Public
    };
    propagate_with_policy(
        requested,
        default_encrypted,
        default_visibility,
        dependencies,
    )
}

/// Purpose-isolated subkey derived via HKDF-SHA256 from a participant master key.
///
/// Prevents cross-purpose decryption or forgery between record envelopes, local state,
/// confidential body grants, and namespaced derived/extension records.
#[derive(Clone, Debug)]
pub struct ScopedKey {
    key: EncryptionKey,
    scope: Vec<u8>,
}

impl ScopedKey {
    /// Subkey for authenticating and encrypting private record envelopes.
    pub fn record_envelope(master: &EncryptionKey) -> Result<Self> {
        Self::derive(master, b"ledger/record-envelope/v1")
    }

    /// Subkey for participant-local worktree/projection metadata.
    pub fn local_state(master: &EncryptionKey) -> Result<Self> {
        Self::derive(master, b"ledger/local-state/v1")
    }

    /// Subkey for key-holder confidential body grants.
    pub fn grant_body(master: &EncryptionKey) -> Result<Self> {
        Self::derive(master, b"ledger/grant-body/v1")
    }

    /// Subkey for sealed record metadata fields.
    pub fn record_field(master: &EncryptionKey, field: &str) -> Result<Self> {
        let scope = format!("ledger/record-field/v1/{field}");
        Self::derive(master, scope.as_bytes())
    }

    /// Subkey isolated to a specific extension/evaluation namespace and owner ID.
    pub fn derived(master: &EncryptionKey, namespace: &str, owner: &str) -> Result<Self> {
        let scope = serde_json::to_vec(&("ledger/derived/v1", namespace, owner))
            .map_err(crate::record::invalid_json)?;
        Self::derive(master, &scope)
    }

    fn derive(master: &EncryptionKey, scope: &[u8]) -> Result<Self> {
        let key = master
            .scoped(scope)
            .map_err(|e| Error::io("scoped key derivation", e))?;
        Ok(Self {
            key,
            scope: scope.to_vec(),
        })
    }

    /// Identifier of this scoped subkey.
    pub fn id(&self) -> ObjectId {
        self.key.id()
    }

    /// Underlying encryption key for stream encryption within this scope.
    pub fn as_encryption_key(&self) -> &EncryptionKey {
        &self.key
    }

    /// Seals bytes with a fresh nonce under this scope and explicit item context.
    pub fn seal(&self, item_context: &[u8], plaintext: &[u8]) -> Result<Vec<u8>> {
        let aad = self.aad(item_context);
        self.key
            .seal(&aad, plaintext)
            .map_err(|e| Error::io("scoped seal", e))
    }

    /// Seals bytes deterministically (only for convergent automatic merge records).
    pub fn seal_deterministic(&self, item_context: &[u8], plaintext: &[u8]) -> Result<Vec<u8>> {
        let aad = self.aad(item_context);
        self.key
            .seal_deterministic(&aad, plaintext)
            .map_err(|e| Error::io("scoped deterministic seal", e))
    }

    /// Authenticates and opens bytes sealed under this exact scope and item context.
    pub fn open(&self, item_context: &[u8], ciphertext: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
        let aad = self.aad(item_context);
        self.key
            .open(&aad, ciphertext)
            .map_err(|e| Error::io("scoped open", e))
    }

    fn aad(&self, item_context: &[u8]) -> Vec<u8> {
        let mut aad = Vec::with_capacity(self.scope.len() + 1 + item_context.len());
        aad.extend_from_slice(&self.scope);
        aad.push(0);
        aad.extend_from_slice(item_context);
        aad
    }
}

/// Authenticated encrypted record payload bound to the canonical public header of its record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    /// Identifier of the scoped record-envelope key.
    pub key: ObjectId,
    /// Hex-encoded AEAD ciphertext.
    pub ciphertext: String,
}

impl Envelope {
    /// Seals a payload for a newly authored record, binding the entire canonical public header as AAD.
    pub fn seal(
        master: &EncryptionKey,
        public_header: &impl Serialize,
        payload: &impl Serialize,
    ) -> Result<Self> {
        Self::encode(master, public_header, payload, false)
    }

    /// Seals a payload deterministically so peers merging the same parents obtain the same record ID.
    pub fn seal_merge(
        master: &EncryptionKey,
        public_header: &impl Serialize,
        payload: &impl Serialize,
    ) -> Result<Self> {
        Self::encode(master, public_header, payload, true)
    }

    fn encode(
        master: &EncryptionKey,
        public_header: &impl Serialize,
        payload: &impl Serialize,
        deterministic: bool,
    ) -> Result<Self> {
        let scoped = ScopedKey::record_envelope(master)?;
        let header_val =
            serde_json::to_value(public_header).map_err(crate::record::invalid_json)?;
        let header_bytes = crate::canonical_json(&header_val)?;
        let payload_val = serde_json::to_value(payload).map_err(crate::record::invalid_json)?;
        let payload_bytes = Zeroizing::new(crate::canonical_json(&payload_val)?);
        let sealed = if deterministic {
            scoped.seal_deterministic(&header_bytes, &payload_bytes)?
        } else {
            scoped.seal(&header_bytes, &payload_bytes)?
        };
        Ok(Self {
            key: scoped.id(),
            ciphertext: hex::encode(sealed),
        })
    }

    /// Opens the envelope if this participant holds the matching key and the public header matches.
    pub fn open<P: DeserializeOwned>(
        &self,
        master: &EncryptionKey,
        public_header: &impl Serialize,
    ) -> Result<Option<P>> {
        let scoped = ScopedKey::record_envelope(master)?;
        if scoped.id() != self.key {
            return Ok(None);
        }
        let header_val =
            serde_json::to_value(public_header).map_err(crate::record::invalid_json)?;
        let header_bytes = crate::canonical_json(&header_val)?;
        let raw = hex::decode(&self.ciphertext)
            .map_err(|_| Error::Invalid("invalid envelope ciphertext".into()))?;
        let plain = scoped.open(&header_bytes, &raw)?;
        serde_json::from_slice(&plain)
            .map(Some)
            .map_err(crate::record::invalid_json)
    }
}

/// Generates a fresh cryptographic salt for possession-based key derivation.
pub fn fresh_salt() -> Result<[u8; SALT_LEN]> {
    fresh_salt_with(&mut crate::entropy::OsEntropy)
}

/// Generates a salt for possession-based key derivation using an injected [`crate::Entropy`] source.
pub fn fresh_salt_with(entropy: &mut dyn crate::Entropy) -> Result<[u8; SALT_LEN]> {
    let mut salt = [0u8; SALT_LEN];
    entropy.fill(&mut salt)?;
    Ok(salt)
}

/// Production Argon2id parameters: 64 MiB, 3 iterations, 4 lanes, 32-byte key.
pub fn production_kdf_params() -> Result<Params> {
    Params::new(65_536, 3, 4, Some(32)).map_err(|_| Error::Invalid("invalid KDF parameters".into()))
}

fn active_kdf_params() -> Result<Params> {
    #[cfg(debug_assertions)]
    if std::env::var_os("EVIDENCE_TEST_FAST_KDF").is_some() {
        return Params::new(256, 1, 1, Some(32))
            .map_err(|_| Error::Invalid("invalid KDF parameters".into()));
    }
    production_kdf_params()
}

/// Derives a symmetric key from a salt and framed dependency content digest using Argon2id.
pub fn dependency_key(
    salt: &[u8; SALT_LEN],
    dependency_digest: &[u8; 32],
) -> Result<EncryptionKey> {
    dependency_key_with_params(salt, dependency_digest, active_kdf_params()?)
}

/// Derives a symmetric key using explicit Argon2id parameters (also used to test production KDF).
pub fn dependency_key_with_params(
    salt: &[u8; SALT_LEN],
    dependency_digest: &[u8; 32],
    params: Params,
) -> Result<EncryptionKey> {
    let mut blocks = Zeroizing::new(vec![Block::default(); params.block_count()]);
    let mut key = Zeroizing::new([0u8; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into_with_memory(
            dependency_digest,
            salt,
            key.as_mut(),
            blocks.as_mut_slice(),
        )
        .map_err(|_| Error::Invalid("cannot derive dependency key".into()))?;
    Ok(EncryptionKey::new(key))
}

/// Computes the canonical digest over a map of `(dependency_id -> content bytes)` for possession-based grants.
pub fn hash_dependency_contents(inputs: &BTreeMap<String, &[u8]>) -> Zeroizing<[u8; 32]> {
    let mut hasher = Hasher::new();
    hasher.update(b"ledger-dependency-digest/v1\0");
    for (id, bytes) in inputs {
        hasher.update(&(id.len() as u64).to_be_bytes());
        hasher.update(id.as_bytes());
        hasher.update(&(bytes.len() as u64).to_be_bytes());
        hasher.update(bytes);
    }
    Zeroizing::new(*hasher.finish().as_bytes())
}

/// Access mechanism for a confidential shared body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum GrantAccess {
    /// Readable by any participant holding the participant master key.
    MasterKey {
        /// Scoped grant-body key identifier.
        key: ObjectId,
    },
    /// Readable by any participant holding the exact content of the listed dependencies.
    Possession {
        /// Sorted identifiers whose exact contents derive the decryption key.
        inputs: Vec<String>,
    },
}

/// Portable descriptor of a confidential shared body and opaque metadata stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfidentialGrant {
    /// Shared confidential manifest address.
    pub object: ObjectId,
    /// Access policy required to open the stream.
    #[serde(flatten)]
    pub access: GrantAccess,
}

fn grant_aad(record_id: &str, access: &GrantAccess) -> Result<Vec<u8>> {
    let val = serde_json::to_value(("ledger-grant/v1", record_id, access))
        .map_err(crate::record::invalid_json)?;
    crate::canonical_json(&val)
}

/// Publishes a confidential body + opaque metadata blob into `shared` under either the
/// participant key (`master`) or a possession-derived key (`dependency_digest`).
pub fn publish_grant(
    shared: &SharedObjects,
    record_id: &str,
    metadata: &[u8],
    body: impl Read,
    key_source: GrantKeySource<'_>,
) -> Result<ConfidentialGrant> {
    publish_grant_with(
        shared,
        record_id,
        metadata,
        body,
        key_source,
        &mut crate::entropy::OsEntropy,
    )
}

/// Like [`publish_grant`], using an injected [`crate::Entropy`] source for salts and nonces.
pub fn publish_grant_with(
    shared: &SharedObjects,
    record_id: &str,
    metadata: &[u8],
    mut body: impl Read,
    key_source: GrantKeySource<'_>,
    entropy: &mut dyn crate::Entropy,
) -> Result<ConfidentialGrant> {
    if metadata.len() as u64 > MAX_GRANT_METADATA {
        return Err(Error::Invalid("grant metadata exceeds size limit".into()));
    }
    let (access, salt, enc_key) = match key_source {
        GrantKeySource::MasterKey(master) => {
            let scoped = ScopedKey::grant_body(master)?;
            let access = GrantAccess::MasterKey { key: scoped.id() };
            (access, None, scoped.as_encryption_key().clone())
        }
        GrantKeySource::Possession {
            inputs,
            dependency_digest,
        } => {
            let salt = fresh_salt_with(entropy)?;
            let key = dependency_key(&salt, dependency_digest)?;
            let access = GrantAccess::Possession {
                inputs: inputs.to_vec(),
            };
            (access, Some(salt), key)
        }
    };
    let aad = grant_aad(record_id, &access)?;
    let mut frame = Vec::with_capacity(GRANT_MAGIC.len() + 8 + metadata.len());
    frame.extend_from_slice(GRANT_MAGIC);
    frame.extend_from_slice(&(metadata.len() as u64).to_be_bytes());
    frame.extend_from_slice(metadata);
    let mut reader = io::Cursor::new(frame).chain(&mut body);
    let object = shared.write_stream(Visibility::Confidential, |writer| {
        if let Some(salt) = salt {
            writer
                .write_all(&salt)
                .map_err(|e| Error::io("grant stream", e))?;
        }
        enc_key
            .encrypt_object_with(entropy, &mut reader, writer, &aad)
            .map_err(|e| Error::io("grant stream", e))?;
        Ok::<(), Error>(())
    })?;
    Ok(ConfidentialGrant { object, access })
}

/// Key material supplied when publishing or opening a confidential grant.
#[derive(Debug, Clone, Copy)]
pub enum GrantKeySource<'a> {
    /// Use the participant's master key (internally scoped to `grant-body`).
    MasterKey(&'a EncryptionKey),
    /// Use the framed digest of exact dependency contents.
    Possession {
        /// Dependency identifiers in canonical order.
        inputs: &'a [String],
        /// 32-byte digest of framed dependency contents.
        dependency_digest: &'a [u8; 32],
    },
}

/// Opens a confidential grant, returning `(metadata, body_digest)` while streaming the verified
/// body bytes into `body_out`. Returns `Ok(None)` if the object is absent or the key does not match.
pub fn open_grant(
    shared: &SharedObjects,
    record_id: &str,
    grant: &ConfidentialGrant,
    key_source: GrantKeySource<'_>,
    mut body_out: impl Write,
) -> Result<Option<(Vec<u8>, ObjectId)>> {
    let mut reader = match shared.open(Visibility::Confidential, &grant.object) {
        Ok(r) => r,
        Err(crate::objects::Error::NotFound(_)) => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let enc_key = match (&grant.access, key_source) {
        (GrantAccess::MasterKey { key }, GrantKeySource::MasterKey(master)) => {
            let scoped = ScopedKey::grant_body(master)?;
            if scoped.id() != *key {
                return Ok(None);
            }
            scoped.as_encryption_key().clone()
        }
        (
            GrantAccess::Possession { inputs },
            GrantKeySource::Possession {
                inputs: supplied,
                dependency_digest,
            },
        ) => {
            if inputs.as_slice() != supplied {
                return Ok(None);
            }
            let mut salt = [0u8; SALT_LEN];
            reader
                .read_exact(&mut salt)
                .map_err(|e| Error::Invalid(format!("grant stream: {e}")))?;
            dependency_key(&salt, dependency_digest)?
        }
        _ => return Ok(None),
    };
    let aad = grant_aad(record_id, &grant.access)?;
    let mut tmp = tempfile::tempfile().map_err(|e| Error::io("grant decrypt", e))?;
    enc_key
        .decrypt_object(&mut reader, &mut tmp, &aad)
        .map_err(|e| Error::Invalid(format!("grant stream: {e}")))?;
    io::Seek::seek(&mut tmp, io::SeekFrom::Start(0)).map_err(|e| Error::io("grant seek", e))?;
    let mut magic = [0u8; 8];
    tmp.read_exact(&mut magic)
        .map_err(|_| Error::Invalid("invalid grant header".into()))?;
    if &magic != GRANT_MAGIC {
        return Err(Error::Invalid("invalid grant magic".into()));
    }
    let mut len_buf = [0u8; 8];
    tmp.read_exact(&mut len_buf)
        .map_err(|_| Error::Invalid("invalid grant metadata length".into()))?;
    let meta_len = u64::from_be_bytes(len_buf);
    if meta_len > MAX_GRANT_METADATA {
        return Err(Error::Invalid("grant metadata exceeds size limit".into()));
    }
    let meta_len = usize::try_from(meta_len)
        .map_err(|_| Error::Invalid("grant metadata exceeds size limit".into()))?;
    let mut metadata = vec![0u8; meta_len];
    tmp.read_exact(&mut metadata)
        .map_err(|_| Error::Invalid("truncated grant metadata".into()))?;
    let mut hasher = Hasher::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = tmp
            .read(&mut buf)
            .map_err(|e| Error::io("grant body read", e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        body_out
            .write_all(&buf[..n])
            .map_err(|e| Error::io("grant body write", e))?;
    }
    Ok(Some((metadata, hasher.finish())))
}

/// One typed dependency byte stream used to derive a possession-based key wrap.
#[derive(Debug)]
pub struct DependencyStream {
    /// Whether the dependency stream represents a blob or a tree archive.
    pub kind: crate::objects::ObjectKind,
    /// Seekable stream positioned at byte 0; rewound after hashing.
    pub file: std::fs::File,
}

/// Access mechanism that opened a dual-wrapped confidential stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DualWrapAccess {
    /// Opened with the participant's master key.
    MasterKey,
    /// Opened by deriving the wrap key from exact dependency streams.
    Possession,
}

/// Portable descriptor of a confidential shared stream encrypted once under a random DEK
/// and wrapped for both master-key holders and exact dependency holders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DualWrapBody {
    /// Shared confidential manifest address of the encrypted body.
    pub object: ObjectId,
    /// Hex-encoded DEK wrapped under `ScopedKey::grant_body(master)`.
    pub master_key_wrap: Option<String>,
    /// Hex-encoded `salt || wrapped_dek` under `dependency_key(salt, prehash)`.
    pub possession_wrap: Option<String>,
    /// Sorted unique stream IDs whose exact contents unlock `possession_wrap`.
    pub dependencies: Vec<String>,
}

fn dual_wrap_body_context(stream_id: &str) -> Vec<u8> {
    [
        b"ledger-dualwrap-body/v1\0".as_slice(),
        stream_id.as_bytes(),
    ]
    .concat()
}

fn dual_wrap_master_context(stream_id: &str, object: ObjectId) -> Vec<u8> {
    [
        b"ledger-dualwrap-master/v1\0".as_slice(),
        stream_id.as_bytes(),
        b"\0",
        object.as_bytes(),
    ]
    .concat()
}

fn dual_wrap_possession_context(
    stream_id: &str,
    dependencies: &[String],
    object: ObjectId,
) -> Result<Vec<u8>> {
    serde_json::to_vec(&(
        "ledger-dualwrap-possession/v1",
        stream_id,
        dependencies,
        object.to_hex(),
    ))
    .map_err(|e| Error::Invalid(e.to_string()))
}

fn prehash_dependency_streams(
    salt: &[u8; SALT_LEN],
    context: &[u8],
    streams: &mut [DependencyStream],
) -> Result<[u8; 32]> {
    let mut hasher = Hasher::new();
    hasher.update(b"ledger-dualwrap-kdf/v1\0");
    hasher.update(salt);
    hasher.update(&(context.len() as u64).to_be_bytes());
    hasher.update(context);
    for stream in streams {
        hasher.update(&[u8::from(stream.kind == crate::objects::ObjectKind::Tree)]);
        let len = stream
            .file
            .metadata()
            .map_err(|e| Error::io("dependency stream", e))?
            .len();
        hasher.update(&len.to_be_bytes());
        if io::copy(&mut stream.file, &mut hasher).map_err(|e| Error::io("dependency stream", e))?
            != len
        {
            return Err(Error::Invalid(
                "dependency stream size changed while hashing".into(),
            ));
        }
        stream
            .file
            .rewind()
            .map_err(|e| Error::io("dependency stream", e))?;
    }
    Ok(*hasher.finish().as_bytes())
}

/// Seals a confidential typed stream + metadata blob once under a random DEK and wraps that DEK
/// under the optional participant master key and/or exact dependency streams.
pub fn seal_dual_wrap(
    shared: &SharedObjects,
    stream_id: &str,
    kind: crate::objects::ObjectKind,
    metadata: &[u8],
    body: impl Read,
    master: Option<&EncryptionKey>,
    possession: Option<(&[String], &mut [DependencyStream])>,
) -> Result<DualWrapBody> {
    if metadata.len() as u64 > MAX_GRANT_METADATA {
        return Err(Error::Invalid(
            "confidential metadata exceeds size limit".into(),
        ));
    }
    if master.is_none() && possession.is_none() {
        return Err(Error::Invalid(
            "dual-wrap requires a master key or dependency streams".into(),
        ));
    }
    let dek = EncryptionKey::random().map_err(|e| Error::io("dual-wrap dek", e))?;
    let body_ctx = dual_wrap_body_context(stream_id);
    let size = (metadata.len() as u64).to_be_bytes();
    let tag = [u8::from(kind == crate::objects::ObjectKind::Tree)];
    let reader = tag
        .as_slice()
        .chain(size.as_slice())
        .chain(metadata)
        .chain(body);
    let object = shared.write_stream(Visibility::Confidential, |writer| {
        dek.encrypt_object(reader, writer, &body_ctx)
            .map_err(|e| Error::io("dual-wrap body", e))?;
        Ok::<(), Error>(())
    })?;

    let master_key_wrap = if let Some(master_key) = master {
        let scoped = ScopedKey::grant_body(master_key)?;
        let ctx = dual_wrap_master_context(stream_id, object);
        let wrapped = dek
            .wrap(scoped.as_encryption_key(), &ctx)
            .map_err(|e| Error::io("dual-wrap master", e))?;
        Some(hex::encode(wrapped))
    } else {
        None
    };

    let (possession_wrap, dependencies) = if let Some((ids, streams)) = possession {
        let salt = fresh_salt()?;
        let ctx = dual_wrap_possession_context(stream_id, ids, object)?;
        let digest = prehash_dependency_streams(&salt, &ctx, streams)?;
        let kek = dependency_key(&salt, &digest)?;
        let wrapped = dek
            .wrap(&kek, &ctx)
            .map_err(|e| Error::io("dual-wrap possession", e))?;
        let mut combined = Vec::with_capacity(SALT_LEN + wrapped.len());
        combined.extend_from_slice(&salt);
        combined.extend_from_slice(&wrapped);
        (Some(hex::encode(combined)), ids.to_vec())
    } else {
        (None, Vec::new())
    };

    Ok(DualWrapBody {
        object,
        master_key_wrap,
        possession_wrap,
        dependencies,
    })
}

/// Attempts to unwrap the DEK of a [`DualWrapBody`] with the participant master key.
pub fn unwrap_dual_wrap_master(
    stream_id: &str,
    object: ObjectId,
    master_key_wrap: &str,
    master: &EncryptionKey,
) -> Result<Option<EncryptionKey>> {
    let Ok(wrapped) = hex::decode(master_key_wrap) else {
        return Ok(None);
    };
    let scoped = ScopedKey::grant_body(master)?;
    let ctx = dual_wrap_master_context(stream_id, object);
    Ok(EncryptionKey::unwrap(scoped.as_encryption_key(), &ctx, &wrapped).ok())
}

/// Computes the possession-wrap prehash marker and attempts to unwrap the DEK using exact
/// dependency streams. Returns `(prehash_id, Option<dek>)`.
pub fn unwrap_dual_wrap_possession(
    stream_id: &str,
    object: ObjectId,
    dependencies: &[String],
    possession_wrap: &str,
    streams: &mut [DependencyStream],
) -> Result<(ObjectId, Option<EncryptionKey>)> {
    let bytes = hex::decode(possession_wrap)
        .map_err(|_| Error::Invalid("invalid possession wrap encoding".into()))?;
    if bytes.len() <= SALT_LEN {
        return Err(Error::Invalid("invalid possession wrap length".into()));
    }
    let salt: [u8; SALT_LEN] = bytes[..SALT_LEN]
        .try_into()
        .map_err(|_| Error::Invalid("invalid possession salt".into()))?;
    let wrapped = &bytes[SALT_LEN..];
    let ctx = dual_wrap_possession_context(stream_id, dependencies, object)?;
    let digest = prehash_dependency_streams(&salt, &ctx, streams)?;
    let marker = ObjectId::of(&digest);
    let kek = dependency_key(&salt, &digest)?;
    let dek = EncryptionKey::unwrap(&kek, &ctx, wrapped).ok();
    Ok((marker, dek))
}

/// Decrypts a dual-wrapped body into `decoded` (positioned at the start of the body payload after
/// returning), returning `(kind, metadata)`. Returns `Ok(None)` when a chunk is missing or
/// authentication fails.
pub fn decrypt_dual_wrap_body(
    shared: &SharedObjects,
    stream_id: &str,
    object: ObjectId,
    dek: &EncryptionKey,
    decoded: &mut std::fs::File,
) -> Result<Option<(crate::objects::ObjectKind, Vec<u8>)>> {
    let stream = shared.open(Visibility::Confidential, &object)?;
    match dek.decrypt_object(stream, &mut *decoded, &dual_wrap_body_context(stream_id)) {
        Ok(_) => {}
        Err(e)
            if e.get_ref()
                .and_then(|err| err.downcast_ref::<crate::objects::Error>())
                .is_some_and(|err| matches!(err, crate::objects::Error::NotFound(_))) =>
        {
            return Ok(None);
        }
        Err(e) if e.kind() == io::ErrorKind::InvalidData => {
            return Ok(None);
        }
        Err(e) => return Err(Error::io("dual-wrap decrypt", e)),
    }
    decoded
        .rewind()
        .map_err(|e| Error::io("dual-wrap rewind", e))?;
    let mut kind_byte = [0u8; 1];
    decoded
        .read_exact(&mut kind_byte)
        .map_err(|e| Error::io("dual-wrap kind", e))?;
    let kind = match kind_byte[0] {
        0 => crate::objects::ObjectKind::Blob,
        1 => crate::objects::ObjectKind::Tree,
        _ => return Err(Error::Invalid("invalid confidential snapshot kind".into())),
    };
    let mut size = [0u8; 8];
    decoded
        .read_exact(&mut size)
        .map_err(|e| Error::io("dual-wrap metadata length", e))?;
    let len = u64::from_be_bytes(size);
    if len > MAX_GRANT_METADATA {
        return Err(Error::Invalid(
            "confidential metadata exceeds size limit".into(),
        ));
    }
    let len = usize::try_from(len).map_err(|e| Error::Invalid(e.to_string()))?;
    let mut metadata = vec![0u8; len];
    decoded
        .read_exact(&mut metadata)
        .map_err(|e| Error::io("dual-wrap metadata", e))?;
    Ok(Some((kind, metadata)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_master() -> EncryptionKey {
        EncryptionKey::new(Zeroizing::new([42u8; 32]))
    }

    #[test]
    fn scoped_keys_are_cryptographically_isolated() {
        let master = test_master();
        let env_key = ScopedKey::record_envelope(&master).unwrap();
        let state_key = ScopedKey::local_state(&master).unwrap();
        let ext_a = ScopedKey::derived(&master, "ns-a", "doc-1").unwrap();
        let ext_b = ScopedKey::derived(&master, "ns-b", "doc-1").unwrap();
        assert_ne!(env_key.id(), state_key.id());
        assert_ne!(ext_a.id(), ext_b.id());

        let ct = env_key.seal(b"doc-1", b"secret").unwrap();
        assert_eq!(&*env_key.open(b"doc-1", &ct).unwrap(), b"secret");
        assert!(state_key.open(b"doc-1", &ct).is_err());
        assert!(ext_a.open(b"doc-1", &ct).is_err());
    }

    #[test]
    fn envelope_binds_entire_public_header_and_supports_deterministic_merges() {
        let master = test_master();
        let header_a = serde_json::json!({"id": "a", "line": "main", "parents": ["p1", "p2"], "dependencies": ["x"]});
        let header_b = serde_json::json!({"id": "a", "line": "main", "parents": ["p1", "p2"], "dependencies": []});
        let payload = serde_json::json!({"definition": "version = 1\nid = 'a'\n"});

        let env = Envelope::seal_merge(&master, &header_a, &payload).unwrap();
        let env2 = Envelope::seal_merge(&master, &header_a, &payload).unwrap();
        assert_eq!(env, env2, "automatic merge envelopes must converge");

        let opened: serde_json::Value = env.open(&master, &header_a).unwrap().unwrap();
        assert_eq!(opened, payload);
        assert!(
            env.open::<serde_json::Value>(&master, &header_b).is_err(),
            "tampering with dependencies in public header must fail AAD auth"
        );
    }

    #[test]
    fn confidentiality_propagation_enforces_agents_invariants() {
        // All public deps -> public allowed
        assert_eq!(
            propagate(
                Some(Visibility::Public),
                true,
                [("a", DependencyVisibility::Public)]
            ),
            Ok(Visibility::Public)
        );
        // Confidential dep -> requesting public fails
        assert!(
            propagate(
                Some(Visibility::Public),
                true,
                [
                    ("a", DependencyVisibility::Public),
                    ("b", DependencyVisibility::Confidential),
                ]
            )
            .is_err()
        );
        // Unknown dep -> requesting public fails, default becomes confidential
        assert!(
            propagate(
                Some(Visibility::Public),
                true,
                [("u", DependencyVisibility::Unknown)]
            )
            .is_err()
        );
        assert_eq!(
            propagate(None, true, [("u", DependencyVisibility::Unknown)]),
            Ok(Visibility::Confidential)
        );
        // Verify confidential vs unknown conflict metadata and reason text
        let c_err = propagate(
            Some(Visibility::Public),
            true,
            [("sec", DependencyVisibility::Confidential)],
        )
        .unwrap_err();
        assert!(c_err.confidential);
        assert_eq!(c_err.reason(), "`sec` is encrypted");
        let u_err = propagate(
            Some(Visibility::Public),
            true,
            [("unk", DependencyVisibility::Unknown)],
        )
        .unwrap_err();
        assert!(!u_err.confidential);
        assert_eq!(u_err.reason(), "`unk` has unknown storage");
        // default_encrypted = false allows public when all deps are public, rejects confidential request
        assert_eq!(
            propagate(None, false, [("pub", DependencyVisibility::Public)]),
            Ok(Visibility::Public)
        );
        assert_eq!(
            propagate(
                Some(Visibility::Public),
                false,
                [("pub", DependencyVisibility::Public)]
            ),
            Ok(Visibility::Public)
        );
        assert!(propagate(Some(Visibility::Confidential), false, []).is_err());
        assert!(propagate(None, false, [("sec", DependencyVisibility::Confidential)]).is_err());
    }

    #[test]
    fn possession_and_key_grants_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let shared = SharedObjects::at(dir.path());
        let master = test_master();

        // Key-holder grant
        let grant = publish_grant(
            &shared,
            "note",
            br#"{"meta":1}"#,
            b"secret body".as_slice(),
            GrantKeySource::MasterKey(&master),
        )
        .unwrap();
        let mut out = Vec::new();
        let (meta, digest) = open_grant(
            &shared,
            "note",
            &grant,
            GrantKeySource::MasterKey(&master),
            &mut out,
        )
        .unwrap()
        .unwrap();
        assert_eq!(meta, br#"{"meta":1}"#);
        assert_eq!(out, b"secret body");
        assert_eq!(digest, ObjectId::of(b"secret body"));

        // Wrong stream ID fails AAD authentication (guards grant_aad)
        assert!(
            open_grant(
                &shared,
                "other-stream",
                &grant,
                GrantKeySource::MasterKey(&master),
                io::sink(),
            )
            .is_err()
        );

        // Possession-based grant
        let mut deps = BTreeMap::new();
        deps.insert("in1".to_owned(), b"high-entropy-secret".as_slice());
        let dep_digest = hash_dependency_contents(&deps);
        let mut other_deps = BTreeMap::new();
        other_deps.insert("in1".to_owned(), b"different-secret".as_slice());
        let other_digest = hash_dependency_contents(&other_deps);
        assert_ne!(dep_digest.as_slice(), other_digest.as_slice());
        // Fresh salts are non-constant
        let s1 = fresh_salt().unwrap();
        let s2 = fresh_salt().unwrap();
        assert_ne!(s1, s2);
        assert_ne!(s1, [0; SALT_LEN]);
        assert_ne!(s1, [1; SALT_LEN]);
        let inputs = vec!["in1".to_owned()];
        let p_grant = publish_grant(
            &shared,
            "derived",
            br#"{"ok":true}"#,
            b"derived secret".as_slice(),
            GrantKeySource::Possession {
                inputs: &inputs,
                dependency_digest: &dep_digest,
            },
        )
        .unwrap();
        let mut p_out = Vec::new();
        let (p_meta, p_digest) = open_grant(
            &shared,
            "derived",
            &p_grant,
            GrantKeySource::Possession {
                inputs: &inputs,
                dependency_digest: &dep_digest,
            },
            &mut p_out,
        )
        .unwrap()
        .unwrap();
        assert_eq!(p_meta, br#"{"ok":true}"#);
        assert_eq!(p_out, b"derived secret");
        assert_eq!(p_digest, ObjectId::of(b"derived secret"));

        // Wrong dependency content fails authentication
        let wrong_digest = Zeroizing::new([0u8; 32]);
        assert!(
            open_grant(
                &shared,
                "derived",
                &p_grant,
                GrantKeySource::Possession {
                    inputs: &inputs,
                    dependency_digest: &wrong_digest,
                },
                io::sink(),
            )
            .is_err()
        );
    }

    #[test]
    fn production_kdf_parameters_are_enforced() {
        let params = production_kdf_params().unwrap();
        assert_eq!(params.m_cost(), 65_536);
        assert_eq!(params.t_cost(), 3);
        assert_eq!(params.p_cost(), 4);
        assert_eq!(params.output_len(), Some(32));
        let k = dependency_key_with_params(&[1; SALT_LEN], &[2; 32], params).unwrap();
        assert_eq!(k.id().as_bytes().len(), 32);
        assert_eq!(MAX_GRANT_METADATA, 4 * 1024 * 1024);
        let active = active_kdf_params().unwrap();
        assert_eq!(active.output_len(), Some(32));
        // Metadata limit enforcement (> MAX_GRANT_METADATA rejected)
        let dir = tempfile::tempdir().unwrap();
        let shared = SharedObjects::at(dir.path());
        let master = test_master();
        let huge = vec![b'a'; usize::try_from(MAX_GRANT_METADATA).unwrap() + 1];
        assert!(
            publish_grant(
                &shared,
                "huge",
                &huge,
                b"body".as_slice(),
                GrantKeySource::MasterKey(&master),
            )
            .is_err()
        );
    }
}
