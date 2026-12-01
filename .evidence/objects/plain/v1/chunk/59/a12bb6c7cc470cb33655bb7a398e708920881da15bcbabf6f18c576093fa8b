#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use evidence_ledger::objects::ObjectKind;
use evidence_ledger::{MAIN, ObjectId, ObjectRoot, Record, RecordLinks};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TestRecord {
    id: String,
    path: String,
    branch: String,
    line: String,
    pub(crate) parents: Vec<ObjectId>,
    pub(crate) dependencies: BTreeSet<String>,
    pub(crate) object: Option<ObjectId>,
    pub(crate) body: String,
}

impl TestRecord {
    pub(crate) fn new(id: &str, path: &str) -> Self {
        Self {
            id: id.into(),
            path: path.into(),
            branch: MAIN.into(),
            line: MAIN.into(),
            parents: Vec::new(),
            dependencies: BTreeSet::new(),
            object: None,
            body: "opaque to the ledger".into(),
        }
    }
}

impl Record for TestRecord {
    fn links(&self) -> RecordLinks<'_> {
        RecordLinks {
            id: &self.id,
            path: &self.path,
            branch: &self.branch,
            line: &self.line,
            parents: &self.parents,
            ancestor: None,
            dependencies: &self.dependencies,
        }
    }

    fn objects(&self) -> Vec<ObjectRoot> {
        self.object
            .map(|id| ObjectRoot::plain(id, ObjectKind::Blob))
            .into_iter()
            .collect()
    }
}
