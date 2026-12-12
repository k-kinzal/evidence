//! Presentation metadata interpreted by the wiki.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Page metadata read from `[meta]` of an evidence file.
///
/// Unknown fields under `[meta]` are ignored so other tools and extensions can store their own
/// metadata alongside wiki fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub(crate) struct PageMeta {
    /// Human-readable title.
    #[serde(default)]
    pub(crate) title: Option<String>,
    /// One-line description.
    #[serde(default)]
    pub(crate) description: Option<String>,
    /// Free-form tags.
    #[serde(default)]
    pub(crate) tags: Vec<String>,
    /// Author, e.g. `ai:claude` or `human`.
    #[serde(default)]
    pub(crate) author: Option<String>,
    /// Wiki-specific presentation metadata (`[meta.wiki]`).
    #[serde(default)]
    pub(crate) wiki: WikiPage,
}

impl PageMeta {
    pub(crate) fn read(file: &evidence::format::EvidenceFile) -> serde_json::Result<Self> {
        if file.meta.is_empty() {
            return Ok(Self::default());
        }
        let map: serde_json::Map<String, serde_json::Value> = file
            .meta
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        Self::deserialize(serde_json::Value::Object(map))
    }
}

/// How a subject appears in a wiki (`[meta.wiki]`).
///
/// Every piece of knowledge is a page of the wiki. This table adds wiki-specific settings alongside the
/// title, description, tags, and author in `[meta]`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WikiPage {
    /// What the page is. Defaults to `article`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) kind: Option<PageKind>,
    /// Other names the page is found and linked by (`[[alias]]` links to it).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) aliases: Vec<String>,
    /// Categories the page belongs to. Each names a category page by its title, an alias, or
    /// its id, the same way a `[[link]]` does; a category without a page is *wanted*.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) categories: Vec<String>,
    /// Leave the page out of navigation, listings, and search (it can still be linked).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) hidden: bool,
}

/// The kind of a wiki page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageKind {
    /// An ordinary page.
    Article,
    /// A category page: lists the pages that name it in `categories`.
    Category,
    /// A term (glossary) page: explains a word used across several pages.
    Term,
}

impl PageKind {
    /// Lowercase name.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Article => "article",
            Self::Category => "category",
            Self::Term => "term",
        }
    }
}

impl fmt::Display for PageKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl WikiPage {
    #[cfg(test)]
    pub(crate) fn read(file: &evidence::format::EvidenceFile) -> serde_json::Result<Self> {
        file.meta
            .get("wiki")
            .map(Self::deserialize)
            .transpose()
            .map(Option::unwrap_or_default)
    }
}
