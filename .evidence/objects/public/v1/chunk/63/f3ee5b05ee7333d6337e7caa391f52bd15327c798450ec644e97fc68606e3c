//! Templates: definitions rendered from the keyed items of one input version.
//!
//! A derived definition is generated knowledge whose content is a definition. Its evidence
//! is the template that rendered it, the exact input snapshot the items came from, and the
//! item's key. The result is recorded in the Ledger, never written to the worktree.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use evidence_ledger::objects::ObjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::format::{self, Definition, Each, Selector, TemplateDocument};
use crate::state::SnapshotStorage;
use crate::workspace::{Knowledge, Workspace};

/// Why a derived definition has its content: the grounds of a generated definition.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Derivation {
    /// Ledger ID of the template that rendered the definition.
    pub template: String,
    /// Revision of the template document that rendered it.
    #[schemars(with = "crate::format::SnapshotIdSchema")]
    pub template_revision: ObjectId,
    /// Ledger ID of the knowledge whose version supplied the items.
    pub input: String,
    /// Exact input snapshot the items were read from.
    #[schemars(with = "crate::format::SnapshotIdSchema")]
    pub snapshot: ObjectId,
    /// Storage class of that snapshot.
    pub storage: SnapshotStorage,
    /// The item's key: stable within the template.
    pub key: String,
}

impl Derivation {
    /// What identifies the derived definition and its confidentiality, independently of the
    /// template revision and input snapshot that last rendered it.
    pub(crate) fn identity(&self) -> (&str, &str, &str, SnapshotStorage) {
        (&self.template, &self.key, &self.input, self.storage)
    }

    /// Ledger ID of the derived knowledge.
    pub(crate) fn member_id(&self) -> String {
        member_id(&self.template, &self.key)
    }
}

/// Prefix of the Ledger IDs of derived knowledge.
pub(crate) const MEMBER_PREFIX: &str = "ev_d_";

fn member_id(template: &str, key: &str) -> String {
    let name = format!("evidence-template-member-v1\n{template}\0{key}");
    format!("{MEMBER_PREFIX}{}", ObjectId::of(name.as_bytes()).to_hex())
}

/// A template document: it has a Ledger ID and a history of its own definitions, but no
/// subject. It is not knowledge; it generates the definitions of knowledge.
#[derive(Debug, Clone)]
pub struct Template {
    /// Ledger ID (or ephemeral placeholder before its first record).
    pub id: String,
    /// Absolute path of the template document.
    pub path: PathBuf,
    /// Document path relative to the project root.
    pub rel: String,
    /// The declaration: `[each]` and the definition rendered for each item.
    pub document: TemplateDocument,
    /// Revision of the document bytes.
    pub revision: ObjectId,
    /// Ledger ID of the input, when it resolves.
    pub(crate) input: Option<String>,
}

impl Template {
    /// The items declaration.
    pub fn each(&self) -> &Each {
        &self.document.each
    }

    /// Ledger ID of the input knowledge, when it resolves.
    pub fn input(&self) -> Option<&str> {
        self.input.as_deref()
    }

    /// Directory of the template document: the base of relative paths in its definitions.
    pub(crate) fn dir(&self) -> &Path {
        self.path.parent().unwrap_or(Path::new("."))
    }
}

/// Reads keyed items from the exact bytes of an input. An application implements it for
/// inputs that are not JSON arrays, and a template selects it with `each.by`.
pub trait ItemReader: Send + Sync {
    /// Returns every item with its stable key. Keys must be nonempty and unique. Only a
    /// successful empty result withdraws all members. The items must depend on `input` only.
    ///
    /// # Errors
    /// A message explaining why the input has no valid items. Recorded membership is kept.
    fn items(&self, input: &[u8]) -> Result<Vec<(String, Value)>, String>;
}

/// Item readers supplied by an application when it opens a project.
#[derive(Clone, Default)]
pub struct ItemReaders {
    readers: BTreeMap<String, Arc<dyn ItemReader>>,
}

impl std::fmt::Debug for ItemReaders {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_set().entries(self.readers.keys()).finish()
    }
}

impl ItemReaders {
    /// Registers a reader under the name a template uses in `each.by`. Use a new name when
    /// the reader's meaning changes for the same input.
    ///
    /// # Errors
    /// The name is empty or already registered.
    pub fn register(&mut self, name: &str, reader: impl ItemReader + 'static) -> crate::Result<()> {
        if name.trim().is_empty() {
            return Err(crate::Error::Invalid("an item reader needs a name".into()));
        }
        let std::collections::btree_map::Entry::Vacant(entry) = self.readers.entry(name.into())
        else {
            return Err(crate::Error::Invalid(format!(
                "item reader `{name}` is already registered"
            )));
        };
        entry.insert(Arc::new(reader));
        Ok(())
    }

    pub(crate) fn get(&self, name: &str) -> Option<&dyn ItemReader> {
        self.readers.get(name).map(AsRef::as_ref)
    }
}

/// The keyed items of `input` according to the template's `[each]`.
pub(crate) fn items(
    each: &Each,
    readers: &ItemReaders,
    input: &[u8],
) -> Result<Vec<(String, Value)>, String> {
    match (&each.key, &each.by) {
        (Some(key), _) => {
            let source: Value =
                serde_json::from_slice(input).map_err(|e| format!("the input is not JSON: {e}"))?;
            let pointer = match &each.from.at {
                Some(Selector::Json(pointer)) => pointer.as_str(),
                _ => "",
            };
            let selected = source
                .pointer(pointer)
                .ok_or_else(|| format!("the input has nothing at `{pointer}`"))?;
            evidence_template::items(selected, key)
        }
        (None, Some(by)) => readers
            .get(by)
            .ok_or_else(|| format!("item reader `{by}` is not registered"))?
            .items(input),
        (None, None) => Err("the template names neither `each.key` nor `each.by`".into()),
    }
}

pub(crate) struct Member {
    pub(crate) id: String,
    pub(crate) key: String,
    pub(crate) definition: Definition,
    pub(crate) subject: PathBuf,
}

/// Renders one definition per item and applies Core's identity, path, and confidentiality
/// rules to the whole result. Any failure rejects the evaluation as a whole.
pub(crate) fn evaluate(
    template: &Template,
    items: Vec<(String, Value)>,
    ws: &Workspace,
    input: &Knowledge,
    storage: SnapshotStorage,
) -> Result<Vec<Member>, String> {
    let body = Value::Object(template.document.body.clone());
    let mut members = BTreeMap::new();
    let mut paths = HashSet::new();
    let mut names = HashSet::new();
    let ours = |knowledge: &Knowledge| {
        knowledge
            .derivation()
            .is_some_and(|d| d.template == template.id)
    };
    let occupied = |name: &str| {
        ws.get(name)
            .is_some_and(|p| !ours(p) && (p.id == name || p.definition.id.as_deref() == Some(name)))
            || ws.template(name).is_some()
    };
    let mut occupied_parents = HashSet::new();
    for knowledge in ws.knowledge().iter().filter(|p| !ours(p)) {
        for parent in knowledge.subject_path.ancestors().skip(1) {
            if knowledge.derivation().is_some() || !knowledge.evid_path.starts_with(parent) {
                occupied_parents.insert(parent);
            }
        }
    }
    let document = Path::new(&template.rel);
    for (key, item) in items {
        if key.is_empty() || members.contains_key(&key) {
            return Err(format!("empty or duplicate item key `{key}`"));
        }
        let mut file = render(&body, &item).map_err(|e| format!("item `{key}`: {e}"))?;
        if let Some(error) = format::document::check(&file, true)
            .iter()
            .find(|d| d.is_error())
        {
            return Err(format!("item `{key}`: {}", error.message));
        }
        let rel = file
            .subject
            .as_deref()
            .ok_or_else(|| format!("item `{key}` renders no subject"))?;
        let relative = crate::history::subject_relative(document, rel)
            .ok_or_else(|| format!("item `{key}`: invalid subject `{rel}`"))?;
        let subject = ws.root().join(&relative);
        let id = member_id(&template.id, &key);
        if !crate::replay::safe_subject(ws.root(), &subject)
            || template.path.starts_with(&subject)
            || input.subject_path.starts_with(&subject)
        {
            return Err(format!("item `{key}`: unsafe subject `{rel}`"));
        }
        if !paths.insert(relative.clone())
            || occupied_parents.contains(subject.as_path())
            || subject.ancestors().any(|p| {
                ws.at_subject_path(p)
                    .is_some_and(|knowledge| !ours(knowledge))
            })
        {
            return Err(format!("item `{key}` overlaps another subject at `{rel}`"));
        }
        for name in std::iter::once(&id).chain(file.id.as_ref()) {
            if occupied(name) || !names.insert(name.clone()) {
                return Err(format!("item `{key}` has a duplicate identifier `{name}`"));
            }
        }
        if input.definition.is_local_only() {
            file.visibility
                .get_or_insert(format::VisibilityPolicy::Local);
            if !file.is_local_only() {
                return Err(format!("item `{key}` comes from a local-only input"));
            }
        }
        if storage == SnapshotStorage::Encrypted
            && file.visibility == Some(format::VisibilityPolicy::Public)
        {
            return Err(format!(
                "item `{key}` requests public visibility from a confidential input"
            ));
        }
        members.insert(
            key.clone(),
            Member {
                id,
                key,
                definition: file,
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
            return Err(format!("overlapping subjects at `{}`", path.display()));
        }
    }
    Ok(members.into_values().collect())
}

/// Renders the template body for one item. Substituted values are text. Where the
/// definition expects a boolean or a number, a string that is exactly one placeholder takes
/// the item's boolean or number instead. Substituted command arguments stay literal even
/// when they contain braces; placeholders written in the template are expanded at run time.
fn render(body: &Value, item: &Value) -> Result<Definition, String> {
    let mut member = body.clone();
    if let Some(fields) = member.as_object_mut() {
        for (field, value) in fields.iter_mut() {
            if field != "$schema" {
                evidence_template::render(value, item, field == "commands")?;
            }
        }
    }
    let error = match serde_json::from_value(member.clone()) {
        Ok(definition) => return Ok(definition),
        Err(error) => error,
    };
    let mismatches = format::schema::definition_mismatches(&member);
    let mut retyped = false;
    for path in evidence_template::placeholder_paths(body) {
        if !mismatches.contains(&path) {
            continue;
        }
        let field = body
            .pointer(&path)
            .and_then(Value::as_str)
            .and_then(evidence_template::whole_placeholder)
            .and_then(|pointer| item.pointer(pointer))
            .filter(|field| field.is_boolean() || field.is_number());
        if let (Some(field), Some(slot)) = (field, member.pointer_mut(&path)) {
            *slot = field.clone();
            retyped = true;
        }
    }
    if !retyped {
        return Err(error.to_string());
    }
    serde_json::from_value(member).map_err(|e| e.to_string())
}
