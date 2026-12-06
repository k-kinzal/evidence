//! Pure, I/O-free radix-16 range-fingerprint set reconciliation state machine.
//!
//! Enforces strict adversarial safety and termination invariants independent of wire I/O:
//! - Hard upper bounds on total remote cardinality (`MAX_RECONCILE_RECORDS`) and protocol steps
//!   (`MAX_TOTAL_RANGE_STEPS`) so an adversarial server cannot defeat budgets with inflated counts.
//! - Parent-child cardinality conservation: whenever a parent prefix of cardinality `C > LEAF`
//!   splits into 16 hex children, the sum of child counts must never exceed `C` at any point and
//!   must equal `C` once all 16 children are received.
//! - Strict leaf verification: sorted unique IDs matching the prefix, exact `count ≤ LEAF`, and
//!   verified SHA-256 range fingerprint.

use std::collections::BTreeSet;

use crate::objects::Hasher;
use crate::{Error, ObjectId, Result};

/// Maximum number of record IDs returned inline in a leaf range reply.
pub const LEAF: usize = 64;
/// Baseline step budget for range reconciliation on small/medium repositories.
pub const MAX_RANGE_STEPS: usize = 65_536;
/// Hard cap on the remote cardinality accepted for a single reconciliation session.
pub const MAX_RECONCILE_RECORDS: usize = 1_000_000;
/// Hard ceiling on total reconciliation steps regardless of server-claimed cardinality.
pub const MAX_TOTAL_RANGE_STEPS: usize = 2_000_000;

/// One server response to a `Range(prefix)` query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeReply {
    /// Number of remote records whose hex ID begins with the queried prefix.
    pub count: usize,
    /// Domain-separated SHA-256 fingerprint of the sorted remote IDs in this range.
    pub fingerprint: ObjectId,
    /// Inline sorted leaf IDs when `count <= LEAF`, or `None` when the range must split.
    pub ids: Option<Vec<ObjectId>>,
}

#[derive(Debug, Clone)]
struct PendingRange {
    prefix: String,
    parent_batch: Option<usize>,
}

#[derive(Debug, Clone)]
struct BatchCheck {
    expected: usize,
    remaining: usize,
    sum: usize,
}

/// Pure client-side state machine for radix-16 prefix-tree set reconciliation.
#[derive(Debug, Clone)]
pub struct RangeReconciler {
    local: Vec<(String, ObjectId)>,
    stack: Vec<PendingRange>,
    batches: Vec<BatchCheck>,
    steps: usize,
    max_steps: usize,
    matched_local: BTreeSet<ObjectId>,
    remote_diff: BTreeSet<ObjectId>,
}

impl RangeReconciler {
    /// Initializes reconciliation against the caller's known local record IDs.
    #[must_use]
    pub fn new(local_ids: impl IntoIterator<Item = ObjectId>) -> Self {
        let mut local: Vec<(String, ObjectId)> =
            local_ids.into_iter().map(|id| (id.to_hex(), id)).collect();
        local.sort_by(|a, b| a.0.cmp(&b.0));
        local.dedup_by(|a, b| a.1 == b.1);
        Self {
            local,
            stack: vec![PendingRange {
                prefix: String::new(),
                parent_batch: None,
            }],
            batches: Vec::new(),
            steps: 0,
            max_steps: MAX_RANGE_STEPS,
            matched_local: BTreeSet::new(),
            remote_diff: BTreeSet::new(),
        }
    }

    /// Returns the next hex prefix to query from the remote peer, or `None` when complete.
    #[must_use]
    pub fn next_prefix(&self) -> Option<&str> {
        self.stack.last().map(|frame| frame.prefix.as_str())
    }

    /// Number of range steps executed so far.
    #[must_use]
    pub const fn steps(&self) -> usize {
        self.steps
    }

    /// Current effective step ceiling.
    #[must_use]
    pub const fn max_steps(&self) -> usize {
        self.max_steps
    }

    /// Advances the reconciliation state machine with one remote [`RangeReply`].
    pub fn step(&mut self, reply: RangeReply) -> Result<()> {
        let frame = self.stack.pop().ok_or_else(protocol)?;
        self.steps += 1;
        if self.steps > self.max_steps {
            return Err(protocol());
        }
        if frame.prefix.is_empty() {
            if reply.count > MAX_RECONCILE_RECORDS {
                return Err(protocol());
            }
            self.max_steps = MAX_RANGE_STEPS
                .max(reply.count.saturating_mul(2))
                .min(MAX_TOTAL_RANGE_STEPS);
        }
        if let Some(batch_idx) = frame.parent_batch {
            let batch = &mut self.batches[batch_idx];
            batch.sum = batch.sum.checked_add(reply.count).ok_or_else(protocol)?;
            if batch.sum > batch.expected {
                return Err(protocol());
            }
            batch.remaining -= 1;
            if batch.remaining == 0 && batch.sum != batch.expected {
                return Err(protocol());
            }
        }

        let local_ids = range(&self.local, &frame.prefix);
        let local_hash = fingerprint(local_ids);
        if reply.count == local_ids.len() && reply.fingerprint == local_hash {
            for (_, id) in local_ids {
                self.matched_local.insert(*id);
            }
            return Ok(());
        }
        if let Some(ids) = reply.ids {
            if ids.len() != reply.count
                || reply.count > LEAF
                || ids.windows(2).any(|pair| pair[0] >= pair[1])
                || ids.iter().any(|id| !id.to_hex().starts_with(&frame.prefix))
                || range_fingerprint(&ids) != reply.fingerprint
            {
                return Err(protocol());
            }
            self.remote_diff.extend(ids);
            return Ok(());
        }
        if frame.prefix.len() >= 64 || reply.count <= LEAF {
            return Err(protocol());
        }
        let batch_idx = self.batches.len();
        self.batches.push(BatchCheck {
            expected: reply.count,
            remaining: 16,
            sum: 0,
        });
        for nibble in "0123456789abcdef".chars() {
            self.stack.push(PendingRange {
                prefix: format!("{}{nibble}", frame.prefix),
                parent_batch: Some(batch_idx),
            });
        }
        Ok(())
    }

    /// Consumes the completed reconciler, verifying all split batches balanced cleanly, and
    /// returns `(matched_local_ids, remote_leaf_ids_to_resolve)`.
    pub fn finish(self) -> Result<(BTreeSet<ObjectId>, BTreeSet<ObjectId>)> {
        if !self.stack.is_empty()
            || self
                .batches
                .iter()
                .any(|b| b.remaining != 0 || b.sum != b.expected)
        {
            return Err(protocol());
        }
        Ok((self.matched_local, self.remote_diff))
    }
}

/// Computes the slice of `(hex, ObjectId)` entries matching `prefix` in a sorted slice.
pub(crate) fn range<'a>(
    entries: &'a [(String, ObjectId)],
    prefix: &str,
) -> &'a [(String, ObjectId)] {
    let start = entries.partition_point(|(hex, _)| hex.as_str() < prefix);
    let end = entries[start..].partition_point(|(hex, _)| hex.starts_with(prefix));
    &entries[start..start + end]
}

/// Computes the domain-separated SHA-256 fingerprint of a sorted slice of `(hex, ObjectId)` entries.
pub(crate) fn fingerprint(entries: &[(String, ObjectId)]) -> ObjectId {
    let mut hasher = Hasher::new();
    hasher.update(b"evidence-range/v1");
    for (_, id) in entries {
        hasher.update(id.as_bytes());
    }
    hasher.finish()
}

/// Computes the domain-separated SHA-256 fingerprint of a sorted slice of `ObjectId`s.
#[must_use]
pub fn range_fingerprint(ids: &[ObjectId]) -> ObjectId {
    let mut hasher = Hasher::new();
    hasher.update(b"evidence-range/v1");
    for id in ids {
        hasher.update(id.as_bytes());
    }
    hasher.finish()
}

/// Builds an honest server [`RangeReply`] for `prefix` over a sorted `(hex, ObjectId)` slice.
#[must_use]
pub fn honest_range_reply(entries: &[(String, ObjectId)], prefix: &str) -> RangeReply {
    let slice = range(entries, prefix);
    RangeReply {
        count: slice.len(),
        fingerprint: fingerprint(slice),
        ids: (slice.len() <= LEAF).then(|| slice.iter().map(|(_, id)| *id).collect()),
    }
}

fn protocol() -> Error {
    Error::Invalid("invalid peer protocol message".into())
}
