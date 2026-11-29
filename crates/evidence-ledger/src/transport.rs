//! Filesystem and TCP peers for transferring immutable records and shared objects.

use std::collections::{BTreeSet, HashMap};
use std::io::{self, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::fs::{atomic_write, read_bounded};
use crate::objects::Hasher;
use crate::record::invalid_json;
use crate::{
    Error, History, Ledger, MAX_RECORD, ObjectId, Part, Record, Result, decode_record,
    encode_record, valid_name,
};

const MAX_PAYLOAD: usize = 16 * 1024 * 1024;
const PORT: u16 = 7467;
const LEAF: usize = 64;
const TIMEOUT: Duration = Duration::from_secs(30);

/// A connection to another participant, over the filesystem or TCP.
#[derive(Debug)]
pub struct Peer<R>(Connection<R>);

#[derive(Debug)]
enum Connection<R> {
    Local(Ledger<R>),
    Tcp(Client),
}

impl<R: Record> Peer<R> {
    /// Connects directly to another filesystem ledger.
    pub fn local(store: Ledger<R>) -> Self {
        Self(Connection::Local(store))
    }

    /// Connects to a TCP peer. An omitted port defaults to 7467.
    pub fn tcp(address: &str) -> Result<Self> {
        Ok(Self(Connection::Tcp(Client::connect(address)?)))
    }

    /// Returns the peer's ledger directory when using the filesystem.
    pub fn local_root(&self) -> Option<&Path> {
        match &self.0 {
            Connection::Local(store) => Some(store.root()),
            Connection::Tcp(_) => None,
        }
    }

    /// Reads a shared part. The receiving object store verifies it before publication.
    pub fn get(&mut self, key: Part) -> Result<Option<Vec<u8>>> {
        match &mut self.0 {
            Connection::Local(store) => store.object_store().read(key),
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
        match &mut self.0 {
            Connection::Local(store) => Ok(store.records()?.select(branch, targets)),
            Connection::Tcp(client) => client.fetch(branch, targets, known),
        }
    }

    /// Imports selected records parent-first and records their source. Returns the number
    /// of new records. Object content can be fetched on demand after this operation.
    pub fn fetch_into(
        &mut self,
        destination: &Ledger<R>,
        history: &mut History<R>,
        source: &str,
        branch: &str,
        targets: Option<&BTreeSet<String>>,
    ) -> Result<usize> {
        if !valid_name(source) {
            return Err(Error::Invalid(format!("invalid peer name `{source}`")));
        }
        destination.check_source(history)?;
        // Only the TCP range exchange needs the inventory of records received before.
        let known = if matches!(&self.0, Connection::Tcp(_)) {
            History {
                source: None,
                records: history
                    .iter()
                    .filter(|(id, _)| destination.has_receipt(source, **id))
                    .map(|(&id, record)| (id, record.clone()))
                    .collect(),
            }
        } else {
            History::new()
        };
        let mut received = self.fetch(branch, targets, &known)?;
        let mut added = 0;
        for id in received.parent_first() {
            if !history.contains_key(&id)
                && let Some(record) = received.records.remove(&id)
            {
                destination.append(history, record)?;
                added += 1;
            }
            destination.mark(source, id)?;
        }
        Ok(added)
    }

    /// Offers a stored record and the shareable content available in the source ledger.
    pub fn offer(&mut self, id: ObjectId, from: &Ledger<R>) -> Result<Offer> {
        let record = from
            .record(id)?
            .ok_or_else(|| Error::Invalid(format!("missing record {id}")))?;
        match &mut self.0 {
            Connection::Local(store) => {
                let history = store.parents_of(&record)?;
                history.validate_edges(id, &record)?;
                let mut objects = 0;
                let source = from.object_store();
                let complete = store.object_store().copy_from(record.objects(), |part| {
                    let value = source.read(part)?;
                    objects += usize::from(value.is_some());
                    Ok(value)
                })?;
                let added = store.persist(id, &encode_record(&record)?, &record, &history)?;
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
    Range(String),
    Record(ObjectId),
    Get(Part),
    Offer(ObjectId),
}

#[derive(Debug, Serialize, Deserialize)]
enum Reply {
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

#[derive(Debug)]
struct Client {
    stream: TcpStream,
}

impl Client {
    fn connect(address: &str) -> Result<Self> {
        let address = if !address.contains(':') || address.ends_with(']') {
            format!("{address}:{PORT}")
        } else {
            address.to_owned()
        };
        let mut last = None;
        for addr in address.to_socket_addrs().map_err(network)? {
            match TcpStream::connect_timeout(&addr, TIMEOUT) {
                Ok(stream) => {
                    configure(&stream)?;
                    if !matches!(reply(&mut &stream)?, Reply::Ready) {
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
        let mut result = History::new();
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
                    result.records.insert(*id, known[id].clone());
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
            result.records.insert(id, record);
        }
        result.validate()?;
        Ok(result)
    }

    fn offer<R: Record>(&mut self, id: ObjectId, record: &R, from: &Ledger<R>) -> Result<Offer> {
        send(&mut self.stream, &Request::Offer(id))?;
        let objects = from.object_store();
        loop {
            match reply(&mut self.stream)? {
                Reply::NeedRecord => send_bytes(&mut self.stream, &encode_record(record)?)?,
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
pub fn serve<R: Record + Send + 'static>(
    store: Ledger<R>,
    listen: &str,
    policy: Policy,
) -> Result<()> {
    let listener = TcpListener::bind(listen).map_err(network)?;
    let server = Arc::new(Server {
        store,
        policy,
        usage: Mutex::new(HashMap::new()),
    });
    let slots = Arc::new(());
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
            let _ = send(
                &mut stream,
                &Reply::Error("peer connection limit reached; retry later".into()),
            );
            continue;
        }
        let Ok(address) = stream.peer_addr() else {
            continue;
        };
        let server = Arc::clone(&server);
        let slot = Arc::clone(&slots);
        std::thread::spawn(move || {
            let mut stream = stream;
            if let Err(error) = server.handle(&mut stream, address) {
                let _ = send(&mut stream, &Reply::Error(error.to_string()));
                tracing::debug!(%address, %error, "peer session ended");
            }
            drop(slot);
        });
    }
    Ok(())
}

#[derive(Debug)]
struct Server<R> {
    store: Ledger<R>,
    policy: Policy,
    usage: Mutex<HashMap<IpAddr, u64>>,
}

impl<R: Record> Server<R> {
    fn handle(&self, stream: &mut TcpStream, address: SocketAddr) -> Result<()> {
        configure(stream)?;
        send(stream, &Reply::Ready)?;
        let mut records = None;
        let mut scoped = Vec::new();
        let mut budget = self.policy.push_bytes;
        loop {
            let Some(bytes) = frame(stream, MAX_PAYLOAD)? else {
                return Ok(());
            };
            let request: Request = serde_json::from_slice(&bytes).map_err(invalid_json)?;
            if records.is_none() {
                records = Some(self.store.records()?);
            }
            let records = records.as_mut().ok_or_else(protocol)?;
            match request {
                Request::Scope { branch, targets } => {
                    if !valid_name(&branch) {
                        return Err(protocol());
                    }
                    scoped = records
                        .select(&branch, targets.as_ref())
                        .keys()
                        .map(|&id| (id.to_hex(), id))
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
                        && let Some(record) = records.get(&id)
                    {
                        send(stream, &Reply::Found)?;
                        send_bytes(stream, &encode_record(record)?)?;
                    } else {
                        send(stream, &Reply::Missing)?;
                    }
                }
                Request::Get(key) => {
                    if let Some(bytes) = self.store.object_store().read(key)? {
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
                    self.store
                        .load_with_parents(record.links().parents.iter().copied(), records)?;
                    records.validate_edges(id, &record)?;
                    let complete =
                        self.store
                            .object_store()
                            .copy_from(record.objects(), |key| {
                                send(stream, &Reply::Need(key))?;
                                if !receive::<bool>(stream)? {
                                    return Ok(None);
                                }
                                let bytes = receive_bytes(stream, MAX_PAYLOAD)?;
                                charge(bytes.len())?;
                                objects += 1;
                                Ok(Some(bytes))
                            })?;
                    let added =
                        self.store
                            .persist(id, &encode_record(&record)?, &record, records)?;
                    records.records.insert(id, record);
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
        let totals = self.store.local_dir().join("daemon");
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
    send_bytes(stream, &serde_json::to_vec(message).map_err(invalid_json)?)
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
    serde_json::from_slice(&receive_bytes(stream, MAX_PAYLOAD)?).map_err(invalid_json)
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
#[path = "tests/transport.rs"]
mod tests;
