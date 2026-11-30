//! Assessment policy for counting coverage.

use evidence::{Error, Project, Result};
use serde::{Deserialize, Serialize};

/// `[coverage]`
///
/// A claim whose range, or a reference whose selection, takes more than `broad_share` of a
/// file's non-blank lines is *broad*: one claim backing a whole document, or one reference
/// using a whole document, raises coverage without saying which part supports what. Broad
/// claims and references are reported, and coverage is also given without them (`narrow`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoverageConfig {
    /// Share (0.0–1.0) of a file's non-blank lines above which a range is broad. Defaults to
    /// `0.5`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub broad_share: Option<f64>,
    /// Files with fewer non-blank lines are never broad (selecting all of a short file is
    /// precise). Defaults to `40`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub broad_min_lines: Option<usize>,
}

impl CoverageConfig {
    /// Default of `broad_share`.
    pub const DEFAULT_BROAD_SHARE: f64 = 0.5;
    /// Default of `broad_min_lines`.
    pub const DEFAULT_BROAD_MIN_LINES: usize = 40;

    /// Whether `lines` non-blank lines of a file of `total` non-blank lines are broad.
    #[allow(clippy::cast_precision_loss)]
    pub fn is_broad(&self, lines: usize, total: usize) -> bool {
        total
            >= self
                .broad_min_lines
                .unwrap_or(Self::DEFAULT_BROAD_MIN_LINES)
            && lines as f64 > self.broad_share.unwrap_or(Self::DEFAULT_BROAD_SHARE) * total as f64
    }
}

/// Loads the owning extension configuration from the effective project configuration.
pub fn load(project: &Project) -> Result<CoverageConfig> {
    let config = project.config();
    let value = config
        .get("extensions.assess.coverage")
        .or_else(|| config.get("coverage"));
    let config: CoverageConfig = value
        .map(serde_json::from_value)
        .transpose()
        .map_err(|error| Error::Config(format!("coverage: {error}")))?
        .unwrap_or_default();
    if config
        .broad_share
        .is_some_and(|value| !(0.0..=1.0).contains(&value))
    {
        return Err(Error::Config(
            "coverage.broad_share must be between 0 and 1".into(),
        ));
    }
    Ok(config)
}
