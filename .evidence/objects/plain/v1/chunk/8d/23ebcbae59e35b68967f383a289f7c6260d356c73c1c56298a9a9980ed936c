//! Filesystem and TCP peers for transferring immutable records and shared objects.

mod tls;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::{self, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use evidence_ledger::fs::{atomic_write, read_bounded};
use evidence_ledger::objects::Hasher;
use evidence_ledger::{
    BranchManifest, Error, History, Ledger, MAX_RECORD, ObjectId, Part, Record, Result,
    decode_record, transfer_bytes, valid_name,
};

const MAX_PAYLOAD: usize = 16 * 1024 * 1024;
const PORT: u16 = 7467;
const LEAF: usize = 64;
const TIMEOUT: Duration = Duration::from_secs(30);

/// A connection to another participant, over the filesystem or TCP.
#[derive(Debug)]
pub struct Peer<R>(Connection<R>, Option<HashSet<Part>>);

#[derive(Debug)]
enum Connection<R> {
    Local(Ledger<R>),
    Tcp(Client),
}

impl<R: Record> Peer<R> {
    /// Connects directly to another filesystem ledger.
    pub fn local(store: Ledger<R>) -> Self {
        Self(Connection::Local(store), None)
    }

    /// Connects to a TCP peer. An omitted port defaults to 7467.
    pub fn tcp(address: &str) -> Result<Self> {
        Ok(Self(
            Connection::Tcp(Client::connect(address, false)?),
            None,
        ))
    }

    /// Connects using mutually authenticated TLS and a locally provisioned identity.
    pub fn tls(address: &str) -> Result<Self> {
        Ok(Self(Connection::Tcp(Client::connect(address, true)?), None))
    }

    /// Returns the peer's ledger directory when using the filesystem.
    pub fn local_root(&self) -> Option<&Path> {
        match &self.0 {
            Connection::Local(store) => Some(store.root()),
            Connection::Tcp(_) => None,
        }
    }

    fn guard(&self) -> Result<Option<evidence_ledger::journal::ReadLock>> {
        match &self.0 {
            Connection::Local(store) => store.read_scope(),
            Connection::Tcp(_) => Ok(None),
        }
    }

    /// Reads a shared part. The receiving object store verifies it before publication.
    pub fn get(&mut self, key: Part) -> Result<Option<Vec<u8>>> {
        let _guard = self.guard()?;
        match &mut self.0 {
            Connection::Local(store) => {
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

    fn fetch(
        &mut self,
        branch: &str,
        targets: Option<&BTreeSet<String>>,
        known: &History<R>,
    ) -> Result<History<R>> {
        let _guard = self.guard()?;
        match &mut self.0 {
            Connection::Local(store) => Ok(store.records()?.select(branch, targets)),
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
        let incoming = self.fetch(branch, targets, &History::new())?;
        let receipt = incoming.keys().copied().collect();
        history.preview(incoming);
        Ok(receipt)
    }

    /// Imports selected records parent-first and records their source. Returns the number
    /// of new records. Object content can be fetched on demand after this operation.
    pub fn fetch_into(
        &mut self,
        destination: &Ledger<R>,
        journal: &evidence_ledger::journal::Journal,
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
        let received = self.fetch(branch, targets, &known)?;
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
        let _guard = self.guard()?;
        match &mut self.0 {
            Connection::Local(store) => store.save_manifest(manifest),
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
        let _guard = self.guard()?;
        match &mut self.0 {
            Connection::Local(store) => {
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

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client").finish_non_exhaustive()
    }
}

impl Client {
    fn connect(address: &str, secure: bool) -> Result<Self> {
        let tls = if secure {
            let identity = tls::Identity::load()?
                .ok_or_else(|| tls::invalid("missing participant identity"))?;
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
        let mut prefixes = vec![String::new()];
        let mut result = BTreeMap::new();
        let mut branches = Vec::new();
        let mut different = BTreeSet::new();
        let known = known.select(branch, targets);
        let local: Vec<_> = known.keys().map(|id| (id.to_hex(), *id)).collect();
        while let Some(prefix) = prefixes.pop() {
            let local_ids = range(&local, &prefix);
            let local_hash = fingerprint(local_ids);
            send(&mut self.stream, &Request::Range(prefix.clone()))?;
            let Reply::Range {
                count,
                fingerprint: remote_hash,
                ids,
            } = reply(&mut self.stream)?
            else {
                return Err(protocol());
            };
            if count == local_ids.len() && remote_hash == local_hash {
                for (_, id) in local_ids {
                    result.insert(*id, known[id].clone());
                }
            } else if let Some(ids) = ids {
                if ids.len() != count
                    || count > LEAF
                    || ids.windows(2).any(|pair| pair[0] >= pair[1])
                    || ids.iter().any(|id| !id.to_hex().starts_with(&prefix))
                {
                    return Err(protocol());
                }
                different.extend(ids);
            } else {
                if prefix.len() >= 64 || count <= LEAF {
                    return Err(protocol());
                }
                prefixes.extend("0123456789abcdef".chars().map(|n| format!("{prefix}{n}")));
            }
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
        if branch != evidence_ledger::MAIN {
            send(&mut self.stream, &Request::Branches(branch.to_owned()))?;
            let Reply::Branches(manifests) = reply(&mut self.stream)? else {
                return Err(protocol());
            };
            for manifest in manifests {
                if manifest.name != branch {
                    return Err(protocol());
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

fn range<'a>(entries: &'a [(String, ObjectId)], prefix: &str) -> &'a [(String, ObjectId)] {
    let start = entries.partition_point(|(hex, _)| hex.as_str() < prefix);
    let end = entries[start..].partition_point(|(hex, _)| hex.starts_with(prefix));
    &entries[start..start + end]
}

fn fingerprint(entries: &[(String, ObjectId)]) -> ObjectId {
    let mut hasher = Hasher::new();
    hasher.update(b"evidence-range/v1");
    for (_, id) in entries {
        hasher.update(id.as_bytes());
    }
    hasher.finish()
}

/// Serves an initialized ledger over TCP until interrupted.
pub fn serve<R: Record + Send + Sync + 'static>(
    store: Ledger<R>,
    listen: &str,
    policy: Policy,
) -> Result<()> {
    let tls = tls::Identity::load()?
        .map(tls::Identity::server)
        .transpose()?;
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
                let mut stream: Box<dyn Socket> = if let Some(config) = tls {
                    let Ok(connection) = rustls::ServerConnection::new(config) else {
                        return;
                    };
                    Box::new(rustls::StreamOwned::new(connection, stream))
                } else {
                    Box::new(stream)
                };
                if let Err(error) = server.handle(&mut stream, address) {
                    let _ = send(&mut stream, &Reply::Error(error.to_string()));
                    tracing::debug!(%address, %error, "peer session ended");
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
    usage: Mutex<HashMap<IpAddr, u64>>,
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

    fn handle(&self, stream: &mut impl Socket, address: SocketAddr) -> Result<()> {
        send(stream, &Reply::Ready)?;
        let mut records = None;
        let mut published = None;
        let mut scoped = Vec::new();
        let mut budget = self.policy.push_bytes;
        loop {
            let Some(bytes) = frame(stream, MAX_PAYLOAD)? else {
                return Ok(());
            };
            let request: Request = serde_json::from_slice(&bytes)
                .map_err(|error| Error::io("peer protocol JSON", io::Error::from(error)))?;
            let _guard = self.store.read_scope()?;
            if records.is_none()
                && matches!(
                    request,
                    Request::Branches(_) | Request::Scope { .. } | Request::Get(_)
                )
            {
                records = Some(self.inventory()?);
            }
            match request {
                Request::Branches(branch) => {
                    let manifests = records
                        .as_ref()
                        .ok_or_else(protocol)?
                        .branches()
                        .values()
                        .filter(|m| m.name == branch)
                        .cloned()
                        .collect();
                    send(stream, &Reply::Branches(manifests))?;
                }
                Request::OfferBranch(manifest) => {
                    if !self.policy.receive || !self.policy.allows(&manifest.name, address.ip()) {
                        return Err(Error::Invalid("branch push denied".into()));
                    }
                    self.charge(address.ip(), &mut budget, bytes.len())?;
                    self.store.save_manifest(&manifest)?;
                    records = None;
                    send(stream, &Reply::Ready)?;
                }
                Request::Scope { branch, targets } => {
                    if !valid_name(&branch) {
                        return Err(protocol());
                    }
                    scoped = records
                        .as_ref()
                        .ok_or_else(protocol)?
                        .selected_ids(&branch, targets.as_ref())
                        .into_iter()
                        .map(|id| (id.to_hex(), id))
                        .collect();
                    send(stream, &Reply::Ready)?;
                }
                Request::Range(prefix) => {
                    if prefix.len() > 64 || !prefix.bytes().all(|b| b.is_ascii_hexdigit()) {
                        return Err(protocol());
                    }
                    let entries = range(&scoped, &prefix);
                    send(
                        stream,
                        &Reply::Range {
                            count: entries.len(),
                            fingerprint: fingerprint(entries),
                            ids: (entries.len() <= LEAF)
                                .then(|| entries.iter().map(|(_, id)| *id).collect()),
                        },
                    )?;
                }
                Request::Record(id) => {
                    let hex = id.to_hex();
                    if scoped.binary_search_by(|(key, _)| key.cmp(&hex)).is_ok()
                        && let Some(record) = self.store.record(id)?
                    {
                        send(stream, &Reply::Found)?;
                        send_bytes(stream, &transfer_bytes(&record)?)?;
                    } else {
                        send(stream, &Reply::Missing)?;
                    }
                }
                Request::Get(key) => {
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
                        && let Some(bytes) = objects.read(key)?
                    {
                        send(stream, &Reply::Found)?;
                        send_bytes(stream, &bytes)?;
                    } else {
                        send(stream, &Reply::Missing)?;
                    }
                }
                Request::Offer(id) => {
                    let ip = address.ip();
                    if !self.policy.receive {
                        return Err(Error::Invalid("this daemon is read-only".into()));
                    }
                    let mut objects = 0;
                    let mut charge = |size| self.charge(ip, &mut budget, size);
                    let present = self.store.record(id)?;
                    let record = if let Some(record) = present.clone() {
                        record
                    } else {
                        send(stream, &Reply::NeedRecord)?;
                        let bytes = receive_bytes(stream, MAX_RECORD)?;
                        charge(bytes.len())?;
                        decode_record(id, &bytes)?
                    };
                    if !self.policy.allows(record.links().branch, ip) {
                        if present.is_some() {
                            let complete = self
                                .store
                                .object_store()
                                .copy_from(record.objects(), |_| Ok(None))?;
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
                            "push to branch {} from {ip} is denied",
                            record.links().branch
                        )));
                    }
                    let (added, complete) = self.store.receive(&record, |key| {
                        send(stream, &Reply::Need(key))?;
                        if !receive::<bool>(stream)? {
                            return Ok(None);
                        }
                        let bytes = receive_bytes(stream, MAX_PAYLOAD)?;
                        charge(bytes.len())?;
                        objects += 1;
                        Ok(Some(bytes))
                    })?;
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

    fn charge(&self, ip: IpAddr, budget: &mut u64, size: usize) -> Result<()> {
        let size = size as u64;
        let limit = || Error::Invalid("daemon push size limit exceeded".into());
        let next_budget = budget.checked_sub(size).ok_or_else(limit)?;
        let mut usage = self.usage.lock().map_err(|_| protocol())?;
        let totals = self.store.root().join("local").join("daemon");
        let path = totals.join(ip.to_string().replace(':', "_"));
        let prev = if let Some(prev) = usage.get(&ip) {
            *prev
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
        std::fs::create_dir_all(&totals).map_err(|error| Error::io(&totals, error))?;
        atomic_write(&path, next.to_string().as_bytes())
            .map_err(|error| Error::io(&path, error))?;
        usage.insert(ip, next);
        *budget = next_budget;
        Ok(())
    }
}

/// Access rules and byte limits for TCP pushes.
#[derive(Debug)]
pub struct Policy {
    receive: bool,
    write: std::collections::BTreeMap<String, Vec<Network>>,
    push_bytes: u64,
    peer_bytes: u64,
}

#[derive(Debug)]
struct Network {
    address: IpAddr,
    prefix: u32,
}

impl Policy {
    /// Builds push policy from per-branch IP/CIDR lists and optional byte limits.
    /// The wildcard rule applies to branches with no explicit rule.
    pub fn new(
        receive: bool,
        rules: std::collections::BTreeMap<String, Vec<String>>,
        push_bytes: Option<u64>,
        peer_bytes: Option<u64>,
    ) -> Result<Self> {
        let mut write = std::collections::BTreeMap::new();
        for (branch, values) in rules {
            if branch != "*" && !valid_name(&branch) {
                return Err(Error::Config(format!("invalid daemon branch `{branch}`")));
            }
            let mut rules = Vec::new();
            for value in values {
                let (ip, prefix) = value
                    .split_once('/')
                    .map_or((value.as_str(), None), |(ip, n)| (ip, Some(n)));
                let bad = || Error::Config(format!("invalid address `{value}` in daemon.write"));
                let address: IpAddr = ip.parse().map_err(|_| bad())?;
                let bits = if address.is_ipv4() { 32 } else { 128 };
                let prefix = prefix.map_or(Ok(bits), str::parse).map_err(|_| bad())?;
                if prefix > bits {
                    return Err(bad());
                }
                rules.push(Network { address, prefix });
            }
            write.insert(branch, rules);
        }
        Ok(Self {
            receive,
            write,
            push_bytes: push_bytes.unwrap_or(256 * 1024 * 1024),
            peer_bytes: peer_bytes.unwrap_or(4 * 1024 * 1024 * 1024),
        })
    }

    fn allows(&self, branch: &str, ip: IpAddr) -> bool {
        self.write
            .get(branch)
            .or_else(|| self.write.get("*"))
            .is_some_and(|rules| {
                rules.iter().any(|rule| {
                    let (a, b, bits) = match (rule.address, ip) {
                        (IpAddr::V4(a), IpAddr::V4(b)) => {
                            (u128::from(u32::from(a)), u128::from(u32::from(b)), 32)
                        }
                        (IpAddr::V6(a), IpAddr::V6(b)) => (u128::from(a), u128::from(b), 128),
                        _ => return false,
                    };
                    rule.prefix == 0 || (a ^ b) >> (bits - rule.prefix) == 0
                })
            })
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
    let mut bytes = vec![0; size];
    stream.read_exact(&mut bytes).map_err(network)?;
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
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
mod test_record;
