//! Authenticated worktree revision metadata.

use std::fs;
use std::path::Path;

use evidence_ledger::confidentiality::ScopedKey;
use evidence_ledger::objects::EncryptionKey;

#[cfg(test)]
#[path = "tests/protection.rs"]
mod tests;

use crate::Result;
use crate::adoption::AdoptedSubjects;
use crate::format::{self, PlainSnapshot, ReplayState, State};
use crate::layout::Layout;

pub(crate) fn state_in(layout: &Layout, id: &str, text: &str) -> Result<State, String> {
    AdoptedSubjects::for_id(layout, id)
        .map_err(|e| e.to_string())?
        .state(layout, text)
}

pub(crate) fn writable(mut state: State) -> Result<State, String> {
    if let Some(protected) = state.pending.take() {
        if protected.plain.is_some() {
            return Err(
                "the accepted snapshot is locked; restore its plaintext chunks from Git first"
                    .into(),
            );
        }
        if protected.replay.is_some() {
            return Err(
                "the accepted snapshot is locked; retrieve its exact input versions first".into(),
            );
        }
    }
    Ok(state)
}

#[derive(Clone, Default)]
pub(crate) struct SharedSnapshots {
    pub(crate) replay: Option<ReplayState>,
    pub(crate) plain: Option<PlainSnapshot>,
    pub(crate) acquisition: Option<crate::distributed::Acquisition>,
}

pub(crate) fn open_state(
    key: &EncryptionKey,
    context: &[u8],
    ciphertext: &[u8],
) -> Result<State, String> {
    let scoped = ScopedKey::local_state(key).map_err(|e| e.to_string())?;
    let plain = scoped
        .open(context, ciphertext)
        .map_err(|e| e.to_string())?;
    serde_json::from_slice(&plain).map_err(|_| "invalid worktree state".into())
}

/// Parses the public definition and unlocks locally available metadata for normal readers.
pub(crate) fn read(
    layout: &Layout,
    lock: &AdoptedSubjects,
    path: &Path,
) -> (format::Parsed, Option<format::ObjectId>) {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            return (
                format::Parsed::only(vec![
                    format::Diagnostic::error("io", error.to_string()).in_file(path),
                ]),
                None,
            );
        }
    };
    let mut parsed = format::parse(&text, path);
    if let Some(file) = &mut parsed.file {
        match lock.state(layout, &text) {
            Ok(state) => file.state = (!state.is_empty()).then_some(state),
            Err(e) => parsed
                .diagnostics
                .push(format::Diagnostic::error("protected-state", e).in_file(path)),
        }
    }
    (parsed, Some(format::ObjectId::of(text.as_bytes())))
}
