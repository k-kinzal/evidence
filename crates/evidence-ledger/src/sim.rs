//! Deterministic Simulation Testing (DST) building blocks for `evidence-ledger`.
//!
//! Provides deterministic fault-injecting [`FactStorage`] and [`PartStorage`] decorators plus
//! pure in-memory duplex and fault-injecting wire streams so distributed synchronization,
//! range reconciliation, Byzantine rejection, and convergence can be tested deterministically
//! from a `u64` seed without OS sockets or disk I/O.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};

use crate::entropy::SeededEntropy;
use crate::storage::{FactStorage, MemoryFactStorage, MemoryPartStorage, PartStorage};
use crate::{Error, ObjectId, Part, Result, Visibility};

/// Probability configuration for deterministic fault injection (`numerator / denominator`).
#[derive(Debug, Clone, Copy, Default)]
pub struct FaultConfig {
    /// Numerator of read-fault probability (out of 1000).
    pub read_fail_per_mille: u32,
    /// Numerator of write-fault probability (out of 1000).
    pub write_fail_per_mille: u32,
}

/// Fault-injecting wrapper around [`MemoryFactStorage`] for deterministic simulation.
#[derive(Debug)]
pub struct FaultyFactStorage {
    inner: MemoryFactStorage,
    rng: Mutex<SeededEntropy>,
    config: Mutex<FaultConfig>,
    enabled: AtomicBool,
    injected_faults: AtomicU64,
}

impl FaultyFactStorage {
    /// Creates a new fault-injecting in-memory fact store seeded by `seed`.
    pub fn new(seed: u64, config: FaultConfig) -> Self {
        Self {
            inner: MemoryFactStorage::new(),
            rng: Mutex::new(SeededEntropy::new(seed)),
            config: Mutex::new(config),
            enabled: AtomicBool::new(true),
            injected_faults: AtomicU64::new(0),
        }
    }

    /// Enables or disables transient fault injection (e.g. disable during partition healing).
    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::SeqCst);
    }

    /// Updates fault probabilities dynamically.
    pub fn set_config(&self, config: FaultConfig) {
        let mut guard = self
            .config
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = config;
    }

    /// Total number of transient faults injected so far.
    pub fn injected_faults(&self) -> u64 {
        self.injected_faults.load(Ordering::SeqCst)
    }

    /// Directly corrupts raw stored bytes for a record (to simulate disk bit-rot).
    pub fn corrupt_record(&self, id: ObjectId, bytes: Vec<u8>) {
        self.inner.corrupt_record_for_test(id, bytes);
    }

    fn maybe_fail(&self, write: bool) -> Result<()> {
        if !self.enabled.load(Ordering::SeqCst) {
            return Ok(());
        }
        let rate = {
            let cfg = self
                .config
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if write {
                cfg.write_fail_per_mille
            } else {
                cfg.read_fail_per_mille
            }
        };
        if rate == 0 {
            return Ok(());
        }
        let trigger = {
            let mut rng = self
                .rng
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            rng.chance(rate, 1000)
        };
        if trigger {
            self.injected_faults.fetch_add(1, Ordering::SeqCst);
            return Err(Error::io(
                PathBuf::from(":sim-facts:"),
                io::Error::other("simulated transient fact storage fault"),
            ));
        }
        Ok(())
    }
}

impl FactStorage for FaultyFactStorage {
    fn initialize(&self) -> Result<()> {
        self.maybe_fail(true)?;
        self.inner.initialize()
    }

    fn read_record(&self, id: ObjectId) -> Result<Option<Vec<u8>>> {
        self.maybe_fail(false)?;
        self.inner.read_record(id)
    }

    fn list_records(&self) -> Result<Vec<ObjectId>> {
        self.maybe_fail(false)?;
        self.inner.list_records()
    }

    fn write_record(&self, id: ObjectId, bytes: &[u8]) -> Result<bool> {
        self.maybe_fail(true)?;
        self.inner.write_record(id, bytes)
    }

    fn read_branch(&self, id: ObjectId) -> Result<Option<Vec<u8>>> {
        self.maybe_fail(false)?;
        self.inner.read_branch(id)
    }

    fn list_branches(&self) -> Result<Vec<ObjectId>> {
        self.maybe_fail(false)?;
        self.inner.list_branches()
    }

    fn write_branch(&self, id: ObjectId, bytes: &[u8]) -> Result<bool> {
        self.maybe_fail(true)?;
        self.inner.write_branch(id, bytes)
    }
}

/// Fault-injecting wrapper around [`MemoryPartStorage`] for deterministic simulation.
#[derive(Debug)]
pub struct FaultyPartStorage {
    inner: MemoryPartStorage,
    rng: Mutex<SeededEntropy>,
    config: Mutex<FaultConfig>,
    enabled: AtomicBool,
    injected_faults: AtomicU64,
}

impl FaultyPartStorage {
    /// Creates a new fault-injecting in-memory part store seeded by `seed`.
    pub fn new(seed: u64, config: FaultConfig) -> Self {
        Self {
            inner: MemoryPartStorage::new(),
            rng: Mutex::new(SeededEntropy::new(seed)),
            config: Mutex::new(config),
            enabled: AtomicBool::new(true),
            injected_faults: AtomicU64::new(0),
        }
    }

    /// Enables or disables transient fault injection.
    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::SeqCst);
    }

    /// Total number of transient faults injected so far.
    pub fn injected_faults(&self) -> u64 {
        self.injected_faults.load(Ordering::SeqCst)
    }

    /// Directly corrupts raw stored bytes for a part (to simulate disk bit-rot).
    pub fn corrupt_part(&self, part: Part, bytes: Vec<u8>) {
        self.inner.corrupt_part_for_test(part, bytes);
    }

    fn maybe_fail(&self, write: bool) -> Result<()> {
        if !self.enabled.load(Ordering::SeqCst) {
            return Ok(());
        }
        let rate = {
            let cfg = self
                .config
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if write {
                cfg.write_fail_per_mille
            } else {
                cfg.read_fail_per_mille
            }
        };
        if rate == 0 {
            return Ok(());
        }
        let trigger = {
            let mut rng = self
                .rng
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            rng.chance(rate, 1000)
        };
        if trigger {
            self.injected_faults.fetch_add(1, Ordering::SeqCst);
            return Err(Error::io(
                PathBuf::from(":sim-parts:"),
                io::Error::other("simulated transient part storage fault"),
            ));
        }
        Ok(())
    }
}

impl PartStorage for FaultyPartStorage {
    fn read_part(&self, part: Part) -> Result<Option<Vec<u8>>> {
        self.maybe_fail(false)?;
        self.inner.read_part(part)
    }

    fn write_part(&self, part: Part, bytes: &[u8]) -> Result<bool> {
        self.maybe_fail(true)?;
        self.inner.write_part(part, bytes)
    }

    fn contains_part(&self, part: Part) -> bool {
        self.inner.contains_part(part)
    }

    fn list_parts(&self, visibility: Visibility, manifest: bool) -> Result<Vec<ObjectId>> {
        self.maybe_fail(false)?;
        self.inner.list_parts(visibility, manifest)
    }

    fn remove_part(&self, part: Part) -> Result<bool> {
        self.maybe_fail(true)?;
        self.inner.remove_part(part)
    }
}

#[derive(Debug, Default)]
struct PairBuffers {
    /// Bytes sent from side 0 (client) to side 1 (server).
    c2s: VecDeque<u8>,
    /// Bytes sent from side 1 (server) to side 0 (client).
    s2c: VecDeque<u8>,
    closed: [bool; 2],
    waiting: [bool; 2],
    stalled: bool,
}

#[derive(Debug, Default)]
struct SharedPair {
    state: Mutex<PairBuffers>,
    ready: Condvar,
}

impl SharedPair {
    fn write_bytes(&self, side: usize, data: &[u8]) -> io::Result<usize> {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.closed[side] || guard.closed[1 - side] {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "simulated pipe closed",
            ));
        }
        let target = if side == 0 {
            &mut guard.c2s
        } else {
            &mut guard.s2c
        };
        target.extend(data);
        guard.stalled = false;
        self.ready.notify_all();
        Ok(data.len())
    }

    fn read_bytes(
        &self,
        side: usize,
        out: &mut [u8],
        max_chunk: Option<usize>,
    ) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        loop {
            let rx_empty = if side == 0 {
                guard.s2c.is_empty()
            } else {
                guard.c2s.is_empty()
            };
            if !rx_empty {
                guard.waiting[side] = false;
                let source = if side == 0 {
                    &mut guard.s2c
                } else {
                    &mut guard.c2s
                };
                let limit = max_chunk.map_or(out.len(), |m| out.len().min(m.max(1)));
                let take = source.len().min(limit);
                for slot in &mut out[..take] {
                    if let Some(byte) = source.pop_front() {
                        *slot = byte;
                    }
                }
                return Ok(take);
            }
            if guard.closed[1 - side] || guard.closed[side] {
                guard.waiting[side] = false;
                return Ok(0);
            }
            if guard.stalled {
                guard.waiting[side] = false;
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "simulated peer deadlock (both endpoints waiting on empty channels)",
                ));
            }
            // Deterministic deadlock detection: if the peer is ALSO blocked in read() with
            // empty queues in both directions (e.g., corrupted frame length prefix), break
            // immediately and deterministically with zero wall-clock dependency.
            let tx_empty = if side == 0 {
                guard.c2s.is_empty()
            } else {
                guard.s2c.is_empty()
            };
            if guard.waiting[1 - side] && tx_empty {
                guard.stalled = true;
                guard.waiting[side] = false;
                self.ready.notify_all();
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "simulated peer deadlock (both endpoints waiting on empty channels)",
                ));
            }
            guard.waiting[side] = true;
            guard = self
                .ready
                .wait(guard)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
    }

    fn close(&self, side: usize) {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.closed[side] = true;
        guard.waiting[side] = false;
        self.ready.notify_all();
    }
}

/// Wire fault injection settings for [`DuplexStream`].
#[derive(Debug, Clone, Copy, Default)]
pub struct WireFault {
    /// Truncate/disconnect the stream after this many total bytes transferred (if `Some`).
    pub cut_after_bytes: Option<usize>,
    /// Flip one bit at this exact byte offset on the wire (if `Some`).
    pub corrupt_at_byte: Option<usize>,
    /// Limit each `read()` call to at most this many bytes to stress partial-frame handling.
    pub max_read_chunk: Option<usize>,
}

/// Pure in-memory bidirectional stream with deterministic wire-fault injection and
/// wall-clock-free deadlock detection.
#[derive(Debug)]
pub struct DuplexStream {
    pair: Arc<SharedPair>,
    side: usize,
    fault: WireFault,
    bytes_written: usize,
}

impl DuplexStream {
    /// Creates a connected pair `(client_end, server_end)` of in-memory bidirectional streams.
    pub fn pair() -> (Self, Self) {
        Self::pair_with_faults(WireFault::default(), WireFault::default())
    }

    /// Creates a connected pair with explicit wire-fault configurations on each endpoint.
    pub fn pair_with_faults(client_fault: WireFault, server_fault: WireFault) -> (Self, Self) {
        let pair = Arc::new(SharedPair::default());
        let client = Self {
            pair: Arc::clone(&pair),
            side: 0,
            fault: client_fault,
            bytes_written: 0,
        };
        let server = Self {
            pair,
            side: 1,
            fault: server_fault,
            bytes_written: 0,
        };
        (client, server)
    }
}

impl Drop for DuplexStream {
    fn drop(&mut self) {
        self.pair.close(self.side);
    }
}

impl Read for DuplexStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.pair
            .read_bytes(self.side, buf, self.fault.max_read_chunk)
    }
}

impl Write for DuplexStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if let Some(cut) = self.fault.cut_after_bytes
            && self.bytes_written >= cut
        {
            self.pair.close(self.side);
            return Err(io::Error::new(
                io::ErrorKind::ConnectionReset,
                "simulated wire cut",
            ));
        }
        let mut to_send = buf.to_vec();
        if let Some(cut) = self.fault.cut_after_bytes {
            let allowed = cut.saturating_sub(self.bytes_written);
            if to_send.len() > allowed {
                to_send.truncate(allowed);
            }
        }
        if let Some(pos) = self.fault.corrupt_at_byte
            && pos >= self.bytes_written
            && pos < self.bytes_written + to_send.len()
        {
            to_send[pos - self.bytes_written] ^= 0x5a;
        }
        let written = self.pair.write_bytes(self.side, &to_send)?;
        self.bytes_written += written;
        if let Some(cut) = self.fault.cut_after_bytes
            && written < buf.len()
            && self.bytes_written >= cut
        {
            self.pair.close(self.side);
            return Err(io::Error::new(
                io::ErrorKind::ConnectionReset,
                "simulated wire cut mid-frame",
            ));
        }
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
