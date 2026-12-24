//! Types, validation, TOML serialization, and JSON Schema of assessment files (`*.asse`).

use std::fmt;
use std::path::{Path, PathBuf};

use clap::ValueEnum;
use evidence::Knowledge;
use evidence::format::{ObjectId, Reference, Selector, SnapshotIdSchema, TimestampSchema};
use jiff::Timestamp;
use num::{ToPrimitive, rational::Ratio};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Canonical `$schema` URL and format version for `.asse` evaluation reports.
pub const ASSE_SCHEMA_URL: &str = "https://evidence-cli.github.io/schemas/v1/asse.schema.json";

/// Provider of an external Decision API.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    ValueEnum,
    Serialize,
    Deserialize,
    JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum Provider {
    /// Typesafe JEV `SystemOne` API.
    Jev,
    /// `OpenAI` Decisions API.
    Openai,
    /// Google Gemini Decisions API.
    Gemini,
    /// Azure AI Foundry `SystemOne` API.
    Foundry,
    /// Azure `OpenAI` Decisions API.
    AzureOpenai,
    /// Cloudflare Workers AI `SystemOne` API.
    Cloudflare,
    /// Local Ollama `SystemOne` API.
    Ollama,
    /// Local vLLM `SystemOne` API.
    Vllm,
    /// Local llama.cpp `SystemOne` API.
    LlamaCpp,
    /// Generic `SystemOne` Decision API.
    SystemOne,
}

impl Provider {
    /// Canonical kebab-case provider name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Jev => "jev",
            Self::Openai => "openai",
            Self::Gemini => "gemini",
            Self::Foundry => "foundry",
            Self::AzureOpenai => "azure-openai",
            Self::Cloudflare => "cloudflare",
            Self::Ollama => "ollama",
            Self::Vllm => "vllm",
            Self::LlamaCpp => "llama-cpp",
            Self::SystemOne => "system-one",
        }
    }
}

impl fmt::Display for Provider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Default maximum number of evidence entries sharing identical citations grouped per request.
pub const DEFAULT_QUESTIONS_PER_REQUEST: u16 = 16;

/// An evaluation of one subject version. Checking recorded excerpts requires the
/// referenced snapshots. Recomputing coverage also requires the historical project state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(
    title = "Assessment file",
    description = "Evaluation of one subject version, with observed coverage and evaluator answers. Recomputing coverage requires the corresponding project state."
)]
pub struct AssessmentFile {
    /// Schema URL declaring the `.asse` format version.
    #[serde(rename = "$schema")]
    pub schema_url: String,
    /// Subject path relative to this `.asse` file's directory (or absolute) when not using the
    /// standard `<subject>.asse` sidecar layout.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub subject: Option<String>,
    /// Content identity (`sha256:...`) of the evaluated subject version.
    #[schemars(with = "SnapshotIdSchema")]
    pub snapshot: ObjectId,
    /// Canonical fingerprint (`sha256:...`) of the evaluated `.evid` declaration (excluding `[meta]`).
    #[schemars(with = "SnapshotIdSchema")]
    pub definition: ObjectId,
    /// Keys of the entries that were marked `unreliable`, or rested on an entry that was.
    /// The reasons stay in the definitions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unreliable: Vec<String>,
    /// Deterministic structural coverage and specificity evaluation of the subject.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage: Option<CoverageAssessment>,
    /// Semantic evaluations performed by Decision evaluators (`[decision]` or `[[decision]]`).
    #[serde(default, skip_serializing_if = "DecisionSet::is_empty")]
    pub decision: DecisionSet,
}

impl AssessmentFile {
    /// Whether verification produced coverage, an evaluator response (including refusals),
    /// or an unreliable entry.
    #[must_use]
    pub fn has_observations(&self) -> bool {
        self.coverage.is_some() || !self.decision.is_empty() || !self.unreliable.is_empty()
    }

    /// A dedicated `.evid` file owns the matching `.asse` path. A template has no
    /// subject of its own, so each member's report goes beside that member's subject.
    #[must_use]
    pub fn sidecar_path(knowledge: &Knowledge) -> PathBuf {
        if let Some(path) = knowledge.definition_path() {
            return path.with_extension("asse");
        }
        let mut name = knowledge.subject_path.as_os_str().to_owned();
        name.push(".asse");
        PathBuf::from(name)
    }

    /// Validates structural invariants of this evaluation report.
    pub fn validate(&self) -> evidence::Result<()> {
        if self.schema_url != ASSE_SCHEMA_URL {
            return Err(evidence::Error::Invalid(format!(
                "unsupported `$schema` `{}` (expected `{ASSE_SCHEMA_URL}`)",
                self.schema_url
            )));
        }
        if let Some(subject) = &self.subject
            && subject.trim().is_empty()
        {
            return Err(evidence::Error::Invalid(
                "assessment `subject` cannot be empty".into(),
            ));
        }
        if let Some(cov) = &self.coverage {
            cov.validate()?;
        }
        for dec in &self.decision {
            dec.validate()?;
        }
        Ok(())
    }

    /// Serializes this evaluation report as canonical pretty TOML after validating invariants.
    pub fn to_toml(&self) -> evidence::Result<String> {
        self.validate()?;
        let mut out =
            toml::to_string_pretty(self).map_err(|e| evidence::Error::Invalid(e.to_string()))?;
        if !out.ends_with('\n') {
            out.push('\n');
        }
        Ok(out)
    }

    /// Parses and validates a TOML `.asse` evaluation report.
    pub fn parse(text: &str) -> evidence::Result<Self> {
        let file: Self =
            toml::from_str(text).map_err(|e| evidence::Error::Invalid(e.to_string()))?;
        file.validate()?;
        Ok(file)
    }

    /// Reads and validates an `.asse` file if it exists (`Ok(None)` when absent).
    pub fn read(path: &Path) -> evidence::Result<Option<Self>> {
        match std::fs::symlink_metadata(path) {
            Ok(meta) if meta.is_file() => {}
            Ok(_) => {
                return Err(evidence::Error::Invalid(format!(
                    "{} is not a regular file",
                    path.display()
                )));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => {
                return Err(evidence::Error::Io {
                    path: path.to_path_buf(),
                    source: e,
                });
            }
        }
        let text = std::fs::read_to_string(path).map_err(|source| evidence::Error::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Self::parse(&text)
            .map(Some)
            .map_err(|e| evidence::Error::Invalid(format!("{}: {e}", path.display())))
    }

    /// Reads the sidecar for `knowledge`. A previous evaluation may have a different
    /// snapshot or definition, but it must still refer to this subject.
    pub fn read_knowledge(knowledge: &Knowledge) -> evidence::Result<Option<Self>> {
        Self::read_for(&Self::sidecar_path(knowledge), knowledge)
    }

    pub(crate) fn read_for(path: &Path, knowledge: &Knowledge) -> evidence::Result<Option<Self>> {
        let Some(report) = Self::read(path)? else {
            return Ok(None);
        };
        let subject = match &report.subject {
            Some(subject) => path.with_file_name(subject),
            None => path.with_extension(""),
        };
        if subject != knowledge.subject_path
            && !subject.canonicalize().is_ok_and(|actual| {
                knowledge
                    .subject_path
                    .canonicalize()
                    .is_ok_and(|expected| actual == expected)
            })
        {
            return Err(evidence::Error::Conflict(format!(
                "{} refers to another subject ({})",
                path.display(),
                subject.display()
            )));
        }
        Ok(Some(report))
    }
}

// Omitted measurements use the defaults of the assessment file format.
pub(crate) const DEFAULT_BROAD_SHARE: f64 = 0.5;
pub(crate) const DEFAULT_BROAD_MIN_LINES: usize = 40;

fn default_broad_share() -> f64 {
    DEFAULT_BROAD_SHARE
}

fn default_broad_min_lines() -> usize {
    DEFAULT_BROAD_MIN_LINES
}

const IS_DEFAULT_BROAD_SHARE: fn(&f64) -> bool =
    |value| value.to_bits() == DEFAULT_BROAD_SHARE.to_bits();
const IS_DEFAULT_BROAD_MIN_LINES: fn(&usize) -> bool = |value| *value == DEFAULT_BROAD_MIN_LINES;
pub(crate) const IS_ZERO: fn(&usize) -> bool = |value| *value == 0;

pub(crate) fn share(n: usize, total: usize) -> f64 {
    if total == 0 {
        0.0
    } else {
        // Round the ratio once, even when individual counts exceed f64 precision.
        Ratio::new_raw(n, total).to_f64().unwrap_or_default()
    }
}

/// Deterministic structural coverage and specificity evaluation (`[coverage]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CoverageAssessment {
    /// Share (`0.0..=1.0`) of counted non-blank lines above which a selection is broad.
    #[serde(
        default = "default_broad_share",
        skip_serializing_if = "IS_DEFAULT_BROAD_SHARE"
    )]
    #[schemars(range(min = 0.0, max = 1.0))]
    pub broad_share: f64,
    /// Minimum counted non-blank lines before a file can have broad ranges.
    #[serde(
        default = "default_broad_min_lines",
        skip_serializing_if = "IS_DEFAULT_BROAD_MIN_LINES"
    )]
    pub broad_min_lines: usize,
    /// Counted non-blank lines covered by matched evidence entries.
    pub matched: usize,
    /// Counted non-blank lines covered by suspect evidence entries.
    #[serde(default, skip_serializing_if = "IS_ZERO")]
    pub suspect: usize,
    /// Counted non-blank lines covered by stale or unpinned evidence entries.
    #[serde(default, skip_serializing_if = "IS_ZERO")]
    pub stale: usize,
    /// Counted non-blank lines covered by broken evidence entries.
    #[serde(default, skip_serializing_if = "IS_ZERO")]
    pub broken: usize,
    /// Counted non-blank lines covered by no evidence entry.
    pub uncovered: usize,
    /// Counted non-blank lines covered by matched non-broad evidence entries.
    pub narrow_matched: usize,
    /// 1-based inclusive line ranges (`"N"` or `"START-END"`) containing uncovered non-blank lines.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub uncovered_lines: Vec<String>,
    /// Broad selections detected in this subject's evidence entries or their cited `from` references.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub broad: Vec<BroadFinding>,
}

impl CoverageAssessment {
    /// Total counted non-blank lines of the subject.
    #[must_use]
    pub fn total(&self) -> usize {
        self.matched + self.suspect + self.stale + self.broken + self.uncovered
    }

    /// Share (`0.0..=1.0`) of counted non-blank lines in matched entries.
    #[must_use]
    pub fn ratio(&self) -> f64 {
        share(self.matched, self.total())
    }

    /// Share (`0.0..=1.0`) of counted non-blank lines in matched non-broad entries.
    #[must_use]
    pub fn narrow_ratio(&self) -> f64 {
        share(self.narrow_matched, self.total())
    }

    fn validate(&self) -> evidence::Result<()> {
        if !(0.0..=1.0).contains(&self.broad_share) {
            return Err(evidence::Error::Invalid(
                "coverage.broad_share must be in 0.0..=1.0".into(),
            ));
        }
        if self.narrow_matched > self.total() {
            return Err(evidence::Error::Invalid(
                "coverage.narrow_matched cannot exceed the total line count".into(),
            ));
        }
        for range in self
            .uncovered_lines
            .iter()
            .chain(self.broad.iter().map(|b| &b.lines))
        {
            range
                .parse::<evidence::format::LineRange>()
                .map_err(|e| evidence::Error::Invalid(e.to_string()))?;
        }
        for finding in &self.broad {
            if finding.selected == 0 || finding.selected > finding.total {
                return Err(evidence::Error::Invalid(
                    "coverage.broad entry has invalid selected/total line counts".into(),
                ));
            }
            if let Some(reference) = &finding.from
                && !reference.is_fixed()
            {
                return Err(evidence::Error::Invalid(format!(
                    "coverage.broad reference `{reference}` must include a fixed `@sha256:...` revision"
                )));
            }
        }
        Ok(())
    }
}

/// A broad selection detected on the subject or on one of its cited references (`[[coverage.broad]]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BroadFinding {
    /// Explicit `id` of the evidence entry in `.evid`, when declared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Selector `at` of the evidence entry on this subject, when declared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Selector>,
    /// Fixed reference (`<target>[:<path>]@sha256:<snapshot>[#<at>]`) when a cited `from` selection
    /// is broad; omitted when the entry's own `at` range on the subject is broad.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Reference>,
    /// 1-based inclusive line range (`"N"` or `"START-END"`) of the broad selection.
    #[schemars(length(min = 1))]
    pub lines: String,
    /// Counted non-blank lines inside the selection.
    pub selected: usize,
    /// Total counted non-blank lines of the measured file.
    pub total: usize,
}

impl BroadFinding {
    /// Display key for the owning evidence entry (`id`, else `at`, else `"whole"`).
    #[must_use]
    pub fn entry_key(&self) -> String {
        if let Some(id) = &self.id {
            return id.clone();
        }
        self.at
            .as_ref()
            .map_or_else(|| "whole".to_owned(), ToString::to_string)
    }
}

/// Single `[decision]` or multiple `[[decision]]` semantic evaluations.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DecisionSet(pub Vec<DecisionAssessment>);

impl DecisionSet {
    /// Whether no decision evaluations are recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Number of decision evaluations.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Iterates over every decision evaluation.
    pub fn iter(&self) -> std::slice::Iter<'_, DecisionAssessment> {
        self.0.iter()
    }

    /// Underlying slice.
    #[must_use]
    pub fn as_slice(&self) -> &[DecisionAssessment] {
        &self.0
    }
}

impl<'a> IntoIterator for &'a DecisionSet {
    type Item = &'a DecisionAssessment;
    type IntoIter = std::slice::Iter<'a, DecisionAssessment>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl Serialize for DecisionSet {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0.len() == 1 {
            self.0[0].serialize(serializer)
        } else {
            self.0.serialize(serializer)
        }
    }
}

impl<'de> Deserialize<'de> for DecisionSet {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct DecisionSetVisitor;

        impl<'de> serde::de::Visitor<'de> for DecisionSetVisitor {
            type Value = DecisionSet;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a `[decision]` table or `[[decision]]` array of tables")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                map: A,
            ) -> Result<Self::Value, A::Error> {
                let entry = DecisionAssessment::deserialize(
                    serde::de::value::MapAccessDeserializer::new(map),
                )?;
                Ok(DecisionSet(vec![entry]))
            }

            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                seq: A,
            ) -> Result<Self::Value, A::Error> {
                let entries = Vec::<DecisionAssessment>::deserialize(
                    serde::de::value::SeqAccessDeserializer::new(seq),
                )?;
                Ok(DecisionSet(entries))
            }
        }

        deserializer.deserialize_any(DecisionSetVisitor)
    }
}

impl JsonSchema for DecisionSet {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "DecisionSet".into()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let item = generator.subschema_for::<DecisionAssessment>();
        schemars::json_schema!({
            "description": "Single `[decision]` evaluation or array of `[[decision]]` evaluations.",
            "anyOf": [
                item,
                {
                    "type": "array",
                    "items": item
                }
            ]
        })
    }
}

/// One semantic evaluation performed with a Decision API (`[decision]` / `[[decision]]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DecisionAssessment {
    /// Evaluation kind defining the question template and rubric (e.g. `"citation-correctness"`).
    #[schemars(length(min = 1))]
    pub kind: String,
    /// Decision API provider / protocol used.
    pub provider: Provider,
    /// Model or deployment identifier evaluated.
    #[schemars(length(min = 1))]
    pub model: String,
    /// Self-reported UTC timestamp when the evaluation was performed.
    #[schemars(with = "TimestampSchema")]
    pub timestamp: Timestamp,
    /// Maximum entries sharing identical citation excerpts grouped per request (omitted when `16`
    /// or when at most one entry was evaluated).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = 64))]
    pub questions_per_request: Option<u16>,
    /// Evaluated manual evidence entries in `.evid` declaration order.
    #[schemars(length(min = 1))]
    pub evidence: Vec<EvaluatedEvidence>,
}

impl DecisionAssessment {
    /// Effective `questions_per_request` parameter (`16` when omitted).
    #[must_use]
    pub fn effective_questions_per_request(&self) -> u16 {
        self.questions_per_request
            .unwrap_or(DEFAULT_QUESTIONS_PER_REQUEST)
    }

    fn validate(&self) -> evidence::Result<()> {
        if self.kind.trim().is_empty() || self.model.trim().is_empty() {
            return Err(evidence::Error::Invalid(
                "decision `kind` and `model` must not be empty".into(),
            ));
        }
        if let Some(qpr) = self.questions_per_request
            && !(1..=64).contains(&qpr)
        {
            return Err(evidence::Error::Invalid(
                "decision.questions_per_request must be in 1..=64".into(),
            ));
        }
        if self.evidence.is_empty() {
            return Err(evidence::Error::Invalid(
                "decision.evidence must contain at least one entry".into(),
            ));
        }
        for entry in &self.evidence {
            entry.validate()?;
        }
        Ok(())
    }
}

/// Execution status of one evaluated evidence entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DecisionStatus {
    /// The evaluator supplied a valid classification and probability distribution.
    Assessed,
    /// The evaluator explicitly declined to answer.
    Refused,
}

/// Classification label for `citation-correctness`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DecisionLabel {
    /// Citations establish every material part and contradict none.
    Supported,
    /// Citations establish at least one material part, leave another open, and contradict none.
    Partial,
    /// Citations establish none of the material parts and do not show the opposite.
    Insufficient,
    /// An excerpt explicitly shows the opposite of a material part under the same conditions.
    Contradicted,
}

impl DecisionLabel {
    /// Canonical lowercase label string.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Supported => "supported",
            Self::Partial => "partial",
            Self::Insufficient => "insufficient",
            Self::Contradicted => "contradicted",
        }
    }
}

impl fmt::Display for DecisionLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Calibrated probability distribution over the four `citation-correctness` labels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DecisionProbabilities {
    /// Probability of `supported`.
    #[schemars(range(min = 0.0, max = 1.0))]
    pub supported: f64,
    /// Probability of `partial`.
    #[schemars(range(min = 0.0, max = 1.0))]
    pub partial: f64,
    /// Probability of `insufficient`.
    #[schemars(range(min = 0.0, max = 1.0))]
    pub insufficient: f64,
    /// Probability of `contradicted`.
    #[schemars(range(min = 0.0, max = 1.0))]
    pub contradicted: f64,
}

impl DecisionProbabilities {
    /// Probability assigned to `label`.
    #[must_use]
    pub fn get(&self, label: DecisionLabel) -> f64 {
        match label {
            DecisionLabel::Supported => self.supported,
            DecisionLabel::Partial => self.partial,
            DecisionLabel::Insufficient => self.insufficient,
            DecisionLabel::Contradicted => self.contradicted,
        }
    }

    /// Checks that all probabilities lie in `0.0..=1.0`, sum to `1.0` within `0.02`, and give
    /// `chosen` a probability at least as large as every other label.
    #[must_use]
    pub fn is_valid_for(&self, chosen: DecisionLabel) -> bool {
        let values = [
            self.supported,
            self.partial,
            self.insufficient,
            self.contradicted,
        ];
        let selected = self.get(chosen);
        let mut sum = 0.0;
        for p in values {
            if !(0.0..=1.0).contains(&p) || p > selected {
                return false;
            }
            sum += p;
        }
        (sum - 1.0).abs() <= 0.02 + f64::EPSILON
    }
}

/// One cited reference pinned to its exact evaluated snapshot and extracted fragment digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CitedFragment {
    /// Cited reference (`<target>[:<path>]@sha256:<snapshot>[#<at>]`) with fixed `@sha256:...` revision.
    #[serde(rename = "ref")]
    pub reference: Reference,
    /// Content digest (`sha256:...`) of the exact extracted citation text evaluated.
    #[schemars(with = "SnapshotIdSchema")]
    pub fragment: ObjectId,
}

/// One evaluated manual evidence entry (`[[decision.evidence]]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EvaluatedEvidence {
    /// Explicit `id` of the evidence entry in `.evid`, when declared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Selector `at` on the subject; omitted when covering the whole subject.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Selector>,
    /// Canonical fingerprint (`sha256:...`) of the `.evid` evidence entry declaration.
    #[schemars(with = "SnapshotIdSchema")]
    pub definition: ObjectId,
    /// Content digest (`sha256:...`) of the exact extracted statement text evaluated.
    #[schemars(with = "SnapshotIdSchema")]
    pub fragment: ObjectId,
    /// Execution status (`"assessed"` or `"refused"`).
    pub status: DecisionStatus,
    /// Chosen classification label when `status = "assessed"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<DecisionLabel>,
    /// Optional evaluator-reported confidence in `0.0..=1.0` when `status = "assessed"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0.0, max = 1.0))]
    pub confidence: Option<f64>,
    /// Class probability distribution when `status = "assessed"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub probabilities: Option<DecisionProbabilities>,
    /// Exact cited grounds (`<target>[:<path>]@sha256:<snapshot>[#<at>]`) and their fragment digests.
    #[schemars(length(min = 1))]
    pub from: Vec<CitedFragment>,
}

impl EvaluatedEvidence {
    /// Entry key matching `.evid` (`id`, else normalized `at` selector, else `"whole"`).
    #[must_use]
    pub fn key(&self) -> String {
        if let Some(id) = &self.id {
            return id.clone();
        }
        self.at
            .as_ref()
            .map_or_else(|| "whole".to_owned(), ToString::to_string)
    }

    fn validate(&self) -> evidence::Result<()> {
        if self.from.is_empty() {
            return Err(evidence::Error::Invalid(format!(
                "decision.evidence `{}` must cite at least one `from` reference",
                self.key()
            )));
        }
        for ground in &self.from {
            if !ground.reference.is_fixed() {
                return Err(evidence::Error::Invalid(format!(
                    "decision.evidence `{}` reference `{}` must include a fixed `@sha256:...` revision",
                    self.key(),
                    ground.reference
                )));
            }
        }
        match self.status {
            DecisionStatus::Assessed => {
                let (Some(label), Some(probs)) = (self.label, self.probabilities) else {
                    return Err(evidence::Error::Invalid(format!(
                        "assessed entry `{}` requires `label` and `probabilities`",
                        self.key()
                    )));
                };
                if !probs.is_valid_for(label) {
                    return Err(evidence::Error::Invalid(format!(
                        "assessed entry `{}` has invalid probability distribution for `{label}`",
                        self.key()
                    )));
                }
                if let Some(c) = self.confidence
                    && !(0.0..=1.0).contains(&c)
                {
                    return Err(evidence::Error::Invalid(format!(
                        "assessed entry `{}` confidence must be in 0.0..=1.0",
                        self.key()
                    )));
                }
            }
            DecisionStatus::Refused => {
                if self.label.is_some() || self.probabilities.is_some() || self.confidence.is_some()
                {
                    return Err(evidence::Error::Invalid(format!(
                        "refused entry `{}` cannot set `label`, `probabilities`, or `confidence`",
                        self.key()
                    )));
                }
            }
        }
        Ok(())
    }
}

/// JSON Schema of assessment files (`*.asse`).
#[must_use]
pub fn asse_schema() -> serde_json::Value {
    let schema = schemars::generate::SchemaSettings::draft2020_12()
        .into_generator()
        .into_root_schema_for::<AssessmentFile>();
    let mut value = schema.to_value();
    strip_null(&mut value);
    if let Some(obj) = value.as_object_mut() {
        obj.insert(
            "$id".into(),
            serde_json::Value::String(ASSE_SCHEMA_URL.into()),
        );
    }
    value["properties"]["$schema"]["const"] = serde_json::json!(ASSE_SCHEMA_URL);
    value
}

/// TOML has no `null`: optional fields are simply omitted when unset.
fn strip_null(value: &mut serde_json::Value) {
    use serde_json::Value;
    match value {
        Value::Object(map) => {
            if let Some(Value::Array(types)) = map.get_mut("type") {
                types.retain(|t| t != "null");
                if types.len() == 1 {
                    let only = types.remove(0);
                    map.insert("type".into(), only);
                }
            }
            if let Some(Value::Array(alts)) = map.get("anyOf") {
                let non_null: Vec<Value> = alts
                    .iter()
                    .filter(|a| a.get("type").is_none_or(|t| t != "null"))
                    .cloned()
                    .collect();
                if non_null.len() == 1 && alts.len() == 2 {
                    map.remove("anyOf");
                    if let Value::Object(inner) = &non_null[0] {
                        for (k, v) in inner {
                            map.entry(k.clone()).or_insert_with(|| v.clone());
                        }
                    }
                }
            }
            for v in map.values_mut() {
                strip_null(v);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(strip_null),
        _ => {}
    }
}
