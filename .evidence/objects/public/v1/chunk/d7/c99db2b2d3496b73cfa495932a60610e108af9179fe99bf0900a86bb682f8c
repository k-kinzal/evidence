//! Replaceable peer transport port and standard implementations (in-memory, local filesystem,
//! and TCP/mTLS) for synchronizing immutable ledger records and shared objects.

mod reconcile;
mod tls;

pub use reconcile::{
    LEAF, MAX_RANGE_STEPS, MAX_RECONCILE_RECORDS, MAX_TOTAL_RANGE_STEPS, RangeReconciler,
    RangeReply, honest_range_reply, range_fingerprint,
};
pub use tls::TlsIdentity;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::io::{self, Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::fs::{atomic_write, read_bounded};
use crate::{
    BranchManifest, Error, History, Ledger, MAX_RECORD, ObjectId, Part, Record, Result,
    decode_record, transfer_bytes, valid_name,
};

const MAX_PAYLOAD: usize = 16 * 1024 * 1024;
const MAX_CONTROL: usize = 4 * 1024 * 1024;
const PORT: u16 = 7467;
const TIMEOUT: Duration = Duration::from_secs(30);

/// Replaceable peer synchronization transport contract.
pub trait PeerTransport<R: Record>: fmt::Debug {
    /// Returns the peer's local ledger root when operating on the local filesystem.
    fn local_root(&self) -> Option<&Path> {
        None
    }

    /// Fetches a single shared object part (manifest or chunk).
    fn get(&mut self, key: Part) -> Result<Option<Vec<u8>>>;

    /// Fetches records for `branch` (optionally scoped to `targets`) not already in `known`.
    fn fetch(
        &mut self,
        branch: &str,
        targets: Option<&BTreeSet<String>>,
        known: &History<R>,
    ) -> Result<History<R>>;

    /// Offers an immutable branch creation manifest to the peer.
    fn offer_branch(&mut self, manifest: &BranchManifest) -> Result<()>;

    /// Offers a stored record and its available shared parts to the peer.
    fn offer(&mut self, id: ObjectId, from: &Ledger<R>) -> Result<Offer>;
}

/// A connection to another participant, over memory, the local filesystem, or TCP/mTLS.
pub struct Peer<R>(Connection<R>, Option<HashSet<Part>>);

impl<R> fmt::Debug for Peer<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Connection::Local(_) => f.write_str("Peer(Local)"),
            Connection::Memory(_) => f.write_str("Peer(Memory)"),
            Connection::Tcp(_) => f.write_str("Peer(Tcp)"),
        }
    }
}

enum Connection<R> {
    Local(Ledger<R>),
    Memory(Ledger<R>),
    Tcp(Client),
}

impl<R: Record> Peer<R> {
    /// Connects directly to another filesystem ledger.
    pub fn local(store: Ledger<R>) -> Self {
        Self(Connection::Local(store), None)
    }

    /// Connects to an in-memory ledger (zero disk/network I/O for fast testing and embedding).
    pub fn memory(store: Ledger<R>) -> Self {
        Self(Connection::Memory(store), None)
    }

    /// Connects to a TCP peer (loopback only). An omitted port defaults to 7467.
    pub fn tcp(address: &str) -> Result<Self> {
        Ok(Self(Connection::Tcp(Client::connect(address, None)?), None))
    }

    /// Connects using mutually authenticated TLS and a locally provisioned identity.
    pub fn tls(address: &str) -> Result<Self> {
        let identity =
            tls::Identity::load()?.ok_or_else(|| tls::invalid("missing participant identity"))?;
        Self::tls_with(address, identity)
    }

    /// Connects using mutually authenticated TLS with an explicitly supplied [`TlsIdentity`].
    pub fn tls_with(address: &str, identity: TlsIdentity) -> Result<Self> {
        Ok(Self(
            Connection::Tcp(Client::connect(address, Some(identity))?),
            None,
        ))
    }

    /// Connects the wire protocol over an arbitrary stream (e.g., an in-memory duplex pipe or
    /// fault-injecting channel for deterministic simulation).
    pub fn from_stream(stream: impl Read + Write + Send + 'static) -> Result<Self> {
        Ok(Self(
            Connection::Tcp(Client::from_stream(Box::new(stream))?),
            None,
        ))
    }

    /// Returns the peer's ledger directory when using the filesystem.
    pub fn local_root(&self) -> Option<&Path> {
        match &self.0 {
            Connection::Local(store) => Some(store.root()),
            Connection::Memory(_) | Connection::Tcp(_) => None,
        }
    }

    fn guard(&self) -> Result<Option<crate::journal::ReadLock>> {
        match &self.0 {
            Connection::Local(store) => store.read_scope(),
            Connection::Memory(_) | Connection::Tcp(_) => Ok(None),
        }
    }

    /// Reads a shared part. The receiving object store verifies it before publication.
    pub fn get(&mut self, key: Part) -> Result<Option<Vec<u8>>> {
        let _guard = self.guard()?;
        match &mut self.0 {
            Connection::Local(store) | Connection::Memory(store) => {
                let objects = store.object_store();
                if self.1.is_none() {
                    self.1 = Some(
                        objects
                            .published_parts(store.records()?.values().flat_map(Record::objects))?,
                    );
                }
                if self.1.as_ref().is_some_and(|parts| parts.contains(&key)) {
                    objects.read(key)
                } else {
                    Ok(None)
                }
            }
            Connection::Tcp(client) => {
                send(&mut client.stream, &Request::Get(key))?;
                match reply(&mut client.stream)? {
                    Reply::Found => receive_bytes(&mut client.stream, MAX_PAYLOAD).map(Some),
                    Reply::Missing => Ok(None),
                    _ => Err(protocol()),
                }
            }
        }
    }

    fn fetch_inner(
        &mut self,
        branch: &str,
        targets: Option<&BTreeSet<String>>,
        known: &History<R>,
    ) -> Result<History<R>> {
        let _guard = self.guard()?;
        match &mut self.0 {
            Connection::Local(store) | Connection::Memory(store) => {
                let selected = store.records()?.select(branch, targets);
                for manifest in selected.manifests.values() {
                    for (stream_id, hash) in &manifest.seed {
                        if targets.is_none() {
                            if selected
                                .get(hash)
                                .is_none_or(|rec| rec.links().id != stream_id)
                            {
                                return Err(Error::Invalid("invalid branch seed".into()));
                            }
                        } else if selected
                            .get(hash)
                            .is_some_and(|rec| rec.links().id != stream_id)
                        {
                            return Err(Error::Invalid("invalid branch seed".into()));
                        }
                    }
                }
                Ok(selected)
            }
            Connection::Tcp(client) => client.fetch(branch, targets, known),
        }
    }

    /// Extends an in-memory preview with the peer's scoped records, without storing receipts or objects.
    pub fn preview(
        &mut self,
        history: &mut History<R>,
        branch: &str,
        targets: Option<&BTreeSet<String>>,
    ) -> Result<BTreeSet<ObjectId>> {
        let incoming = self.fetch_inner(branch, targets, &History::new())?;
        let receipt = incoming.keys().copied().collect();
        history.preview(incoming);
        Ok(receipt)
    }

    /// Imports selected records parent-first and records their source. Returns the number
    /// of new records. Object content can be fetched on demand after this operation.
    pub fn fetch_into(
        &mut self,
        destination: &Ledger<R>,
        journal: &crate::journal::Journal,
        history: &mut History<R>,
        source: &str,
        branch: &str,
        targets: Option<&BTreeSet<String>>,
    ) -> Result<usize> {
        if !valid_name(source) {
            return Err(Error::Invalid(format!("invalid peer name `{source}`")));
        }
        let known = if matches!(&self.0, Connection::Tcp(_)) {
            destination.received(history, source)?
        } else {
            History::new()
        };
        let received = self.fetch_inner(branch, targets, &known)?;
        let mut candidate = history.clone();
        let mut tx = journal.begin("fetch")?;
        let added = destination.stage_import(&mut candidate, source, received, &mut tx)?;
        if !tx.is_empty() {
            tx.commit()?;
        }
        *history = candidate;
        Ok(added)
    }

    /// Sends the immutable branch seed after the selected history.
    pub fn offer_branch(&mut self, manifest: &BranchManifest) -> Result<()> {
        match &mut self.0 {
            Connection::Local(store) | Connection::Memory(store) => store.save_manifest(manifest),
            Connection::Tcp(client) => {
                send(&mut client.stream, &Request::OfferBranch(manifest.clone()))?;
                if matches!(reply(&mut client.stream)?, Reply::Ready) {
                    Ok(())
                } else {
                    Err(protocol())
                }
            }
        }
    }

    /// Offers a stored record and the shareable content available in the source ledger.
    pub fn offer(&mut self, id: ObjectId, from: &Ledger<R>) -> Result<Offer> {
        self.1 = None;
        let record = from
            .record(id)?
            .ok_or_else(|| Error::Invalid(format!("missing record {id}")))?;
        match &mut self.0 {
            Connection::Local(store) | Connection::Memory(store) => {
                let mut objects = 0;
                let source = from.object_store();
                let (added, complete) = store.receive(&record, |part| {
                    let value = source.read(part)?;
                    objects += usize::from(value.is_some());
                    Ok(value)
                })?;
                Ok(Offer {
                    added,
                    objects,
                    complete,
                })
            }
            Connection::Tcp(client) => client.offer(id, &record, from),
        }
    }
}

impl<R: Record> PeerTransport<R> for Peer<R> {
    fn local_root(&self) -> Option<&Path> {
        Peer::local_root(self)
    }

    fn get(&mut self, key: Part) -> Result<Option<Vec<u8>>> {
        Peer::get(self, key)
    }

    fn fetch(
        &mut self,
        branch: &str,
        targets: Option<&BTreeSet<String>>,
        known: &History<R>,
    ) -> Result<History<R>> {
        self.fetch_inner(branch, targets, known)
    }

    fn offer_branch(&mut self, manifest: &BranchManifest) -> Result<()> {
        Peer::offer_branch(self, manifest)
    }

    fn offer(&mut self, id: ObjectId, from: &Ledger<R>) -> Result<Offer> {
        Peer::offer(self, id, from)
    }
}

#[derive(Debug, Serialize, Deserialize)]
enum Request {
    Scope {
        branch: String,
        targets: Option<BTreeSet<String>>,
    },
    Branches(String),
    OfferBranch(BranchManifest),
    Range(String),
    Record(ObjectId),
    Get(Part),
    Offer(ObjectId),
}

#[derive(Debug, Serialize, Deserialize)]
enum Reply {
    Branches(Vec<BranchManifest>),
    Ready,
    Range {
        count: usize,
        fingerprint: ObjectId,
        ids: Option<Vec<ObjectId>>,
    },
    Found,
    Missing,
    NeedRecord,
    Need(Part),
    Accepted(Offer),
    Error(String),
}

/// Outcome of a record offer to a peer.
#[derive(Debug, Serialize, Deserialize)]
pub struct Offer {
    /// Whether the peer added a record.
    pub added: bool,
    /// Number of parts transferred.
    pub objects: usize,
    /// Whether all referenced shared content is available to the peer.
    pub complete: bool,
}

trait Socket: Read + Write + Send {}
impl<T: Read + Write + Send> Socket for T {}

struct Client {
    stream: Box<dyn Socket>,
}

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Client").finish_non_exhaustive()
    }
}

impl Client {
    fn from_stream(mut stream: Box<dyn Socket>) -> Result<Self> {
        if !matches!(reply(&mut stream)?, Reply::Ready) {
            return Err(protocol());
        }
        Ok(Self { stream })
    }

    fn connect(address: &str, identity: Option<TlsIdentity>) -> Result<Self> {
        let secure = identity.is_some();
        let tls = if let Some(identity) = identity {
            let url = url::Url::parse(&format!("tls://{address}")).map_err(tls::invalid)?;
            let host = url
                .host_str()
                .ok_or_else(protocol)?
                .trim_matches(['[', ']'])
                .to_owned();
            Some((
                identity.client()?,
                rustls::pki_types::ServerName::try_from(host).map_err(tls::invalid)?,
            ))
        } else {
            None
        };
        let address = if !address.contains(':') || address.ends_with(']') {
            format!("{address}:{PORT}")
        } else {
            address.to_owned()
        };
        let mut last = None;
        for addr in address.to_socket_addrs().map_err(network)? {
            if !secure && !addr.ip().is_loopback() {
                return Err(tls::invalid("use tls:// for non-loopback peers"));
            }
            match TcpStream::connect_timeout(&addr, TIMEOUT) {
                Ok(stream) => {
                    configure(&stream)?;
                    let mut stream: Box<dyn Socket> = if let Some((config, name)) = &tls {
                        Box::new(rustls::StreamOwned::new(
                            rustls::ClientConnection::new(config.clone(), name.clone())
                                .map_err(tls::invalid)?,
                            stream,
                        ))
                    } else {
                        Box::new(stream)
                    };
                    if !matches!(reply(&mut stream)?, Reply::Ready) {
                        return Err(protocol());
                    }
                    return Ok(Self { stream });
                }
                Err(error) => last = Some(error),
            }
        }
        Err(network(last.unwrap_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, address)
        })))
    }

    fn fetch<R: Record>(
        &mut self,
        branch: &str,
        targets: Option<&BTreeSet<String>>,
        known: &History<R>,
    ) -> Result<History<R>> {
        send(
            &mut self.stream,
            &Request::Scope {
                branch: branch.to_owned(),
                targets: targets.cloned(),
            },
        )?;
        if !matches!(reply(&mut self.stream)?, Reply::Ready) {
            return Err(protocol());
        }
        let mut result = BTreeMap::new();
        let mut branches = Vec::new();
        let known = known.select(branch, targets);
        let mut reconciler = RangeReconciler::new(known.keys().copied());
        while let Some(prefix) = reconciler.next_prefix().map(str::to_owned) {
            send(&mut self.stream, &Request::Range(prefix))?;
            let Reply::Range {
                count,
                fingerprint,
                ids,
            } = reply(&mut self.stream)?
            else {
                return Err(protocol());
            };
            reconciler.step(RangeReply {
                count,
                fingerprint,
                ids,
            })?;
        }
        let (matched_local, different) = reconciler.finish()?;
        for id in matched_local {
            result.insert(id, known[&id].clone());
        }
        for id in different {
            let record = if let Some(record) = known.get(&id) {
                record.clone()
            } else {
                send(&mut self.stream, &Request::Record(id))?;
                if !matches!(reply(&mut self.stream)?, Reply::Found) {
                    return Err(protocol());
                }
                decode_record(id, &receive_bytes(&mut self.stream, MAX_RECORD)?)?
            };
            result.insert(id, record);
        }
        if branch != crate::MAIN {
            send(&mut self.stream, &Request::Branches(branch.to_owned()))?;
            let Reply::Branches(manifests) = reply(&mut self.stream)? else {
                return Err(protocol());
            };
            for manifest in manifests {
                if manifest.name != branch {
                    return Err(protocol());
                }
                for (stream_id, hash) in &manifest.seed {
                    if targets.is_none() {
                        // Full-branch fetch requires causal closure of every branch seed inside the
                        // fetched inventory (`ManifestClosed`), matching Push/OfferBranch admission.
                        if result
                            .get(hash)
                            .is_none_or(|rec| rec.links().id != stream_id)
                        {
                            return Err(protocol());
                        }
                    } else if result
                        .get(hash)
                        .is_some_and(|rec| rec.links().id != stream_id)
                    {
                        return Err(protocol());
                    }
                }
                branches.push(manifest);
            }
        }
        History::inventory(result, branches)
    }

    fn offer<R: Record>(&mut self, id: ObjectId, record: &R, from: &Ledger<R>) -> Result<Offer> {
        send(&mut self.stream, &Request::Offer(id))?;
        let objects = from.object_store();
        loop {
            match reply(&mut self.stream)? {
                Reply::NeedRecord => send_bytes(&mut self.stream, &transfer_bytes(record)?)?,
                Reply::Need(key) => {
                    let bytes = objects.read(key)?;
                    send(&mut self.stream, &bytes.is_some())?;
                    if let Some(bytes) = bytes {
                        send_bytes(&mut self.stream, &bytes)?;
                    }
                }
                Reply::Accepted(result) => return Ok(result),
                _ => return Err(protocol()),
            }
        }
    }
}

/// Authenticated identity of a connected peer session.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PeerIdentity {
    ip: IpAddr,
    cert: Option<ObjectId>,
}

impl PeerIdentity {
    /// Creates a peer identity with an IP address and optional TLS certificate SHA-256 fingerprint.
    pub const fn new(ip: IpAddr, cert: Option<ObjectId>) -> Self {
        Self { ip, cert }
    }

    /// Creates a loopback peer identity without a TLS client certificate.
    pub const fn loopback() -> Self {
        Self {
            ip: IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
            cert: None,
        }
    }

    fn quota_key(&self) -> String {
        match self.cert {
            Some(cert) => format!("cert_{}", cert.to_hex()),
            None => self.ip.to_string().replace(':', "_"),
        }
    }

    fn label(&self) -> String {
        match self.cert {
            Some(cert) => cert.to_string(),
            None => self.ip.to_string(),
        }
    }
}

/// Stateful wire-protocol server handle for serving a [`Ledger`] over arbitrary streams.
///
/// Shares per-principal quota accounting and inventory caching across sessions.
#[derive(Debug)]
pub struct PeerServer<R>(Server<R>);

impl<R: Record> PeerServer<R> {
    /// Creates a protocol server wrapping `store` with access and quota `policy`.
    pub fn new(store: Ledger<R>, policy: Policy) -> Self {
        Self(Server {
            store,
            policy,
            usage: Mutex::new(HashMap::new()),
            inventory: Mutex::new(None),
        })
    }

    /// Serves one wire-protocol session over `stream` for `peer`, sending an error frame on failure.
    pub fn handle_stream(
        &self,
        stream: &mut (impl Read + Write + Send),
        peer: &PeerIdentity,
    ) -> Result<()> {
        if let Err(error) = self.0.handle(stream, peer) {
            let _ = send(stream, &Reply::Error(error.to_string()));
            return Err(error);
        }
        Ok(())
    }
}

/// Serves an initialized ledger over TCP/mTLS until interrupted, loading optional TLS
/// configuration from `EVIDENCE_TLS_CA`, `EVIDENCE_TLS_CERT`, and `EVIDENCE_TLS_KEY`.
pub fn serve<R: Record + Send + Sync + 'static>(
    store: Ledger<R>,
    listen: &str,
    policy: Policy,
) -> Result<()> {
    let tls = tls::Identity::load()?;
    serve_with_tls(store, listen, policy, tls)
}

/// Serves an initialized ledger over TCP/mTLS using an explicitly supplied optional [`TlsIdentity`].
pub fn serve_with_tls<R: Record + Send + Sync + 'static>(
    store: Ledger<R>,
    listen: &str,
    policy: Policy,
    identity: Option<TlsIdentity>,
) -> Result<()> {
    let tls = identity.map(tls::Identity::server).transpose()?;
    let listener = TcpListener::bind(listen).map_err(network)?;
    if tls.is_none() && !listener.local_addr().map_err(network)?.ip().is_loopback() {
        return Err(tls::invalid(
            "a non-loopback listener requires a participant identity",
        ));
    }
    let server = Arc::new(Server {
        store,
        policy,
        usage: Mutex::new(HashMap::new()),
        inventory: Mutex::new(None),
    });
    let slots = Arc::new(());
    tracing::info!("listening on {}", listener.local_addr().map_err(network)?);
    for conn in listener.incoming() {
        let mut stream = match conn {
            Ok(stream) => stream,
            Err(error) => {
                tracing::warn!(%error, "could not accept peer connection");
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
        };
        if Arc::strong_count(&slots) > 32 {
            if tls.is_none() {
                let _ = send(
                    &mut stream,
                    &Reply::Error("peer connection limit reached; retry later".into()),
                );
            }
            continue;
        }
        let Ok(address) = stream.peer_addr() else {
            continue;
        };
        let server = Arc::clone(&server);
        let slot = Arc::clone(&slots);
        let tls = tls.clone();
        let worker = std::thread::Builder::new()
            .name("peer session".into())
            .spawn(move || {
                if configure(&stream).is_err() {
                    return;
                }
                if let Some(config) = tls {
                    let Ok(mut connection) = rustls::ServerConnection::new(config) else {
                        return;
                    };
                    while connection.is_handshaking() {
                        if connection.complete_io(&mut stream).is_err() {
                            return;
                        }
                    }
                    let cert = tls::peer_fingerprint(&connection);
                    let identity = PeerIdentity {
                        ip: address.ip(),
                        cert,
                    };
                    let mut tls_stream = rustls::StreamOwned::new(connection, stream);
                    if let Err(error) = server.handle(&mut tls_stream, &identity) {
                        let _ = send(&mut tls_stream, &Reply::Error(error.to_string()));
                        tracing::debug!(%address, %error, "peer session ended");
                    }
                } else {
                    let identity = PeerIdentity {
                        ip: address.ip(),
                        cert: None,
                    };
                    if let Err(error) = server.handle(&mut stream, &identity) {
                        let _ = send(&mut stream, &Reply::Error(error.to_string()));
                        tracing::debug!(%address, %error, "peer session ended");
                    }
                }
                drop(slot);
            });
        if let Err(error) = worker {
            tracing::warn!(%error, "could not start peer session");
        }
    }
    Ok(())
}

#[derive(Debug)]
struct Server<R> {
    store: Ledger<R>,
    policy: Policy,
    usage: Mutex<HashMap<String, u64>>,
    inventory: Mutex<Option<(ObjectId, Arc<History<R>>)>>,
}

impl<R: Record> Server<R> {
    fn inventory(&self) -> Result<Arc<History<R>>> {
        let identity = self.store.inventory_id()?;
        let mut cache = self
            .inventory
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((cached, records)) = cache.as_ref()
            && *cached == identity
        {
            return Ok(Arc::clone(records));
        }
        let records = Arc::new(self.store.records()?);
        *cache = Some((identity, Arc::clone(&records)));
        Ok(records)
    }

    fn handle(&self, stream: &mut impl Socket, peer: &PeerIdentity) -> Result<()> {
        if !self.policy.allows_read(peer) {
            return Err(Error::Invalid(format!(
                "read access for {} is denied",
                peer.label()
            )));
        }
        send(stream, &Reply::Ready)?;
        let mut records = None;
        let mut published = None;
        let mut scoped = Vec::new();
        let mut budget = self.policy.push_bytes;
        loop {
            let Some(bytes) = frame(stream, MAX_CONTROL)? else {
                return Ok(());
            };
            let request: Request = serde_json::from_slice(&bytes)
                .map_err(|error| Error::io("peer protocol JSON", io::Error::from(error)))?;
            match request {
                Request::Branches(branch) => {
                    let guard = self.store.read_scope()?;
                    if records.is_none() {
                        records = Some(self.inventory()?);
                    }
                    let manifests = records
                        .as_ref()
                        .ok_or_else(protocol)?
                        .branches()
                        .values()
                        .filter(|m| m.name == branch)
                        .cloned()
                        .collect();
                    drop(guard);
                    send(stream, &Reply::Branches(manifests))?;
                }
                Request::OfferBranch(manifest) => {
                    if !self.policy.receive || !self.policy.allows_write(&manifest.name, peer) {
                        return Err(Error::Invalid("branch push denied".into()));
                    }
                    self.charge(peer, &mut budget, bytes.len())?;
                    self.store.save_manifest(&manifest)?;
                    records = None;
                    send(stream, &Reply::Ready)?;
                }
                Request::Scope { branch, targets } => {
                    if !valid_name(&branch) {
                        return Err(protocol());
                    }
                    let guard = self.store.read_scope()?;
                    if records.is_none() {
                        records = Some(self.inventory()?);
                    }
                    scoped = records
                        .as_ref()
                        .ok_or_else(protocol)?
                        .selected_ids(&branch, targets.as_ref())
                        .into_iter()
                        .map(|id| (id.to_hex(), id))
                        .collect();
                    drop(guard);
                    send(stream, &Reply::Ready)?;
                }
                Request::Range(prefix) => {
                    if prefix.len() > 64 || !prefix.bytes().all(|b| b.is_ascii_hexdigit()) {
                        return Err(protocol());
                    }
                    let reply_range = honest_range_reply(&scoped, &prefix);
                    send(
                        stream,
                        &Reply::Range {
                            count: reply_range.count,
                            fingerprint: reply_range.fingerprint,
                            ids: reply_range.ids,
                        },
                    )?;
                }
                Request::Record(id) => {
                    let hex = id.to_hex();
                    let found = {
                        let _guard = self.store.read_scope()?;
                        if scoped.binary_search_by(|(key, _)| key.cmp(&hex)).is_ok() {
                            self.store
                                .record(id)?
                                .map(|r| transfer_bytes(&r))
                                .transpose()?
                        } else {
                            None
                        }
                    };
                    if let Some(wire) = found {
                        send(stream, &Reply::Found)?;
                        send_bytes(stream, &wire)?;
                    } else {
                        send(stream, &Reply::Missing)?;
                    }
                }
                Request::Get(key) => {
                    let found = {
                        let _guard = self.store.read_scope()?;
                        if records.is_none() {
                            records = Some(self.inventory()?);
                        }
                        let objects = self.store.object_store();
                        if published.is_none() {
                            published = Some(
                                objects.published_parts(
                                    records
                                        .as_ref()
                                        .ok_or_else(protocol)?
                                        .values()
                                        .flat_map(Record::objects),
                                )?,
                            );
                        }
                        if published
                            .as_ref()
                            .is_some_and(|allowed| allowed.contains(&key))
                        {
                            objects.read(key)?
                        } else {
                            None
                        }
                    };
                    if let Some(bytes) = found {
                        send(stream, &Reply::Found)?;
                        send_bytes(stream, &bytes)?;
                    } else {
                        send(stream, &Reply::Missing)?;
                    }
                }
                Request::Offer(id) => {
                    if !self.policy.receive {
                        return Err(Error::Invalid("this daemon is read-only".into()));
                    }
                    // Receive record and object parts OUTSIDE any repository lock so slow clients
                    // cannot starve local worktree writers.
                    let present = {
                        let _guard = self.store.read_scope()?;
                        self.store.record(id)?
                    };
                    let record = if let Some(record) = present.clone() {
                        record
                    } else {
                        send(stream, &Reply::NeedRecord)?;
                        let bytes = receive_bytes(stream, MAX_RECORD)?;
                        self.charge(peer, &mut budget, bytes.len())?;
                        decode_record(id, &bytes)?
                    };
                    if !self.policy.allows_write(record.links().branch, peer) {
                        if present.is_some() {
                            let complete = {
                                let _guard = self.store.read_scope()?;
                                self.store
                                    .object_store()
                                    .copy_from(record.objects(), |_| Ok(None))?
                            };
                            send(
                                stream,
                                &Reply::Accepted(Offer {
                                    added: false,
                                    objects: 0,
                                    complete,
                                }),
                            )?;
                            continue;
                        }
                        return Err(Error::Invalid(format!(
                            "push to branch {} from {} is denied",
                            record.links().branch,
                            peer.label()
                        )));
                    }
                    // Stage missing parts in an isolated overlay without holding any lock.
                    let _staging_dir;
                    let staged_store = if self.store.is_in_memory() {
                        _staging_dir = None;
                        self.store.object_store().overlay_memory()
                    } else {
                        let dir =
                            tempfile::tempdir().map_err(|e| Error::io(self.store.root(), e))?;
                        let overlay = self.store.object_store().overlay(dir.path().to_owned());
                        _staging_dir = Some(dir);
                        overlay
                    };
                    let mut staged_parts = Vec::new();
                    let mut objects = 0;
                    let _ = staged_store.copy_from(record.objects(), |key| {
                        send(stream, &Reply::Need(key))?;
                        if !receive::<bool>(stream)? {
                            return Ok(None);
                        }
                        let bytes = receive_bytes(stream, MAX_PAYLOAD)?;
                        self.charge(peer, &mut budget, bytes.len())?;
                        objects += 1;
                        staged_parts.push((key, bytes.clone()));
                        Ok(Some(bytes))
                    })?;
                    let (added, complete) =
                        self.store.commit_received_parts(&record, &staged_parts)?;
                    records = None;
                    published = None;
                    send(
                        stream,
                        &Reply::Accepted(Offer {
                            added,
                            objects,
                            complete,
                        }),
                    )?;
                }
            }
        }
    }

    fn charge(&self, peer: &PeerIdentity, budget: &mut u64, size: usize) -> Result<()> {
        let size = size as u64;
        let limit = || Error::Invalid("daemon push size limit exceeded".into());
        let next_budget = budget.checked_sub(size).ok_or_else(limit)?;
        let mut usage = self.usage.lock().map_err(|_| protocol())?;
        let key = peer.quota_key();
        let totals = self.store.root().join("local").join("daemon");
        let path = totals.join(&key);
        let prev = if let Some(prev) = usage.get(&key) {
            *prev
        } else if self.store.is_in_memory() {
            0
        } else {
            read_bounded(&path, 32)?.map_or(Ok(0), |bytes| {
                std::str::from_utf8(&bytes)
                    .ok()
                    .and_then(|s| s.parse().ok())
                    .ok_or_else(protocol)
            })?
        };
        let next = prev
            .checked_add(size)
            .filter(|n| *n <= self.policy.peer_bytes)
            .ok_or_else(limit)?;
        if !self.store.is_in_memory() {
            std::fs::create_dir_all(&totals).map_err(|error| Error::io(&totals, error))?;
            atomic_write(&path, next.to_string().as_bytes())
                .map_err(|error| Error::io(&path, error))?;
        }
        usage.insert(key, next);
        *budget = next_budget;
        Ok(())
    }
}

/// Access rules and byte limits for TCP/mTLS peers.
#[derive(Debug, Clone)]
pub struct Policy {
    receive: bool,
    read: Vec<PrincipalRule>,
    write: BTreeMap<String, Vec<PrincipalRule>>,
    push_bytes: u64,
    peer_bytes: u64,
}

#[derive(Debug, Clone)]
enum PrincipalRule {
    Loopback,
    Cert(ObjectId),
    Network { address: IpAddr, prefix: u32 },
}

impl PrincipalRule {
    fn parse(value: &str) -> Result<Self> {
        if value == "loopback" {
            return Ok(Self::Loopback);
        }
        if value.starts_with("sha256:") {
            let id = value
                .parse::<ObjectId>()
                .map_err(|_| Error::Config(format!("invalid certificate fingerprint `{value}`")))?;
            return Ok(Self::Cert(id));
        }
        let (ip, prefix) = value
            .split_once('/')
            .map_or((value, None), |(ip, n)| (ip, Some(n)));
        let bad = || Error::Config(format!("invalid peer rule `{value}`"));
        let address: IpAddr = ip.parse().map_err(|_| bad())?;
        let bits = if address.is_ipv4() { 32 } else { 128 };
        let prefix = prefix.map_or(Ok(bits), str::parse).map_err(|_| bad())?;
        if prefix > bits {
            return Err(bad());
        }
        Ok(Self::Network { address, prefix })
    }

    fn matches(&self, peer: &PeerIdentity) -> bool {
        match self {
            Self::Loopback => peer.ip.is_loopback(),
            Self::Cert(expected) => peer.cert == Some(*expected),
            Self::Network { address, prefix } => {
                let (a, b, bits) = match (*address, peer.ip) {
                    (IpAddr::V4(a), IpAddr::V4(b)) => {
                        (u128::from(u32::from(a)), u128::from(u32::from(b)), 32)
                    }
                    (IpAddr::V6(a), IpAddr::V6(b)) => (u128::from(a), u128::from(b), 128),
                    _ => return false,
                };
                *prefix == 0 || (a ^ b) >> (bits - *prefix) == 0
            }
        }
    }
}

impl Policy {
    /// Builds peer policy from per-branch principal rules (`sha256:...` cert fingerprints,
    /// `loopback`, or IP/CIDR) and optional byte limits.
    pub fn new(
        receive: bool,
        rules: BTreeMap<String, Vec<String>>,
        push_bytes: Option<u64>,
        peer_bytes: Option<u64>,
    ) -> Result<Self> {
        let mut write = BTreeMap::new();
        for (branch, values) in rules {
            if branch != "*" && !valid_name(&branch) {
                return Err(Error::Config(format!("invalid daemon branch `{branch}`")));
            }
            let parsed = values
                .iter()
                .map(|v| PrincipalRule::parse(v))
                .collect::<Result<Vec<_>>>()?;
            write.insert(branch, parsed);
        }
        Ok(Self {
            receive,
            read: Vec::new(),
            write,
            push_bytes: push_bytes.unwrap_or(256 * 1024 * 1024),
            peer_bytes: peer_bytes.unwrap_or(4 * 1024 * 1024 * 1024),
        })
    }

    /// Restricts read access to the listed principal rules (`sha256:...`, `loopback`, or IP/CIDR).
    pub fn with_read_allow(mut self, rules: &[String]) -> Result<Self> {
        self.read = rules
            .iter()
            .map(|v| PrincipalRule::parse(v))
            .collect::<Result<Vec<_>>>()?;
        Ok(self)
    }

    fn allows_read(&self, peer: &PeerIdentity) -> bool {
        self.read.is_empty() || self.read.iter().any(|rule| rule.matches(peer))
    }

    fn allows_write(&self, branch: &str, peer: &PeerIdentity) -> bool {
        self.write
            .get(branch)
            .or_else(|| self.write.get("*"))
            .is_some_and(|rules| rules.iter().any(|rule| rule.matches(peer)))
    }
}

fn configure(stream: &TcpStream) -> Result<()> {
    stream.set_read_timeout(Some(TIMEOUT)).map_err(network)?;
    stream.set_write_timeout(Some(TIMEOUT)).map_err(network)?;
    stream.set_nodelay(true).map_err(network)
}

fn send(stream: &mut impl Write, message: &impl Serialize) -> Result<()> {
    send_bytes(
        stream,
        &serde_json::to_vec(message)
            .map_err(|error| Error::io("peer protocol JSON", io::Error::from(error)))?,
    )
}

fn send_bytes(stream: &mut impl Write, bytes: &[u8]) -> Result<()> {
    if bytes.len() > MAX_PAYLOAD {
        return Err(protocol());
    }
    let size = u32::try_from(bytes.len()).map_err(|_| protocol())?;
    stream.write_all(&size.to_be_bytes()).map_err(network)?;
    stream.write_all(bytes).map_err(network)
}

fn frame(stream: &mut impl Read, limit: usize) -> Result<Option<Vec<u8>>> {
    let mut size = [0; 4];
    if stream.read(&mut size[..1]).map_err(network)? == 0 {
        return Ok(None);
    }
    stream.read_exact(&mut size[1..]).map_err(network)?;
    let size = u32::from_be_bytes(size) as usize;
    if size > limit {
        return Err(protocol());
    }
    // Allocate incrementally rather than reserving up to 16 MiB from an unauthenticated 4-byte header.
    let mut bytes = Vec::with_capacity(size.min(64 * 1024));
    stream
        .by_ref()
        .take(size as u64)
        .read_to_end(&mut bytes)
        .map_err(network)?;
    if bytes.len() != size {
        return Err(network(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "truncated peer protocol frame",
        )));
    }
    Ok(Some(bytes))
}

fn receive_bytes(stream: &mut impl Read, limit: usize) -> Result<Vec<u8>> {
    frame(stream, limit)?.ok_or_else(protocol)
}

fn receive<T: DeserializeOwned>(stream: &mut impl Read) -> Result<T> {
    serde_json::from_slice(&receive_bytes(stream, MAX_PAYLOAD)?)
        .map_err(|error| Error::io("peer protocol JSON", io::Error::from(error)))
}

fn reply(stream: &mut impl Read) -> Result<Reply> {
    match receive(stream)? {
        Reply::Error(message) => Err(Error::Invalid(format!("peer: {message}"))),
        reply => Ok(reply),
    }
}

fn protocol() -> Error {
    Error::Invalid("invalid peer protocol message".into())
}

fn network(error: io::Error) -> Error {
    Error::io(PathBuf::from("TCP peer"), error)
}

#[cfg(test)]
mod tests;
