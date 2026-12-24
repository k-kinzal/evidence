//! Assessment policy configuration (`[extensions.assess]` in `config.toml` and `[meta.assess]`
//! in `<subject>.evid`).

use evidence::{Error, Knowledge, Project, Result};
use serde::{Deserialize, Serialize};

use crate::{AssessmentFile, DecisionLabel, DecisionStatus, EvaluatedEvidence, Provider};

/// Toggle or detailed table for an evaluation facet in `[meta.assess]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FacetPolicy<T> {
    /// Enable (`true`) or disable (`false`) this evaluation facet.
    Enabled(bool),
    /// Detailed facet configuration overrides.
    Config(T),
}

/// Project/local policy under `[extensions.assess]`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssessPolicy {
    /// Whether entries marked `unreliable`, or resting on one, are permitted during `verify`.
    /// Defaults to `true`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_unreliable: Option<bool>,
    /// Coverage policy and verification thresholds (`[extensions.assess.coverage]`).
    #[serde(default)]
    pub coverage: CoveragePolicy,
    /// Decision evaluator defaults and verification thresholds (`[extensions.assess.decision]`).
    #[serde(default)]
    pub decision: DecisionPolicy,
}

/// Per-subject overrides under `[meta.assess]` in `<subject>.evid`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MetaAssess {
    /// Subject-specific override of `allow_unreliable`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_unreliable: Option<bool>,
    /// Subject-specific coverage toggle or overrides (`coverage = false` or `[meta.assess.coverage]`).
    #[serde(default)]
    pub coverage: Option<FacetPolicy<CoveragePolicy>>,
    /// Subject-specific decision toggle or overrides (`decision = false` or `[meta.assess.decision]`).
    #[serde(default)]
    pub decision: Option<FacetPolicy<DecisionPolicy>>,
}

/// `[extensions.assess.coverage]` / `[meta.assess.coverage]`
///
/// Configures broad-range detection and optional pass/fail coverage thresholds for `verify`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoveragePolicy {
    /// Whether structural coverage is evaluated during `verify`. Defaults to `true`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// Share (`0.0..=1.0`) of a file's non-blank lines above which a range is broad. Defaults to `0.5`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub broad_share: Option<f64>,
    /// Files with fewer non-blank lines are never broad. Defaults to `40`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub broad_min_lines: Option<usize>,
    /// Minimum matched line percentage (`0.0..=100.0`) required by `verify`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    /// Minimum narrow matched line percentage (`0.0..=100.0`) required by `verify`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub narrow_min: Option<f64>,
    /// Whether broad selections are permitted during `verify`. Defaults to `true`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_broad: Option<bool>,
}

impl CoveragePolicy {
    /// Default of `broad_share`.
    pub const DEFAULT_BROAD_SHARE: f64 = crate::records::DEFAULT_BROAD_SHARE;
    /// Default of `broad_min_lines`.
    pub const DEFAULT_BROAD_MIN_LINES: usize = crate::records::DEFAULT_BROAD_MIN_LINES;

    /// Effective `broad_share`.
    #[must_use]
    pub fn effective_broad_share(&self) -> f64 {
        self.broad_share.unwrap_or(Self::DEFAULT_BROAD_SHARE)
    }

    /// Effective `broad_min_lines`.
    #[must_use]
    pub fn effective_broad_min_lines(&self) -> usize {
        self.broad_min_lines
            .unwrap_or(Self::DEFAULT_BROAD_MIN_LINES)
    }

    /// Whether `lines` non-blank lines of a file of `total` non-blank lines are broad.
    #[must_use]
    pub fn is_broad(&self, lines: usize, total: usize) -> bool {
        total >= self.effective_broad_min_lines()
            && crate::records::share(lines, total) > self.effective_broad_share()
    }

    fn validate(&self, origin: &str) -> Result<()> {
        if self.broad_share.is_some_and(|v| !(0.0..=1.0).contains(&v)) {
            return Err(Error::Config(format!(
                "{origin}: coverage.broad_share must be between 0 and 1"
            )));
        }
        if self.min.is_some_and(|v| !(0.0..=100.0).contains(&v)) {
            return Err(Error::Config(format!(
                "{origin}: coverage.min must be between 0 and 100"
            )));
        }
        if self.narrow_min.is_some_and(|v| !(0.0..=100.0).contains(&v)) {
            return Err(Error::Config(format!(
                "{origin}: coverage.narrow_min must be between 0 and 100"
            )));
        }
        Ok(())
    }

    fn merge_from(&mut self, over: &Self) {
        if over.enabled.is_some() {
            self.enabled = over.enabled;
        }
        if over.broad_share.is_some() {
            self.broad_share = over.broad_share;
        }
        if over.broad_min_lines.is_some() {
            self.broad_min_lines = over.broad_min_lines;
        }
        if over.min.is_some() {
            self.min = over.min;
        }
        if over.narrow_min.is_some() {
            self.narrow_min = over.narrow_min;
        }
        if over.allow_broad.is_some() {
            self.allow_broad = over.allow_broad;
        }
    }
}

/// `[extensions.assess.decision]` / `[meta.assess.decision]`
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionPolicy {
    /// Whether Decision evaluation runs during `verify` when manual citations exist. Defaults to `true`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// Default Decision API provider.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<Provider>,
    /// Default Decision API endpoint URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    /// Default model or deployment name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Environment variable holding the API credential.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key_env: Option<String>,
    /// Maximum entries sharing identical citations grouped into a single request (`1..=64`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub questions_per_request: Option<u16>,
    /// Maximum concurrent requests in flight (`1..=64`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jobs: Option<u16>,
    /// Per-request HTTP deadline in seconds (`>= 1`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout: Option<u32>,
    /// Labels allowed in `decision` and `verify`. By default any assessed label passes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_labels: Option<Vec<DecisionLabel>>,
}

impl DecisionPolicy {
    pub(crate) fn rejection(&self, claim: &EvaluatedEvidence) -> Option<String> {
        match (claim.status, claim.label) {
            (DecisionStatus::Refused, _) => Some(format!("entry `{}` was refused", claim.key())),
            (DecisionStatus::Assessed, Some(label))
                if self
                    .allow_labels
                    .as_ref()
                    .is_some_and(|allowed| !allowed.contains(&label)) =>
            {
                Some(format!(
                    "entry `{}` received disallowed label `{label}`",
                    claim.key()
                ))
            }
            (DecisionStatus::Assessed, None) => {
                Some(format!("entry `{}` has no label", claim.key()))
            }
            (DecisionStatus::Assessed, Some(_)) => None,
        }
    }

    fn validate(&self, origin: &str) -> Result<()> {
        if self
            .questions_per_request
            .is_some_and(|v| !(1..=64).contains(&v))
        {
            return Err(Error::Config(format!(
                "{origin}: decision.questions_per_request must be in 1..=64"
            )));
        }
        if self.jobs.is_some_and(|v| !(1..=64).contains(&v)) {
            return Err(Error::Config(format!(
                "{origin}: decision.jobs must be in 1..=64"
            )));
        }
        if self.timeout == Some(0) {
            return Err(Error::Config(format!(
                "{origin}: decision.timeout must be positive"
            )));
        }
        Ok(())
    }

    fn merge_from(&mut self, over: &Self) {
        if over.enabled.is_some() {
            self.enabled = over.enabled;
        }
        if over.provider.is_some() {
            self.provider = over.provider;
        }
        if over.endpoint.is_some() {
            self.endpoint.clone_from(&over.endpoint);
        }
        if over.model.is_some() {
            self.model.clone_from(&over.model);
        }
        if over.api_key_env.is_some() {
            self.api_key_env.clone_from(&over.api_key_env);
        }
        if over.questions_per_request.is_some() {
            self.questions_per_request = over.questions_per_request;
        }
        if over.jobs.is_some() {
            self.jobs = over.jobs;
        }
        if over.timeout.is_some() {
            self.timeout = over.timeout;
        }
        if over.allow_labels.is_some() {
            self.allow_labels.clone_from(&over.allow_labels);
        }
    }
}

/// Loads `[extensions.assess.coverage]` from the effective project configuration.
pub fn load(project: &Project) -> Result<CoveragePolicy> {
    Ok(load_assess(project)?.coverage)
}

/// Loads the full `[extensions.assess]` policy from the effective project configuration.
pub fn load_assess(project: &Project) -> Result<AssessPolicy> {
    let value = project.config().get("extensions.assess");
    let policy: AssessPolicy = value
        .map(serde_json::from_value)
        .transpose()
        .map_err(|error| Error::Config(format!("assess: {error}")))?
        .unwrap_or_default();
    policy.coverage.validate("extensions.assess")?;
    policy.decision.validate("extensions.assess")?;
    Ok(policy)
}

/// Resolves the effective policy for `knowledge` by overlaying `[meta.assess]` onto `base`.
pub fn load_for_knowledge(base: &AssessPolicy, knowledge: &Knowledge) -> Result<AssessPolicy> {
    let mut effective = base.clone();
    let Some(raw) = knowledge.definition.meta.get("assess") else {
        return Ok(effective);
    };
    let origin = format!("{} [meta.assess]", knowledge.evid_rel);
    let meta: MetaAssess = serde_json::from_value(raw.clone())
        .map_err(|error| Error::Config(format!("{origin}: {error}")))?;
    if meta.allow_unreliable.is_some() {
        effective.allow_unreliable = meta.allow_unreliable;
    }
    if let Some(cov) = meta.coverage {
        match cov {
            FacetPolicy::Enabled(enabled) => effective.coverage.enabled = Some(enabled),
            FacetPolicy::Config(over) => {
                over.validate(&origin)?;
                effective.coverage.merge_from(&over);
            }
        }
    }
    if let Some(dec) = meta.decision {
        match dec {
            FacetPolicy::Enabled(enabled) => effective.decision.enabled = Some(enabled),
            FacetPolicy::Config(over) => {
                over.validate(&origin)?;
                effective.decision.merge_from(&over);
            }
        }
    }
    Ok(effective)
}

impl AssessPolicy {
    /// Applies the configured thresholds and allowed labels to the checks in a report.
    /// This reads the recorded observations without calling the evaluator or changing any pin.
    pub fn failures(&self, file: &AssessmentFile) -> Vec<String> {
        let mut reasons = Vec::new();
        if self.allow_unreliable == Some(false) {
            reasons.extend(
                file.unreliable
                    .iter()
                    .map(|entry| format!("entry `{entry}` rests on unreliable evidence")),
            );
        }
        if let Some(cov) = &file.coverage {
            for (name, share, minimum) in [
                ("coverage", cov.ratio(), self.coverage.min),
                (
                    "narrow coverage",
                    cov.narrow_ratio(),
                    self.coverage.narrow_min,
                ),
            ] {
                if let Some(min) = minimum.filter(|&min| below_minimum(share, min)) {
                    let pct = share * 100.0;
                    reasons.push(format!("{name} {pct:.1}% is below minimum {min:.1}%"));
                }
            }
            if self.coverage.allow_broad == Some(false) && !cov.broad.is_empty() {
                reasons.push(format!("{} broad range(s) detected", cov.broad.len()));
            }
        }
        reasons.extend(
            file.decision
                .iter()
                .flat_map(|decision| &decision.evidence)
                .filter_map(|entry| self.decision.rejection(entry)),
        );
        reasons
    }
}

/// Compare a measured share (0–1) to a minimum percentage (0–100) before rounding.
pub fn below_minimum(share: f64, minimum: f64) -> bool {
    share * 100.0 + 1e-9 < minimum
}
