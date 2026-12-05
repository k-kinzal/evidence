#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::objects::ObjectKind;
use crate::{MAIN, ObjectId, ObjectRoot, Record, RecordLinks};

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
            .map(|id| ObjectRoot::public(id, ObjectKind::Blob))
            .into_iter()
            .collect()
    }
}

#[test]
fn foreign_histories_and_mismatched_parents_cannot_publish_records() {
    use crate::Ledger;

    let source_dir = tempfile::tempdir().unwrap();
    let target_dir = tempfile::tempdir().unwrap();
    let source = Ledger::at(source_dir.path());
    let target = Ledger::at(target_dir.path());
    let first = TestRecord::new("Independent record A", "data/a.txt");
    let parent = source.save(&first).unwrap();
    let mut source_history = source.records().unwrap();
    let mut next = first;
    next.body = "a later version".into();
    next.parents.push(parent);

    assert!(target.author(&mut source_history, next.clone()).is_err());
    assert!(target.save(&next).is_err());
    assert!(target.records().unwrap().is_empty());

    let mut other = TestRecord::new("Independent record B", "data/b.txt");
    other.parents.push(parent);
    assert!(source.save(&other).is_err());
    let child = source.author(&mut source_history, next).unwrap();
    assert_eq!(
        source_history.heads(MAIN, |_| true)["Independent record A"],
        [child]
    );
    assert_eq!(source_history.parent_first(), [parent, child]);
}

#[test]
fn addressed_records_are_immutable_and_inventory_skips_foreign_names() {
    use std::fs;

    use crate::fs::{read_bounded, write_once};
    use crate::objects::{list_at, split_path};
    use crate::{Error, encode_record};

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("records");
    assert!(list_at(&root).unwrap().is_empty());
    let payload = encode_record(&TestRecord::new("notes", "notes.md")).unwrap();
    let id = ObjectId::of(&payload);
    let path = split_path(&root, &id);
    assert!(read_bounded(&path, payload.len()).unwrap().is_none());
    assert!(write_once(&path, &payload).unwrap());
    assert!(!write_once(&path, &payload).unwrap());
    assert_eq!(
        read_bounded(&path, payload.len()).unwrap(),
        Some(payload.clone())
    );
    assert!(matches!(
        read_bounded(&path, payload.len() - 1),
        Err(Error::Invalid(_))
    ));
    let mut different = payload.clone();
    different[0] ^= 1;
    assert!(
        write_once(&path, &different)
            .unwrap_err()
            .to_string()
            .contains("immutable file")
    );
    assert_eq!(fs::read(&path).unwrap(), payload);
    assert!(matches!(
        read_bounded(&root, usize::MAX),
        Err(Error::Invalid(_))
    ));
    fs::write(root.join("foreign"), b"ignore me").unwrap();
    fs::write(root.join("zz"), b"ignore me").unwrap();
    fs::write(path.with_file_name("foreign"), b"ignore me").unwrap();
    assert_eq!(list_at(&root).unwrap(), vec![id]);
}
