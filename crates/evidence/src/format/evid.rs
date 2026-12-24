//! Types of the evidence file (`*.evid`) declaration.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;
use std::time::Duration;

use evidence_ledger::objects::ObjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use span_select::Selector;

use crate::format::schema::SnapshotIdSchema;

/// Canonical `$schema` URL and format version for `.evid` files.
pub const EVID_SCHEMA_URL: &str = "https://evidence-cli.github.io/schemas/v1/evid.schema.json";

/// Generic metadata opaque to Evidence Core.
pub type MetaData = BTreeMap<String, serde_json::Value>;

/// A definition of knowledge, declared in an evidence document or rendered from a template.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(
    title = "Evidence file",
    description = "Declarative evidence file binding a subject to its schema contract, confidentiality boundary, evidence declarations, and command lifecycles."
)]
pub struct Definition {
    /// Schema URL declaring the `.evid` format version.
    #[serde(rename = "$schema")]
    pub schema_url: String,
    /// Optional explicit identifier or alias. When omitted, Ledger issues an opaque ID and
    /// references address the subject by path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 128), regex(pattern = r"^[a-z0-9][a-z0-9._-]*$"))]
    pub id: Option<String>,
    /// Where the subject lives: a path relative to this evidence file's directory, or
    /// absolute. Defaults to this file's own path without `.evid` (the sidecar layout).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub subject: Option<String>,
    /// Subject format. Inferred from the subject's path when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<Format>,
    /// Structural schema contract the subject must satisfy (file path or inline JSON Schema).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<SubjectSchema>,
    /// Confidentiality and distribution boundary for snapshots of this subject.
    /// Omitted inherits from dependencies and project defaults.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visibility: Option<VisibilityPolicy>,
    /// Evidence declarations: single `[evidence]` or multiple `[[evidence]]`.
    #[serde(default, skip_serializing_if = "EvidenceSet::is_empty")]
    pub evidence: EvidenceSet,
    /// Command lifecycle definitions referenced by `evidence[].by`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub commands: BTreeMap<String, Command>,
    /// Generic metadata opaque to Core.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub meta: MetaData,
}

/// The portable document representation of a definition.
pub type EvidenceFile = Definition;

/// A template document: `[each]`, and in every other key the definition rendered for each
/// item. Strings in the body may contain `${/pointer}` placeholders, so the body is kept as
/// written and its types are checked once an item is substituted.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TemplateDocument {
    /// The items the template is evaluated for.
    pub each: Each,
    /// Every other key of the document, including `$schema`.
    #[serde(flatten)]
    pub body: serde_json::Map<String, serde_json::Value>,
}

/// The items a template is evaluated for (`[each]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Each {
    /// The template's own identifier or alias. When omitted, Ledger issues an opaque ID.
    /// The top-level `id` is the alias of each rendered definition instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 128), regex(pattern = r"^[a-z0-9][a-z0-9._-]*$"))]
    pub id: Option<String>,
    /// The knowledge whose version supplies the items. With `key`, an optional `json:`
    /// selector picks the array inside a JSON subject.
    pub from: Reference,
    /// JSON Pointer to each item's key: a nonempty string or an integer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Name of an item reader provided by the application, instead of `key`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
}

/// Confidentiality and distribution boundary declared in an evidence file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VisibilityPolicy {
    /// Public plaintext snapshots (requires all dependencies to be public).
    Public,
    /// Encrypted confidential snapshots, unlocked by the project key or exact dependency possession.
    Confidential,
    /// Keep accepted snapshots on the originating worktree; never transfer content bytes.
    Local,
}

/// Subject structural schema contract (`schema`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum SubjectSchema {
    /// Path to a JSON Schema file (relative to the `.evid` directory, or project root).
    File(#[schemars(length(min = 1))] String),
    /// Inline JSON Schema object written as TOML.
    Inline(BTreeMap<String, serde_json::Value>),
    /// Boolean JSON Schema (`true` accepts every value, `false` rejects every value).
    Boolean(bool),
}

/// Whether a subject is written manually or generated automatically by a command.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeOrigin {
    /// Written manually: its current version is what the file holds.
    Written,
    /// Generated automatically by a command: its current version is the one the last successful run adopted.
    Generated,
}

impl KnowledgeOrigin {
    /// Lowercase name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Written => "written",
            Self::Generated => "generated",
        }
    }
}

impl fmt::Display for KnowledgeOrigin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Single `[evidence]` or multiple `[[evidence]]` declarations.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EvidenceSet(pub Vec<EvidenceEntry>);

impl EvidenceSet {
    /// Whether no evidence entries are declared.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Number of evidence entries.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Iterates over every evidence entry.
    pub fn iter(&self) -> std::slice::Iter<'_, EvidenceEntry> {
        self.0.iter()
    }

    /// Mutable iterator over every evidence entry.
    pub fn iter_mut(&mut self) -> std::slice::IterMut<'_, EvidenceEntry> {
        self.0.iter_mut()
    }

    /// Underlying slice of evidence entries.
    pub fn as_slice(&self) -> &[EvidenceEntry] {
        &self.0
    }
}

impl<'a> IntoIterator for &'a EvidenceSet {
    type Item = &'a EvidenceEntry;
    type IntoIter = std::slice::Iter<'a, EvidenceEntry>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut EvidenceSet {
    type Item = &'a mut EvidenceEntry;
    type IntoIter = std::slice::IterMut<'a, EvidenceEntry>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl Serialize for EvidenceSet {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0.len() == 1 {
            self.0[0].serialize(serializer)
        } else {
            self.0.serialize(serializer)
        }
    }
}

impl<'de> Deserialize<'de> for EvidenceSet {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct EvidenceSetVisitor;

        impl<'de> serde::de::Visitor<'de> for EvidenceSetVisitor {
            type Value = EvidenceSet;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an `[evidence]` table or `[[evidence]]` array of tables")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                map: A,
            ) -> Result<Self::Value, A::Error> {
                let entry =
                    EvidenceEntry::deserialize(serde::de::value::MapAccessDeserializer::new(map))?;
                Ok(EvidenceSet(vec![entry]))
            }

            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                seq: A,
            ) -> Result<Self::Value, A::Error> {
                let entries = Vec::<EvidenceEntry>::deserialize(
                    serde::de::value::SeqAccessDeserializer::new(seq),
                )?;
                Ok(EvidenceSet(entries))
            }
        }

        deserializer.deserialize_any(EvidenceSetVisitor)
    }
}

impl JsonSchema for EvidenceSet {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "EvidenceSet".into()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let entry = generator.subschema_for::<EvidenceEntry>();
        schemars::json_schema!({
            "description": "Single `[evidence]` declaration or array of `[[evidence]]` declarations.",
            "anyOf": [
                entry,
                {
                    "type": "array",
                    "items": entry
                }
            ]
        })
    }
}

/// One claim or a method for generating the subject (`by`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EvidenceEntry {
    /// Optional explicit identifier for this entry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 128), regex(pattern = r"^[A-Za-z0-9][A-Za-z0-9._-]*$"))]
    pub id: Option<String>,
    /// Range of the subject this evidence applies to. Omitted means the whole subject.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Selector>,
    /// Direct citations and queries for a claim, or inputs for a generation method.
    /// A claim marked `unreliable` may omit them.
    #[serde(default, skip_serializing_if = "FromRefs::is_empty")]
    pub from: FromRefs,
    /// Name of the `[commands.<name>]` lifecycle that produces or acquires the subject.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^[a-z0-9][a-z0-9._-]*$"))]
    pub by: Option<String>,
    /// Free-form note explaining the grounds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Why this evidence cannot be relied on, although it exists. Whatever rests on the
    /// covered range inherits the mark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub unreliable: Option<String>,
}

/// The role of one declaration. A generated subject can also have claims.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Evidence<'a> {
    /// The method that generates the subject.
    Generation {
        /// The underlying syntactic entry.
        entry: &'a EvidenceEntry,
        /// Command name declared in `by`.
        command: &'a str,
    },
    /// A claim on the subject, grounded in direct citations, queries, or both.
    Claim(&'a EvidenceEntry),
}

impl EvidenceEntry {
    /// Classifies this entry into one of the two domain kinds of evidence.
    pub fn classify(&self) -> Evidence<'_> {
        match self.by.as_deref() {
            Some(command) => Evidence::Generation {
                entry: self,
                command,
            },
            None => Evidence::Claim(self),
        }
    }

    /// Whether this entry declares automated generation via `[commands.<name>]`.
    pub fn is_automated(&self) -> bool {
        matches!(self.classify(), Evidence::Generation { .. })
    }

    /// Whether this is a claim. A query-only claim has no direct citations.
    pub fn is_claim(&self) -> bool {
        matches!(self.classify(), Evidence::Claim(_))
    }

    /// Fingerprint of a claim for pinning and assessment. A producer's method
    /// also depends on its command and has a separate fingerprint.
    pub fn definition_fingerprint(&self) -> ObjectId {
        crate::fingerprint::claim(self)
    }

    /// Stable key identifying this entry within its file: explicit `id`, else `by:<name>`
    /// for automated entries, else the normalized `at` selector or `"whole"`.
    pub fn key(&self) -> String {
        if let Some(id) = &self.id {
            return id.clone();
        }
        if let Some(cmd) = &self.by {
            return format!("by:{cmd}");
        }
        self.at
            .as_ref()
            .map_or_else(|| "whole".to_owned(), ToString::to_string)
    }
}

/// One element of a `from` list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum Ground {
    /// A space of knowledge: whatever the query selects.
    Query(GraphQuery),
    /// One piece of knowledge.
    Reference(Reference),
}

/// A GQL query over the evidence graph whose `RETURN` selects `Evidence` or `Claim` nodes
/// (manual entries only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GraphQuery {
    /// GQL text.
    #[schemars(length(min = 1))]
    pub query: String,
}

impl<'de> Deserialize<'de> for Ground {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        if value.get("query").is_some() {
            serde_json::from_value(value).map(Self::Query)
        } else {
            serde_json::from_value(value).map(Self::Reference)
        }
        .map_err(serde::de::Error::custom)
    }
}

/// Grounds declared by `from`: a single reference, a list, or a named map (for commands).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum FromRefs {
    /// No references.
    #[default]
    Empty,
    /// Single reference.
    One(Reference),
    /// Multiple positional references and queries.
    List(Vec<Ground>),
    /// Named references mapping placeholder names to references (automated commands only).
    Named(BTreeMap<String, Reference>),
}

impl FromRefs {
    /// Whether no grounds are present.
    pub fn is_empty(&self) -> bool {
        match self {
            Self::Empty => true,
            Self::One(_) => false,
            Self::List(v) => v.is_empty(),
            Self::Named(m) => m.is_empty(),
        }
    }

    /// Number of grounds.
    pub fn len(&self) -> usize {
        match self {
            Self::Empty => 0,
            Self::One(_) => 1,
            Self::List(v) => v.len(),
            Self::Named(m) => m.len(),
        }
    }

    /// Returns `(optional_alias, reference)` pairs in deterministic order.
    pub fn entries(&self) -> Vec<(Option<&str>, &Reference)> {
        match self {
            Self::Empty => Vec::new(),
            Self::One(r) => vec![(None, r)],
            Self::List(_) => self.refs().into_iter().map(|r| (None, r)).collect(),
            Self::Named(m) => m.iter().map(|(k, r)| (Some(k.as_str()), r)).collect(),
        }
    }

    /// Returns all referenced [`Reference`]s.
    pub fn refs(&self) -> Vec<&Reference> {
        match self {
            Self::Empty => Vec::new(),
            Self::One(r) => vec![r],
            Self::List(v) => v
                .iter()
                .filter_map(|ground| match ground {
                    Ground::Reference(r) => Some(r),
                    Ground::Query(_) => None,
                })
                .collect(),
            Self::Named(m) => m.values().collect(),
        }
    }

    /// Returns the text of every query.
    pub fn queries(&self) -> impl Iterator<Item = &str> {
        let grounds = match self {
            Self::List(v) => v.as_slice(),
            _ => &[],
        };
        grounds.iter().filter_map(|ground| match ground {
            Ground::Query(q) => Some(q.query.as_str()),
            Ground::Reference(_) => None,
        })
    }

    /// Whether this `from` value uses the named map form (`{ name = "ref" }`).
    pub fn is_named(&self) -> bool {
        matches!(self, Self::Named(_))
    }

    /// Placeholder name for an input `(alias, reference)`: explicit alias if named, else
    /// the target string (when it contains no `/`) or its file stem.
    pub fn input_name(alias: Option<&str>, reference: &Reference) -> String {
        if let Some(name) = alias {
            return name.to_owned();
        }
        if !reference.target.contains('/') && !reference.target.contains('.') {
            return reference.target.clone();
        }
        std::path::Path::new(&reference.target)
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.split('.').next())
            .filter(|s| !s.is_empty())
            .map_or_else(|| reference.target.clone(), str::to_owned)
    }
}

impl Serialize for FromRefs {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Empty => Vec::<Reference>::new().serialize(serializer),
            Self::One(r) => r.serialize(serializer),
            Self::List(v) => v.serialize(serializer),
            Self::Named(m) => m.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for FromRefs {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct FromRefsVisitor;

        impl<'de> serde::de::Visitor<'de> for FromRefsVisitor {
            type Value = FromRefs;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(
                    "a reference, an array of references and queries, or a named map of references",
                )
            }

            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
                value.parse().map(FromRefs::One).map_err(E::custom)
            }

            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                seq: A,
            ) -> Result<Self::Value, A::Error> {
                let items =
                    Vec::<Ground>::deserialize(serde::de::value::SeqAccessDeserializer::new(seq))?;
                if items.is_empty() {
                    Ok(FromRefs::Empty)
                } else {
                    Ok(FromRefs::List(items))
                }
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                map: A,
            ) -> Result<Self::Value, A::Error> {
                let raw = BTreeMap::<String, serde_json::Value>::deserialize(
                    serde::de::value::MapAccessDeserializer::new(map),
                )?;
                if raw.is_empty() {
                    return Ok(FromRefs::Empty);
                }
                let is_ref_object = raw.contains_key("ref")
                    && raw
                        .keys()
                        .all(|k| matches!(k.as_str(), "ref" | "path" | "revision" | "at"))
                    && raw.get("ref").is_some_and(serde_json::Value::is_string);
                if is_ref_object {
                    let obj = serde_json::Value::Object(raw.into_iter().collect());
                    let reference: Reference =
                        serde_json::from_value(obj).map_err(serde::de::Error::custom)?;
                    return Ok(FromRefs::One(reference));
                }
                let mut named = BTreeMap::new();
                for (k, v) in raw {
                    let reference: Reference =
                        serde_json::from_value(v).map_err(serde::de::Error::custom)?;
                    named.insert(k, reference);
                }
                Ok(FromRefs::Named(named))
            }
        }

        deserializer.deserialize_any(FromRefsVisitor)
    }
}

impl JsonSchema for FromRefs {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "FromRefs".into()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let reference = generator.subschema_for::<Reference>();
        let ground = generator.subschema_for::<Ground>();
        schemars::json_schema!({
            "description": "One reference, a list of references and queries, or a map of named references (for automated commands).",
            "anyOf": [
                reference,
                {
                    "type": "array",
                    "items": ground
                },
                {
                    "type": "object",
                    "additionalProperties": reference
                }
            ]
        })
    }
}

impl Definition {
    /// Returns the declaration with opaque `[meta]` cleared, for Core graph inspection.
    #[must_use]
    pub fn evidence_definition(&self) -> Self {
        let mut file = self.clone();
        file.meta.clear();
        file
    }

    /// Canonical fingerprint (`sha256:...`) of this evidence declaration (excluding `[meta]`).
    #[must_use]
    pub fn definition_fingerprint(&self) -> ObjectId {
        crate::fingerprint::evidence_file(self)
    }

    /// Whether the subject is written manually or generated automatically by a command.
    pub fn origin(&self) -> KnowledgeOrigin {
        if self.subject_producer().is_some() {
            KnowledgeOrigin::Generated
        } else {
            KnowledgeOrigin::Written
        }
    }

    /// The automated evidence entry that produces/acquires the subject, its command name,
    /// and the resolved [`Command`] definition (if present).
    pub fn subject_producer(&self) -> Option<(&EvidenceEntry, &str, Option<&Command>)> {
        self.evidence
            .iter()
            .find_map(|entry| match entry.classify() {
                Evidence::Generation { entry, command } => {
                    Some((entry, command, self.commands.get(command)))
                }
                Evidence::Claim(_) => None,
            })
    }

    /// Claims in declaration order, including claims grounded solely in queries.
    /// [`FromRefs::refs`] gives the direct citations of one claim.
    pub fn claims(&self) -> Vec<&EvidenceEntry> {
        self.evidence.iter().filter(|e| e.is_claim()).collect()
    }

    /// Finds one claim by its explicit `id` or derived selector key.
    pub fn claim(&self, key: &str) -> Option<&EvidenceEntry> {
        self.evidence
            .iter()
            .find(|e| e.is_claim() && e.key() == key)
    }

    /// Whether this subject's snapshots are restricted to the local worktree.
    pub fn is_local_only(&self) -> bool {
        self.visibility == Some(VisibilityPolicy::Local)
    }
}

/// Command lifecycle definition (`[commands.<name>]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Command {
    /// Program and arguments (executed without a shell). A command that names `{lineage}`
    /// also reports there which parts of its output rest on which parts of its inputs.
    #[schemars(length(min = 1))]
    pub run: Vec<String>,
    /// Capture standard output directly to `{output}`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stdout: bool,
    /// File fed to the program's standard input (relative to the `.evid` directory).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stdin: Option<String>,
    /// Extra environment variables for the program.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// Working directory, relative to the `.evid` directory. Defaults to its directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// Kill the program after this long (default: `execution.timeout` from config).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout: Option<Interval>,
    /// Optional procedural check run on every candidate subject before adoption.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify: Option<VerifyCommand>,
    /// Optional reproduction lifecycle: record version locators and reacquire specific versions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reproduce: Option<ReproduceCommand>,
    /// Optional refresh schedule (excluded from the method fingerprint).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh: Option<RefreshPolicy>,
}

impl Command {
    /// The program (first element of `run`).
    pub fn program(&self) -> &str {
        self.run.first().map_or("", String::as_str)
    }

    /// Whether this command declares an external reproduction lifecycle (locators / reacquisition).
    pub fn has_reproduce(&self) -> bool {
        self.reproduce.is_some()
    }

    /// Whether this command can reacquire recorded versions via `reproduce.run`.
    pub fn can_reacquire(&self) -> bool {
        self.reproduce
            .as_ref()
            .is_some_and(|r| !r.run.is_empty() && !r.locate.is_empty())
    }

    /// Refresh interval, if declared.
    pub fn interval(&self) -> Option<Interval> {
        self.refresh.as_ref().map(|r| r.interval)
    }

    /// Whether the command reports the lineage of its output, which it declares by naming
    /// `{lineage}` in `run`.
    pub(crate) fn reports_lineage(&self) -> bool {
        self.run.iter().any(|arg| {
            super::template::placeholders(arg)
                .is_ok_and(|items| items.contains(&super::template::Placeholder::Simple("lineage")))
        })
    }

    /// A command can reach its previous result directly or through the context file.
    pub(crate) fn uses_previous_subject(&self) -> bool {
        let uses = |value: &str| {
            super::template::placeholders(value).is_ok_and(|items| {
                items.iter().any(|p| {
                    matches!(
                        p,
                        super::template::Placeholder::Simple("subject" | "context")
                    )
                })
            })
        };
        let reads = |spec: ExecSpec<'_>| {
            spec.run
                .iter()
                .chain(spec.env.values())
                .map(String::as_str)
                .chain(spec.stdin)
                .chain(spec.cwd)
                .any(uses)
        };
        let locate_values = self
            .reproduce
            .iter()
            .flat_map(|r| r.locate.values())
            .flat_map(|v| match v {
                LocatorValue::Text(s) => std::slice::from_ref(s),
                LocatorValue::Command(args) => args.as_slice(),
            });
        reads(self.exec_spec())
            || self.verify.as_ref().is_some_and(|v| reads(v.exec_spec()))
            || self
                .reproduce
                .as_ref()
                .is_some_and(|r| reads(r.exec_spec(self)))
            || locate_values.map(String::as_str).any(uses)
    }

    /// Process execution settings for the main `run` step.
    pub(crate) fn exec_spec(&self) -> ExecSpec<'_> {
        ExecSpec {
            run: &self.run,
            stdout: self.stdout,
            stdin: self.stdin.as_deref(),
            env: &self.env,
            cwd: self.cwd.as_deref(),
            timeout: self.timeout,
        }
    }
}

/// Optional verification step (`[commands.<name>.verify]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VerifyCommand {
    /// Program and arguments. `{output}` names the candidate subject.
    #[schemars(length(min = 1))]
    pub run: Vec<String>,
    /// File fed to standard input (relative to the `.evid` directory).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stdin: Option<String>,
    /// Extra environment variables.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// Working directory, relative to the `.evid` directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// Timeout for verification.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout: Option<Interval>,
}

impl VerifyCommand {
    /// The program (first element of `run`).
    pub fn program(&self) -> &str {
        self.run.first().map_or("", String::as_str)
    }

    pub(crate) fn exec_spec(&self) -> ExecSpec<'_> {
        ExecSpec {
            run: &self.run,
            stdout: false,
            stdin: self.stdin.as_deref(),
            env: &self.env,
            cwd: self.cwd.as_deref(),
            timeout: self.timeout,
        }
    }
}

/// Reproduction phase (`[commands.<name>.reproduce]`): locate observed versions and reacquire them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReproduceCommand {
    /// Version locators evaluated after each successful `run`: fixed strings or commands.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub locate: BTreeMap<String, LocatorValue>,
    /// Command that reacquires a previously recorded version using `{locate.KEY}` placeholders.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub run: Vec<String>,
    /// Capture standard output to `{output}` during reacquisition.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stdout: bool,
    /// File fed to standard input during reacquisition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stdin: Option<String>,
    /// Extra environment variables during reacquisition.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// Working directory during reacquisition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// Timeout for reacquisition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout: Option<Interval>,
}

impl ReproduceCommand {
    pub(crate) fn exec_spec<'a>(&'a self, parent: &'a Command) -> ExecSpec<'a> {
        ExecSpec {
            run: &self.run,
            stdout: self.stdout || parent.stdout,
            stdin: self.stdin.as_deref().or(parent.stdin.as_deref()),
            env: if self.env.is_empty() {
                &parent.env
            } else {
                &self.env
            },
            cwd: self.cwd.as_deref().or(parent.cwd.as_deref()),
            timeout: self.timeout.or(parent.timeout),
        }
    }
}

/// Refresh policy (`[commands.<name>.refresh]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RefreshPolicy {
    /// Minimum time between runs on a plain `evidence update`.
    pub interval: Interval,
}

/// Borrowed execution specification shared by `exec`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ExecSpec<'a> {
    pub(crate) run: &'a [String],
    pub(crate) stdout: bool,
    pub(crate) stdin: Option<&'a str>,
    pub(crate) env: &'a BTreeMap<String, String>,
    pub(crate) cwd: Option<&'a str>,
    pub(crate) timeout: Option<Interval>,
}

/// A locator entry: a value or a command printing the value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum LocatorValue {
    /// A fixed value; placeholders except `{env.NAME}` are expanded.
    Text(String),
    /// A command (no shell) whose trimmed standard output is the value.
    Command(Vec<String>),
}

/// A reference to another piece of knowledge (`from`).
///
/// Accepts either shorthand `<target>[:<path>][@sha256:<hex>][#<selector>]` strings or
/// full object notation `{ ref = "...", path = "...", revision = "sha256:...", at = ... }`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Reference {
    /// Target path (project-relative or `./`/`../`-relative to `.evid`) or explicit alias ID.
    pub target: String,
    /// Optional file path inside a directory subject.
    pub path: Option<String>,
    /// Optional fixed snapshot revision (`sha256:...`).
    pub revision: Option<ObjectId>,
    /// Optional selector narrowing the referenced subject.
    pub at: Option<Selector>,
}

/// Error parsing a shorthand [`Reference`] string.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid reference `{0}`: {1}")]
pub struct ParseReferenceError(String, String);

impl FromStr for Reference {
    type Err = ParseReferenceError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let err = |msg: &str| ParseReferenceError(s.to_owned(), msg.to_owned());
        if s.trim().is_empty() {
            return Err(err("reference cannot be empty"));
        }
        let (left, at) = match s.split_once('#') {
            Some((l, r)) => {
                let sel = r
                    .parse::<Selector>()
                    .map_err(|e| ParseReferenceError(s.to_owned(), e.to_string()))?;
                (l, Some(sel))
            }
            None => (s, None),
        };
        let (left, revision) = if let Some((before, rev)) = left.rsplit_once('@') {
            let oid = rev.parse::<ObjectId>().map_err(|_| {
                err("invalid revision; expected `sha256:` followed by 64 hex chars")
            })?;
            (before, Some(oid))
        } else {
            (left, None)
        };
        let (target, path) = match left.split_once(':') {
            Some((t, p)) => {
                if p.is_empty() {
                    return Err(err("directory inner path after `:` cannot be empty"));
                }
                (t, Some(p.to_owned()))
            }
            None => (left, None),
        };
        if target.is_empty() {
            return Err(err("reference target cannot be empty"));
        }
        Ok(Self {
            target: target.to_owned(),
            path,
            revision,
            at,
        })
    }
}

impl fmt::Display for Reference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.target)?;
        if let Some(path) = &self.path {
            write!(f, ":{path}")?;
        }
        if let Some(rev) = self.revision {
            write!(f, "@{rev}")?;
        }
        if let Some(at) = &self.at {
            write!(f, "#{at}")?;
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ReferenceObject {
    /// Target path or explicit alias ID.
    #[serde(rename = "ref")]
    #[schemars(length(min = 1))]
    target: String,
    /// For directory subjects: path of the file inside the directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    path: Option<String>,
    /// Fixed version (`sha256:...`). Without it, follows the current version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<SnapshotIdSchema>")]
    revision: Option<ObjectId>,
    /// Part of the referenced subject; only changes of this part count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    at: Option<Selector>,
}

impl Reference {
    /// Creates a reference to the whole current version of `target`.
    pub fn to(target: impl Into<String>) -> Self {
        Self {
            target: target.into(),
            path: None,
            revision: None,
            at: None,
        }
    }

    /// Target string as declared (path or alias ID).
    pub fn target(&self) -> &str {
        &self.target
    }

    /// Path inside a directory subject.
    pub fn path(&self) -> Option<&str> {
        self.path.as_deref()
    }

    /// Selector narrowing the referenced subject.
    pub fn selector(&self) -> Option<&Selector> {
        self.at.as_ref()
    }

    /// Fixed revision, if declared.
    pub fn revision(&self) -> Option<ObjectId> {
        self.revision
    }

    /// The version this reference resolves to.
    pub fn version(&self) -> RefVersion {
        self.revision
            .map_or(RefVersion::Current, RefVersion::Revision)
    }

    /// Whether this reference is fixed to a snapshot revision.
    pub fn is_fixed(&self) -> bool {
        self.revision.is_some()
    }

    /// Canonical textual key: `<target>[:<path>][@<revision>][#<selector>]`.
    pub fn key(&self) -> String {
        if self.can_serialize_shorthand() {
            return self.to_string();
        }
        format!(
            ":{}",
            serde_json::json!([self.target, self.path, self.revision, self.at])
        )
    }

    fn can_serialize_shorthand(&self) -> bool {
        let ok = |s: &str| !s.contains([':', '@', '#']);
        ok(&self.target) && self.path.as_deref().is_none_or(ok)
    }
}

impl Serialize for Reference {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.can_serialize_shorthand() {
            serializer.collect_str(self)
        } else {
            ReferenceObject {
                target: self.target.clone(),
                path: self.path.clone(),
                revision: self.revision,
                at: self.at.clone(),
            }
            .serialize(serializer)
        }
    }
}

impl<'de> Deserialize<'de> for Reference {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ReferenceVisitor;

        impl<'de> serde::de::Visitor<'de> for ReferenceVisitor {
            type Value = Reference;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(
                    "a reference string (`target[:path][@sha256:...][#selector]`) or reference table",
                )
            }

            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
                value.parse().map_err(E::custom)
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                map: A,
            ) -> Result<Self::Value, A::Error> {
                let obj = ReferenceObject::deserialize(
                    serde::de::value::MapAccessDeserializer::new(map),
                )?;
                Ok(Reference {
                    target: obj.target,
                    path: obj.path,
                    revision: obj.revision,
                    at: obj.at,
                })
            }
        }

        deserializer.deserialize_any(ReferenceVisitor)
    }
}

impl JsonSchema for Reference {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Reference".into()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let object = generator.subschema_for::<ReferenceObject>();
        schemars::json_schema!({
            "description": "Reference to another piece of knowledge: shorthand string (`target[:path][@sha256:...][#selector]`) or full object.",
            "anyOf": [
                {
                    "type": "string",
                    "minLength": 1,
                    "description": "Shorthand reference (`target[:path][@sha256:<64hex>][#<selector>]`)."
                },
                object
            ]
        })
    }
}

/// The version a reference resolves to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case", tag = "version", content = "revision")]
pub enum RefVersion {
    /// The current version of the target.
    Current,
    /// A fixed version.
    Revision(ObjectId),
}

/// Subject format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    /// JSON document.
    Json,
    /// JSON Lines (one JSON value per line); schemas apply to each line.
    Jsonl,
    /// TOML document.
    Toml,
    /// YAML document.
    Yaml,
    /// XML document.
    Xml,
    /// HTML document.
    Html,
    /// Comma-separated records.
    Csv,
    /// Tab-separated records.
    Tsv,
    /// Markdown text.
    Markdown,
    /// Plain text.
    Text,
    /// A directory.
    Directory,
    /// Opaque binary data.
    Binary,
}

impl Format {
    /// Infers a format from a file name.
    pub fn from_path(path: &std::path::Path) -> Self {
        if path.is_dir() {
            return Self::Directory;
        }
        match path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("json") => Self::Json,
            Some("jsonl" | "ndjson") => Self::Jsonl,
            Some("toml") => Self::Toml,
            Some("yaml" | "yml") => Self::Yaml,
            Some("xml" | "svg" | "xhtml" | "rss" | "atom") => Self::Xml,
            Some("html" | "htm") => Self::Html,
            Some("csv") => Self::Csv,
            Some("tsv") => Self::Tsv,
            Some("md" | "markdown") => Self::Markdown,
            Some("txt" | "log" | "sql" | "rs" | "py" | "go" | "js" | "ts" | "sh") => Self::Text,
            _ => Self::Binary,
        }
    }

    /// Whether the format has line-oriented text that can be selected.
    pub fn is_text(self) -> bool {
        !matches!(self, Self::Directory | Self::Binary)
    }
}

/// A duration written as text, e.g. `30m`, `6h`, `1d`, `1week`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Interval(pub Duration);

impl fmt::Display for Interval {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match jiff::SignedDuration::try_from(self.0) {
            Ok(d) => write!(f, "{d:#}"),
            Err(_) => write!(f, "{}s", self.0.as_secs()),
        }
    }
}

impl FromStr for Interval {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let invalid = |why: &dyn fmt::Display| format!("invalid interval `{s}`: {why}");
        let span: jiff::Span = s.trim().parse().map_err(|e: jiff::Error| invalid(&e))?;
        let signed = span
            .to_duration(jiff::SpanRelativeTo::days_are_24_hours())
            .map_err(|_| invalid(&"use fixed units (s, m, h, d, w), not months or years"))?;
        if signed.is_zero() {
            return Err(invalid(&"must be positive"));
        }
        Duration::try_from(signed)
            .map(Self)
            .map_err(|_| invalid(&"must be positive"))
    }
}

impl Serialize for Interval {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Interval {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

impl JsonSchema for Interval {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Interval".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "description": "Duration such as `30m`, `6h`, `1d`, `2weeks`.",
            "pattern": "^\\s*[0-9]+\\s*[a-zA-Z]+(\\s*[0-9]+\\s*[a-zA-Z]+)*\\s*$"
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fixed_units() {
        let h = |n: u64| Duration::from_secs(n * 3600);
        for (text, want) in [
            ("30m", Duration::from_mins(30)),
            ("6h", h(6)),
            ("1d", h(24)),
            ("2weeks", h(24 * 14)),
            ("1h 30m", Duration::from_mins(90)),
            ("1 day", h(24)),
        ] {
            assert_eq!(text.parse::<Interval>().map(|i| i.0), Ok(want), "{text}");
        }
    }

    #[test]
    fn rejects_calendar_units_and_non_positive() {
        for text in ["1 month", "1y", "-1h", "0s", "soon", ""] {
            assert!(text.parse::<Interval>().is_err(), "{text}");
        }
    }

    #[test]
    fn displays_friendly() {
        assert_eq!("6h".parse::<Interval>().unwrap().to_string(), "6h");
        assert_eq!("90m".parse::<Interval>().unwrap().to_string(), "1h 30m");
    }

    #[test]
    fn reference_shorthand_round_trips() {
        let fixed = ObjectId::of(b"x");
        let text = format!("src/docs:guide/install.md@{fixed}#xpath://a[@id='1']");
        let r: Reference = text.parse().unwrap();
        assert_eq!(r.target, "src/docs");
        assert_eq!(r.path.as_deref(), Some("guide/install.md"));
        assert_eq!(r.revision, Some(fixed));
        assert_eq!(r.at, Some(Selector::XPath("//a[@id='1']".into())));
        assert_eq!(r.to_string(), text);
    }
}
