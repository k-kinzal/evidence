//! Evidence-backed graph retrieval and ontology validation.
#![warn(missing_docs)]

mod generation;
mod model;
mod query;

use std::path::Path;

use anyhow::{Context as _, Result, ensure};
use evidence::{Extension, Project};
use jiff::civil::Date;
use serde_json::Value;

pub use generation::{Generator, Provider, generate};

/// Requests against a graph identified by its Evidence ID.
#[derive(Debug)]
pub struct Request {
    /// Evidence ID of a JSON graph.
    pub graph: String,
    /// Allow reading the graph and excerpts available only in the local project.
    pub local: bool,
    /// Query to run on that graph.
    pub read: Read,
}

/// Knowledge retrieval operations.
#[derive(Debug)]
pub enum Read {
    /// Read the graph's embedded ontology and its evidence.
    Ontology,
    /// Validate the graph and report Evidence health and citation coverage.
    Check,
    /// Read the immutable Evidence versions of the graph.
    History {
        /// Maximum number of versions.
        limit: usize,
    },
    /// Rank entities by ID, label, alias and description.
    Search {
        /// Text to look for.
        topic: String,
        /// Date for decision and validity filtering.
        as_of: Date,
        /// Maximum number of entities.
        limit: usize,
    },
    /// Retrieve evidence and neighbors for the best matching entities.
    Context {
        /// Entity ID, label, alias or search text.
        topic: String,
        /// Date for decision and validity filtering.
        as_of: Date,
        /// Maximum number of graph hops.
        depth: usize,
        /// Maximum number of entities and maximum number of statements.
        limit: usize,
    },
}

/// The Evidence extension for knowledge graph queries.
#[derive(Debug)]
pub struct Knowledge;

impl Extension for Knowledge {
    type Request = Request;
    type Response = Value;
    type Error = anyhow::Error;

    fn call(&self, directory: &Path, request: Request) -> Result<Value> {
        let limit = match &request.read {
            Read::History { limit } | Read::Search { limit, .. } | Read::Context { limit, .. } => {
                *limit
            }
            Read::Ontology | Read::Check => 1,
        };
        ensure!(
            (1..=200).contains(&limit),
            "limit must be between 1 and 200"
        );
        if let Read::Context { depth, .. } = &request.read {
            ensure!(*depth <= 5, "context depth must be at most 5");
        }
        query::read(
            &Project::open(directory)?,
            &request.graph,
            request.local,
            request.read,
        )
    }
}

/// Return the JSON Schema that can be declared on graph knowledge.
pub fn graph_schema() -> schemars::Schema {
    published_schema::<model::Graph>()
}

/// Return the JSON Schema that can be declared on ontology knowledge.
pub fn ontology_schema() -> schemars::Schema {
    published_schema::<model::Ontology>()
}

fn published_schema<T: schemars::JsonSchema>() -> schemars::Schema {
    let mut schema = schemars::schema_for!(T);
    // Keep map ordering stable across serde_json feature sets. Schemars orders the schema keywords.
    if let Some(root) = schema.as_object_mut() {
        root.sort_keys();
        for value in root.values_mut() {
            value.sort_all_objects();
        }
    }
    schema
}

/// Validate the structure, vocabulary and links of a candidate graph file.
pub fn verify(path: &Path) -> Result<()> {
    let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    model::Graph::parse(&text)?;
    Ok(())
}
