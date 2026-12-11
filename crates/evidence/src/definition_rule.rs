//! A keyed collection supplies ordinary pair definitions from an exact subject version.

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

use evidence_ledger::objects::ObjectId;
use schemars::JsonSchema;
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Serialize};

use crate::format::{self, Definition, DefinitionRule, EVID_SCHEMA_URL};
use crate::state::SnapshotStorage;
use crate::workspace::{Pair, Workspace};

/// The evidence for a rule-derived definition.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DefinitionDerivation {
    /// Pair whose subject supplied this definition.
    pub rule: String,
    /// Definition revision that declared the rule.
    #[schemars(with = "crate::format::SnapshotIdSchema")]
    pub rule_definition: ObjectId,
    /// Exact subject snapshot evaluated by the rule.
    #[schemars(with = "crate::format::SnapshotIdSchema")]
    pub snapshot: ObjectId,
    /// Storage class of that snapshot.
    pub storage: SnapshotStorage,
    /// Stable member key within the rule.
    pub key: String,
}

impl DefinitionDerivation {
    /// Identifies the rule and member independently of the current collection revision.
    pub(crate) fn rule_member(&self) -> (&str, &str, ObjectId, SnapshotStorage) {
        (&self.rule, &self.key, self.rule_definition, self.storage)
    }

    pub(crate) fn member_id(&self) -> String {
        member_id(&self.rule, &self.key)
    }
}

fn member_id(rule: &str, key: &str) -> String {
    let name = format!("evidence-definition-member-v1\n{rule}\0{key}");
    format!("ev_d_{}", ObjectId::of(name.as_bytes()).to_hex())
}

pub(crate) struct Member {
    pub(crate) id: String,
    pub(crate) path: PathBuf,
    pub(crate) key: String,
    pub(crate) file: Definition,
    pub(crate) subject: PathBuf,
}

/// Decode the object through `MapAccess` so duplicate keys cannot silently replace a member.
struct Members<'a> {
    ws: &'a Workspace,
    owner: &'a Pair,
    storage: SnapshotStorage,
}

impl<'de> Visitor<'de> for Members<'_> {
    type Value = Vec<Member>;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a JSON object mapping stable keys to definitions")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        use serde::de::Error as _;
        let mut members = BTreeMap::new();
        let mut paths = HashSet::new();
        let mut names = HashSet::new();
        let belongs_to_rule = |pair: &Pair| {
            pair.derivation
                .as_ref()
                .is_some_and(|d| d.rule == self.owner.id)
        };
        let occupied = |name: &str| {
            self.ws.get(name).is_some_and(|p| {
                !belongs_to_rule(p) && (p.id == name || p.file.id.as_deref() == Some(name))
            })
        };
        let mut occupied_parents = HashSet::new();
        for pair in self.ws.pairs().iter().filter(|p| !belongs_to_rule(p)) {
            for parent in pair.subject_path.ancestors().skip(1) {
                if pair.derivation.is_some() || !pair.evid_path.starts_with(parent) {
                    occupied_parents.insert(parent);
                }
            }
        }
        let base = self
            .owner
            .evid_dir()
            .strip_prefix(self.ws.root())
            .map_err(A::Error::custom)?;
        let address = base.join("definition.evid");
        while let Some(key) = map.next_key::<String>()? {
            if key.is_empty() || members.contains_key(&key) {
                return Err(A::Error::custom(format!(
                    "empty or duplicate member key `{key}`"
                )));
            }
            let mut value = map.next_value::<serde_json::Map<String, serde_json::Value>>()?;
            value
                .entry("$schema")
                .or_insert_with(|| EVID_SCHEMA_URL.into());
            let file: Definition = serde_json::from_value(value.into())
                .map_err(|e| A::Error::custom(format!("member `{key}`: {e}")))?;
            if let Some(error) = format::document::check(&file, true)
                .iter()
                .find(|d| d.is_error())
            {
                return Err(A::Error::custom(format!(
                    "member `{key}`: {}",
                    error.message
                )));
            }
            let rel = file
                .subject
                .as_deref()
                .ok_or_else(|| A::Error::custom(format!("member `{key}` needs a subject path")))?;
            let relative = crate::history::subject_relative(&address, rel)
                .ok_or_else(|| A::Error::custom(format!("invalid member subject `{rel}`")))?;
            let subject = self.ws.root().join(&relative);
            let id = member_id(&self.owner.id, &key);
            let path = self.owner.evid_dir().join(format!(".{id}.evid"));
            if !crate::replay::safe_subject(self.ws.root(), &subject)
                || path.starts_with(&subject)
                || self.owner.subject_path.starts_with(&subject)
                || path.exists()
            {
                return Err(A::Error::custom(format!("unsafe member subject `{rel}`")));
            }
            if !paths.insert(relative.clone())
                || occupied_parents.contains(subject.as_path())
                || subject.ancestors().any(|p| {
                    self.ws
                        .at_subject_path(p)
                        .is_some_and(|pair| !belongs_to_rule(pair))
                })
            {
                return Err(A::Error::custom(format!(
                    "member `{key}` overlaps another subject at `{rel}`"
                )));
            }
            for name in std::iter::once(&id).chain(file.id.as_ref()) {
                if occupied(name) || !names.insert(name.clone()) {
                    return Err(A::Error::custom(format!(
                        "member `{key}` has a duplicate identifier `{name}`"
                    )));
                }
            }
            let mut file = file;
            if self.owner.file.is_local_only() {
                file.visibility
                    .get_or_insert(format::VisibilityPolicy::Local);
                if !file.is_local_only() {
                    return Err(A::Error::custom(format!(
                        "member `{key}` depends on a local-only definition source"
                    )));
                }
            }
            if self.storage == SnapshotStorage::Encrypted
                && file.visibility == Some(format::VisibilityPolicy::Public)
            {
                return Err(A::Error::custom(format!(
                    "member `{key}` requests public visibility from a confidential definition source"
                )));
            }
            members.insert(
                key.clone(),
                Member {
                    id,
                    path,
                    key,
                    file,
                    subject,
                },
            );
        }
        for path in &paths {
            if path
                .ancestors()
                .skip(1)
                .any(|parent| paths.contains(parent))
            {
                return Err(A::Error::custom(format!(
                    "overlapping member subject `{}`",
                    path.display()
                )));
            }
        }
        Ok(members.into_values().collect())
    }
}

impl DefinitionRule {
    /// Interpret one exact version of the owner's subject as a complete member set.
    pub(crate) fn evaluate(
        self,
        text: &str,
        ws: &Workspace,
        owner: &Pair,
        storage: SnapshotStorage,
    ) -> Result<Vec<Member>, String> {
        use serde::Deserializer as _;
        match self {
            Self::KeyedJson => {
                let mut de = serde_json::Deserializer::from_str(text);
                let members = (&mut de)
                    .deserialize_map(Members { ws, owner, storage })
                    .map_err(|e| e.to_string())?;
                de.end().map_err(|e| e.to_string())?;
                Ok(members)
            }
        }
    }
}
