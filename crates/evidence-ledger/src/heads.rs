//! The Git-shareable adoption decision is a reference to an immutable Ledger record.
use crate::fs::read_bounded;
use crate::objects::{list_at, split_path};
use crate::{Error, Ledger, ObjectId, Record, Result, journal::Transaction};
use std::collections::BTreeMap;
use std::path::PathBuf;

impl<R: Record> Ledger<R> {
    fn head_directory(&self, line: &str) -> Result<PathBuf> {
        if line != crate::MAIN && line.parse::<ObjectId>().is_err() {
            return Err(Error::Invalid("invalid branch line".into()));
        }
        Ok(self
            .root()
            .join("heads")
            .join(ObjectId::of(line.as_bytes()).to_hex()))
    }

    /// Filesystem location of a selected revision, for worktree change monitoring.
    pub fn head_path(&self, line: &str, id: &str) -> Result<PathBuf> {
        Ok(split_path(
            &self.head_directory(line)?,
            &ObjectId::of(id.as_bytes()),
        ))
    }

    /// Stage the participant's chosen revision with its worktree adoption.
    pub fn stage_head(
        &self,
        line: &str,
        id: &str,
        hash: ObjectId,
        tx: &mut Transaction,
    ) -> Result<()> {
        let path = self.head_path(line, id)?;
        let bytes = serde_json::to_vec(&(id, hash)).map_err(crate::record::invalid_json)?;
        if read_bounded(&path, crate::MAX_RECORD)?.as_deref() != Some(&bytes) {
            tx.stage_final_bytes(&path, &bytes)?;
        }
        Ok(())
    }

    /// Read one selected revision without enumerating other identifiers.
    pub fn accepted_head(&self, line: &str, id: &str) -> Result<Option<ObjectId>> {
        let key = ObjectId::of(id.as_bytes());
        Ok(Self::read_head(&self.head_directory(line)?, key)?.map(|(_, hash)| hash))
    }

    fn read_head(dir: &std::path::Path, key: ObjectId) -> Result<Option<(String, ObjectId)>> {
        let Some(bytes) = read_bounded(&split_path(dir, &key), crate::MAX_RECORD)? else {
            return Ok(None);
        };
        let (id, hash): (String, ObjectId) =
            serde_json::from_slice(&bytes).map_err(crate::record::invalid_json)?;
        if ObjectId::of(id.as_bytes()) != key {
            return Err(Error::Invalid("invalid adopted identifier".into()));
        }
        Ok(Some((id, hash)))
    }

    /// Read the selected revisions of a branch. Each value is the record's own address.
    pub fn accepted_heads(&self, line: &str) -> Result<BTreeMap<String, ObjectId>> {
        let dir = self.head_directory(line)?;
        let mut heads = BTreeMap::new();
        for key in list_at(&dir)? {
            let (id, hash) = Self::read_head(&dir, key)?
                .ok_or_else(|| Error::Invalid("missing adopted head".into()))?;
            heads.insert(id, hash);
        }
        Ok(heads)
    }
}
