//! A wiki over an Evidence project.
//!
//! The wiki treats each included piece of knowledge as a page: Markdown subjects are articles, CSV/JSON/TOML
//! subjects are tables, images are images. `[meta]` in the evidence file gives the title,
//! description, tags, and author; `[meta.wiki]` adds aliases, categories, and the kind of page
//! (`article`, `category`, `term`). Pages link with `[[Name]]`, and every statement can be traced
//! to its sources through the evidence file's citations.
//!
//! - [`Wiki`]: pages, name resolution, links, backlinks, categories, tags.
//! - [`search`]: ranked search and grep; [`check`]: what the wiki lacks, and the skill that
//!   fixes each finding.
//! - [`html`] and [`export`]: the site, served ([`server`]) or written as static files.
//! - [`mcp`]: tools for agentic search, over stdio or HTTP.
//! - [`agents`]: scheduled agent runs (`claude -p /evidence-wiki`).
#![forbid(unsafe_code)]

#[cfg(feature = "agent-execution")]
pub mod agents;
pub mod assets;
pub mod check;
pub mod config;
pub mod export;
pub mod html;
pub mod markdown;
pub mod mcp;
mod metadata;
pub mod scaffold;
pub mod search;
pub mod server;
pub mod table;
pub mod wiki;

pub use config::WikiConfig;
pub use metadata::PageKind;
pub use wiki::{CategoryRef, Link, Page, View, Wiki};

/// Opens a wiki over the project selected by the client.
#[derive(Debug, Default)]
pub struct WikiExtension;

impl evidence::Extension for WikiExtension {
    type Request = ();
    type Response = Wiki;
    type Error = anyhow::Error;

    fn call(&self, directory: &std::path::Path, (): ()) -> anyhow::Result<Wiki> {
        Wiki::open(directory)
    }
}
