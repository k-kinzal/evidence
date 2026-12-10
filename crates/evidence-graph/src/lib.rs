#![warn(missing_docs)]
//! Shows the evidence graph of a project, or the part of it a GQL query selects.

use std::io::Write;
use std::path::Path;

use anyhow::Result;
use evidence::{Extension, Project};
pub use evidence::{GraphEdge, GraphNode, GraphReport, GraphTable};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Version of the `--json` output envelope produced by `evidence-graph`.
pub const JSON_VERSION: u32 = 1;

/// Request passed to [`Graph`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphRequest {
    /// Optional GQL query string; when `None`, the full graph is returned.
    pub query: Option<String>,
}

/// Extension implementation exposing read-only property graph inspection and GQL queries.
#[derive(Debug, Clone, Copy, Default)]
pub struct Graph;

impl Extension for Graph {
    type Request = GraphRequest;
    type Response = GraphReport;
    type Error = anyhow::Error;

    fn call(&self, directory: &Path, request: Self::Request) -> Result<Self::Response> {
        let project = Project::open(directory)?;
        Ok(project.graph(request.query.as_deref())?)
    }
}

/// Formats `report` as Graphviz DOT or a tab-separated projection table.
pub fn render_text(report: &GraphReport, out: &mut impl Write) -> Result<()> {
    render_query_text(report, None, out)
}

/// Formats a query result, using its projection to distinguish empty graphs from scalar tables.
pub fn render_query_text(
    report: &GraphReport,
    query: Option<&str>,
    out: &mut impl Write,
) -> Result<()> {
    use frogql::syntax::{expr::Expr, query::ReturnItem};
    let graph_projection = if report.result.as_ref().is_some_and(|t| t.rows.is_empty())
        && let Some(query) = query
    {
        frogql::compile_query_with_diagnostics(query)
            .map_err(|e| anyhow::anyhow!("{e}"))?
            .query
            .returns
            .is_some_and(|items| {
                items.iter().any(|item| {
                    matches!(
                        item,
                        ReturnItem::Expr {
                            expr: Expr::Var(_),
                            ..
                        }
                    )
                })
            })
    } else {
        false
    };
    let GraphReport {
        nodes,
        edges,
        result: table,
        ..
    } = report;
    if table.is_none() || !nodes.is_empty() || graph_projection {
        writeln!(out, "digraph evidence {{")?;
        for node in nodes {
            writeln!(
                out,
                "  {} [label={}];",
                json!(node.id),
                json!(format!("{}: {}", node.labels[0], node.id))
            )?;
        }
        for edge in edges {
            writeln!(
                out,
                "  {} -> {} [label={}];",
                json!(edge.endpoints[0]),
                json!(edge.endpoints[1]),
                json!(edge.labels[0])
            )?;
        }
        writeln!(out, "}}")?;
    } else if let Some(table) = table {
        writeln!(out, "{}", table.columns.join("\t"))?;
        for row in &table.rows {
            let cells: Vec<_> = row.iter().map(Value::to_string).collect();
            writeln!(out, "{}", cells.join("\t"))?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn loads_full_graph_and_runs_gql_queries() {
        let dir = tempfile::tempdir().unwrap();
        Project::initialize(dir.path()).unwrap();
        std::fs::write(dir.path().join("raw.txt"), "hello\n").unwrap();
        std::fs::write(
            dir.path().join("raw.txt.evid"),
            format!(
                "\"$schema\" = {:?}\nid = \"raw\"\n",
                evidence::format::EVID_SCHEMA_URL
            ),
        )
        .unwrap();
        std::fs::write(dir.path().join("note.md"), "based on raw\n").unwrap();
        std::fs::write(
            dir.path().join("note.md.evid"),
            format!(
                "\"$schema\" = {:?}\nid = \"note\"\n[[evidence]]\nid = \"c\"\nfrom = \"raw\"\n",
                evidence::format::EVID_SCHEMA_URL
            ),
        )
        .unwrap();

        let full = Graph
            .call(dir.path(), GraphRequest { query: None })
            .unwrap();
        assert!(full.nodes.iter().any(|n| n.id == "raw"));
        assert!(full.nodes.iter().any(|n| n.id == "note"));
        assert!(full.edges.iter().any(|e| e.labels[0] == "CITES"));

        let projected = Graph
            .call(
                dir.path(),
                GraphRequest {
                    query: Some("MATCH (n:Evidence) RETURN n.id AS id ORDER BY id".into()),
                },
            )
            .unwrap();
        let table = projected.result.unwrap();
        assert_eq!(table.columns, ["id"]);
        assert_eq!(table.rows, vec![vec![json!("note")], vec![json!("raw")]]);
    }
}
