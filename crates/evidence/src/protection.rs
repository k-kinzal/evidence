//! Authenticated worktree revision metadata.

use std::fs;
use std::path::Path;

use crate::Result;
use evidence_ledger::objects::EncryptionKey;

#[cfg(test)]
#[path = "tests/protection.rs"]
mod tests;

use crate::format::{self, PlainSnapshot, ReplayState, State, document};
use crate::layout::Layout;
use crate::lockfile::LockFile;

pub(crate) fn state_in(layout: &Layout, text: &str) -> Result<State, String> {
    LockFile::load(layout)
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
    ciphertext: &str,
) -> Result<State, String> {
    let ciphertext =
        hex::decode(ciphertext).map_err(|_| "invalid protected evidence ciphertext")?;
    let plain = key.open(context, &ciphertext).map_err(|e| e.to_string())?;
    serde_json::from_slice(&plain).map_err(|_| "invalid worktree state".into())
}

/// Parses the public definition and unlocks locally available metadata for normal readers.
pub(crate) fn read(layout: &Layout, lock: &LockFile, path: &Path) -> format::Parsed {
    let Ok(text) = fs::read_to_string(path) else {
        return document::read(path);
    };
    let mut parsed = format::parse(&text, path);
    let mut unlock = || {
        lock.state(layout, &text).map_err(|e| {
            parsed
                .diagnostics
                .push(format::Diagnostic::error("protected-state", e).in_file(path));
        })
    };
    if let Some(file) = &mut parsed.file {
        if let Ok(state) = unlock() {
            file.state = (!state.is_empty()).then_some(state);
        }
    } else if let Some(member) = &mut parsed.member
        && let Ok(state) = unlock()
    {
        member.state = (!state.is_empty()).then_some(state);
    }
    parsed
}
