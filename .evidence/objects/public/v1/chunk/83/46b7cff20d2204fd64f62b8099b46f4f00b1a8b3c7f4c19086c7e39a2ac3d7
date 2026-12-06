#![warn(missing_docs)]
//! A read-only property graph and GQL query extension over loaded Evidence definitions.

use std::collections::{BTreeSet, HashMap};
use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result};
use evidence::{Extension, Pair, Project, format::Reference};
use frogql::Value as Gql;
use frogql::model::graph::MemoryGraphStore;
use frogql::model::value::{PathValue, format_date, format_datetime};
use frogql::runtime::{engine::Runtime, result::QueryResult};
use frogql::syntax::{expr::Expr, query::ReturnItem};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Version of the `--json` output envelope produced by `evidence-graph`.
pub const JSON_VERSION: u32 = 1;

/// Request passed to [`GraphExtension`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphRequest {
    /// Optional GQL query string; when `None`, the full graph is returned.
    pub query: Option<String>,
}

/// Extension implementation exposing read-only property graph inspection and GQL queries.
#[derive(Debug, Clone, Copy, Default)]
pub struct GraphExtension;

impl Extension for GraphExtension {
    type Request = GraphRequest;
    type Response = GraphReport;
    type Error = anyhow::Error;

    fn call(&self, directory: &Path, request: Self::Request) -> Result<Self::Response> {
        let project = Project::open(directory)?;
        read(&project, request.query.as_deref())
    }
}

/// A node in the graph of loaded evidence definitions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphNode {
    /// Unique graph node identifier.
    pub id: String,
    /// Kind of evidence definition.
    pub labels: [String; 1],
    /// Properties of the definition and its location.
    pub props: Value,
}

/// A directed relationship between graph nodes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphEdge {
    /// Unique graph edge identifier.
    pub id: String,
    /// Kind of relationship.
    pub labels: [String; 1],
    /// Source and destination node IDs, in that order.
    pub endpoints: [String; 2],
    /// Direction marker in the graph's serialized representation.
    pub directionality: String,
    /// Properties of the relationship.
    pub props: Value,
}

/// Rows projected by a GQL `RETURN` clause.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphTable {
    /// Projection column names, in order.
    pub columns: Vec<String>,
    /// Each result's values in column order.
    pub rows: Vec<Vec<Value>>,
}

/// The selected graph and any projected GQL results.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphReport {
    /// Nodes in the selected graph.
    pub nodes: Vec<GraphNode>,
    /// Edges in the selected graph.
    pub edges: Vec<GraphEdge>,
    /// Result table, if the query has a `RETURN` clause.
    pub result: Option<GraphTable>,
    /// Query compiler warnings, kept outside the serialized graph payload.
    #[serde(skip)]
    pub warnings: Vec<String>,
}

#[derive(Debug, Default, Serialize)]
struct Graph {
    nodes: Vec<GraphNode>,
    edges: Vec<GraphEdge>,
    #[serde(skip)]
    by_id: HashMap<String, usize>,
}

impl Graph {
    fn node(&mut self, id: &str, label: &str, props: Value) {
        self.by_id.insert(id.to_owned(), self.nodes.len());
        self.nodes.push(GraphNode {
            id: id.to_owned(),
            labels: [label.to_owned()],
            props,
        });
    }

    fn edge(&mut self, from: &str, to: &str, label: &str, props: Value) {
        self.edges.push(GraphEdge {
            id: format!("e{}", self.edges.len()),
            labels: [label.to_owned()],
            endpoints: [from.to_owned(), to.to_owned()],
            directionality: "->".to_owned(),
            props,
        });
    }

    fn reference(
        &mut self,
        pair: &Pair,
        from: &str,
        reference: &Reference,
        label: &str,
    ) -> Result<()> {
        let target = pair
            .resolve_target(reference.target())
            .unwrap_or_else(|| reference.target());
        if !self.by_id.contains_key(target) {
            self.node(target, "Unresolved", json!({ "id": target }));
        }
        let mut props = serde_json::Map::new();
        props.insert("ref".into(), json!(reference.target()));
        if let Some(path) = reference.path() {
            props.insert("path".into(), json!(path));
        }
        if let Some(revision) = reference.revision() {
            props.insert("revision".into(), json!(revision.to_string()));
        }
        if let Some(at) = reference.selector() {
            props.insert("at".into(), serde_json::to_value(at)?);
        }
        self.edge(from, target, label, Value::Object(props));
        Ok(())
    }

    fn load(project: &Project) -> Result<Self> {
        let mut graph = Self::default();
        // Register every pair before resolving any reference targets.
        for pair in project.pairs() {
            graph.node(&pair.id, "Evidence", Value::Null);
        }
        for (index, pair) in project.pairs().iter().enumerate() {
            let definition = pair.file.evidence_definition();
            let mut props = serde_json::to_value(&definition)?;
            if definition.id.is_none() {
                props["id"] = json!(pair.id);
            }
            if definition.subject.is_none() {
                props["subject"] = json!(pair.subject_rel);
            }
            props["resolved_subject"] = json!(pair.subject_rel);
            props["evid"] = json!(pair.evid_rel);
            props["content"] = json!(definition.content_mode().as_str());
            graph.nodes[index].props = props;
            if let Some((entry, name, Some(command))) = definition.subject_producer() {
                let id = format!("{}#production:{name}", pair.id);
                let mut properties = serde_json::to_value(command)?;
                properties["name"] = json!(name);
                graph.node(&id, "Production", properties);
                graph.edge(&pair.id, &id, "HAS_PRODUCTION", json!({}));
                for input in entry.from.refs() {
                    graph.reference(pair, &id, input, "INPUT")?;
                }
            }
            for claim in definition.citations() {
                let key = claim.key();
                let id = format!("{}#claim:{key}", pair.id);
                let mut properties = serde_json::to_value(claim)?;
                if claim.id.is_none() {
                    properties["id"] = json!(key);
                }
                graph.node(&id, "Claim", properties);
                graph.edge(&pair.id, &id, "HAS_CLAIM", json!({}));
                for reference in claim.from.refs() {
                    graph.reference(pair, &id, reference, "CITES")?;
                }
            }
        }
        Ok(graph)
    }

    fn full(&self) -> Selection {
        Selection {
            nodes: (0..self.nodes.len()).collect(),
            edges: (0..self.edges.len()).collect(),
        }
    }

    fn query(&self, query: &str) -> Result<(Selection, Option<GraphTable>, Vec<String>)> {
        let compiled = frogql::compile_query_with_diagnostics(query)
            .map_err(|error| anyhow::anyhow!("{error}"))?;
        let warnings = compiled.warnings.iter().map(ToString::to_string).collect();
        let query = compiled.query;
        let mut selected = Selection::default();
        let mut table = query.returns.as_ref().map(|items| GraphTable {
            columns: items
                .iter()
                .enumerate()
                .map(|(index, item)| {
                    if let Some(alias) = item.alias() {
                        alias.to_owned()
                    } else if let ReturnItem::Expr {
                        expr: Expr::Var(name),
                        ..
                    } = item
                    {
                        name.clone()
                    } else {
                        format!("col{index}")
                    }
                })
                .collect(),
            rows: Vec::new(),
        });
        if !compiled.guaranteed_empty {
            let store = MemoryGraphStore::from_json_value(&serde_json::to_value(self)?)
                .context("building the evidence graph")?;
            let runtime = Runtime::new(&store);
            match runtime.run_query(&query, 0) {
                QueryResult::Raw(matches) => {
                    for path in matches.rows.into_iter().flat_map(|row| row.paths) {
                        for element in path.0 {
                            match element {
                                PathValue::Node(id) => {
                                    if let Ok(index) = usize::try_from(id) {
                                        selected.nodes.insert(index);
                                    }
                                }
                                PathValue::EdgeDirectional(id)
                                | PathValue::EdgeUndirectional(id) => {
                                    if let Ok(index) = usize::try_from(id) {
                                        self.select_edge(&mut selected, index);
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
                QueryResult::Projected(rows) => {
                    if let Some(table) = &mut table {
                        table.rows = rows
                            .iter()
                            .map(|row| {
                                row.iter()
                                    .map(|value| self.value(value, &mut selected))
                                    .collect()
                            })
                            .collect();
                    }
                }
            }
        }
        Ok((selected, table, warnings))
    }

    fn select_edge(&self, selected: &mut Selection, index: usize) {
        if let Some(edge) = self.edges.get(index) {
            selected.edges.insert(index);
            selected.nodes.extend(
                edge.endpoints
                    .iter()
                    .filter_map(|id| self.by_id.get(id).copied()),
            );
        }
    }

    fn value(&self, value: &Gql, selected: &mut Selection) -> Value {
        match value {
            Gql::Node(id) => usize::try_from(*id)
                .ok()
                .and_then(|index| self.nodes.get(index).map(|node| (index, node)))
                .map_or(Value::Null, |(index, node)| {
                    selected.nodes.insert(index);
                    json!({ "node": node.id })
                }),
            Gql::Edge(id) => usize::try_from(*id)
                .ok()
                .and_then(|index| self.edges.get(index).map(|edge| (index, edge)))
                .map_or(Value::Null, |(index, edge)| {
                    self.select_edge(selected, index);
                    json!({ "edge": edge.id })
                }),
            Gql::List(values) | Gql::Path(values) => {
                Value::Array(values.iter().map(|v| self.value(v, selected)).collect())
            }
            Gql::Record(fields) => Value::Object(
                fields
                    .iter()
                    .map(|(k, v)| (k.clone(), self.value(v, selected)))
                    .collect(),
            ),
            Gql::Null => Value::Null,
            Gql::Bool(value) => json!(value),
            Gql::Int(value) => json!(value),
            Gql::Float(value) => json!(value),
            Gql::Str(value) => json!(value),
            Gql::Date(value) => json!(format_date(*value)),
            Gql::LocalDatetime(value) => json!(format_datetime(*value)),
        }
    }
}

#[derive(Debug, Default)]
struct Selection {
    nodes: BTreeSet<usize>,
    edges: BTreeSet<usize>,
}

/// Builds the read-only evidence graph for `project` and optionally executes a GQL query.
pub fn read(project: &Project, query: Option<&str>) -> Result<GraphReport> {
    let graph = Graph::load(project)?;
    let (selected, result, warnings) = match query {
        Some(query) => graph.query(query)?,
        None => (graph.full(), None, Vec::new()),
    };
    let nodes = graph
        .nodes
        .into_iter()
        .enumerate()
        .filter_map(|(index, node)| selected.nodes.contains(&index).then_some(node))
        .collect();
    let edges = graph
        .edges
        .into_iter()
        .enumerate()
        .filter_map(|(index, edge)| selected.edges.contains(&index).then_some(edge))
        .collect();
    Ok(GraphReport {
        nodes,
        edges,
        result,
        warnings,
    })
}

/// Formats `report` as Graphviz DOT or a tab-separated projection table.
pub fn render_text(report: &GraphReport, out: &mut impl Write) -> Result<()> {
    let GraphReport {
        nodes,
        edges,
        result: table,
        ..
    } = report;
    if table.is_none() || !nodes.is_empty() {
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

        let full = GraphExtension
            .call(dir.path(), GraphRequest { query: None })
            .unwrap();
        assert!(full.nodes.iter().any(|n| n.id == "raw"));
        assert!(full.nodes.iter().any(|n| n.id == "note"));
        assert!(full.edges.iter().any(|e| e.labels[0] == "CITES"));

        let projected = GraphExtension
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

    #[test]
    fn select_edge_ignores_missing_endpoint_without_panicking() {
        let mut graph = Graph::default();
        graph.node("a", "Evidence", Value::Null);
        graph.edge("a", "missing-node", "CITES", Value::Null);
        let mut selected = Selection::default();
        graph.select_edge(&mut selected, 0);
        assert!(selected.edges.contains(&0));
        assert!(selected.nodes.contains(&0));
        assert_eq!(selected.nodes.len(), 1);
    }
}
