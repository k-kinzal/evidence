//! Local observations of runs, pins and removals.

use evidence_ledger::journal::Transaction;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::format::SnapshotStorage;
use crate::layout::Layout;

/// One history record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    /// When it happened (RFC 3339).
    pub at: String,
    /// Operation such as `run`, `pin`, or `remove`.
    pub operation: String,
    /// Result such as `changed`, `unchanged`, `failed`, `pinned`, or `removed`.
    pub status: String,
    /// The production that ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub production: Option<String>,
    /// Run id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// Snapshot after the event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<String>,
    /// Snapshot before the event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<String>,
    /// Input snapshots used.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub inputs: BTreeMap<String, String>,
    /// Locator recorded by the run.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub locator: BTreeMap<String, String>,
    /// Claims pinned (or, for runs, the claims returned).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub claims: Vec<String>,
    /// Pins recorded by the event, with the versions they bind.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pins: Vec<PinEvent>,
    /// Who performed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// Message (errors, notes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Duration in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    /// Snapshot versions mentioned by this event, with their physical storage classes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub versions: Vec<(String, Option<SnapshotStorage>)>,
}

/// A pin recorded by an event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PinEvent {
    /// Claim id.
    pub claim: String,
    /// Fingerprint of the claim definition.
    pub definition: String,
    /// Subject snapshot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    /// Hash of the claimed range.
    pub fragment: String,
    /// Reference key -> snapshot.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub evidence: BTreeMap<String, String>,
}

impl PinEvent {
    pub(crate) fn of(claim: &str, pin: &crate::format::PinRecord) -> Self {
        Self {
            claim: claim.to_owned(),
            definition: pin.definition.to_string(),
            subject: pin.content.snapshot.map(|s| s.to_string()),
            fragment: pin.content.fragment.to_string(),
            evidence: pin
                .evidence
                .iter()
                .map(|e| (e.key.clone(), e.snapshot.to_string()))
                .collect(),
        }
    }
}

impl Event {
    /// An event with only the required fields set.
    pub(crate) fn new(at: jiff::Timestamp, operation: &str, status: &str) -> Self {
        Self {
            at: at.to_string(),
            operation: operation.into(),
            status: status.into(),
            production: None,
            run: None,
            snapshot: None,
            previous: None,
            inputs: BTreeMap::new(),
            locator: BTreeMap::new(),
            claims: Vec::new(),
            pins: Vec::new(),
            by: None,
            message: None,
            duration_ms: None,
            versions: Vec::new(),
        }
    }
}

pub(crate) fn stage(layout: &Layout, tx: &mut Transaction, id: &str, event: &Event) -> Result<()> {
    let index = layout.index();
    let path = index.path();
    let mut line = serde_json::to_string(event).map_err(|e| Error::Invalid(e.to_string()))?;
    if layout.config().config.store.encryption_enabled() {
        let key = layout
            .key()
            .ok_or_else(|| Error::Invalid("project key unavailable".into()))?;
        let context = format!("evidence-history-v1\0{id}");
        let ciphertext = key
            .seal(context.as_bytes(), line.as_bytes())
            .map_err(|e| Error::io(path, e))?;
        line = format!(
            "sealed-v1:{}:{}",
            key.id().to_hex(),
            hex::encode(ciphertext)
        );
    }
    let mut nonce = [0; 16];
    getrandom::fill(&mut nonce)
        .map_err(|_| Error::Invalid("system randomness unavailable".into()))?;
    Ok(tx.stage_index(
        &index,
        &format!("history/{id}"),
        &hex::encode(nonce),
        Some(line.as_bytes()),
    )?)
}

/// Read old observations before the events appended to this worktree's index.
pub(crate) fn read(layout: &Layout, id: &str) -> Result<Vec<Event>> {
    if id.contains(['/', '\\']) {
        return Err(Error::Invalid("invalid history id".into()));
    }
    let path = layout.index().path().to_owned();
    let mut text = String::new();
    for (_, row) in layout.index().entries(&format!("history/{id}"))? {
        text.push('\n');
        text.push_str(std::str::from_utf8(&row).map_err(|e| Error::Invalid(e.to_string()))?);
    }

    let mut events = Vec::new();
    let context = format!("evidence-history-v1\0{id}");
    let owner = layout.key().map(|key| (key, key.id().to_hex()));
    for line in text.lines() {
        if let Some(sealed) = line.strip_prefix("sealed-v1:") {
            let Some((key, owner)) = &owner else { continue };
            let Some((id, data)) = sealed.split_once(':') else {
                continue;
            };
            if id != owner {
                continue;
            }
            let data = hex::decode(data)
                .map_err(|_| Error::Invalid("invalid protected history".into()))?;
            let data = key
                .open(context.as_bytes(), &data)
                .map_err(|e| Error::io(&path, e))?;
            events.push(
                serde_json::from_slice(&data)
                    .map_err(|_| Error::Invalid("invalid protected history".into()))?,
            );
        } else if let Ok(event) = serde_json::from_str(line) {
            events.push(event);
        }
    }
    Ok(events)
}

/// Every snapshot id mentioned in any history file.
pub(crate) fn referenced_snapshots(
    layout: &Layout,
) -> Result<Vec<(String, Option<SnapshotStorage>)>> {
    let mut ids = std::collections::BTreeSet::new();
    ids.extend(
        layout
            .index()
            .namespaces()?
            .into_iter()
            .filter_map(|name| name.strip_prefix("history/").map(str::to_owned)),
    );
    let mut out = Vec::new();
    for id in ids {
        out.extend(
            read(layout, &id)?
                .into_iter()
                .flat_map(|event| event.versions),
        );
    }
    Ok(out)
}
