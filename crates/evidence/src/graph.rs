//! The evidence graph and GQL queries over it.
//!
//! The *declared* graph holds the definitions and the references written in them. Queries in
//! `from` select from the declared graph only, so no query depends on the result of another.
//! Their selections are the `SELECTS` edges of the full graph, which also links each entry to
//! the `unreliable` ones it rests on (`INHERITS_UNRELIABLE`).

use std::collections::{BTreeSet, HashMap};

use frogql::Value as Gql;
use frogql::model::graph::MemoryGraphStore;
use frogql::model::value::{PathValue, format_date, format_datetime};
use frogql::runtime::{engine::Runtime, result::QueryResult};
use frogql::syntax::{expr::Expr, query::ReturnItem};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::{Error, Result};
use crate::format::Reference;
use crate::reliability::{Node, join_lines};
use crate::snapshot::Resolver;
use crate::state::PinnedTarget;
use crate::workspace::{Knowledge, Workspace};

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
    /// Warnings about queries, kept outside the serialized graph payload.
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
        knowledge: &Knowledge,
        from: &str,
        reference: &Reference,
        label: &str,
    ) -> Result<()> {
        let target = knowledge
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
            props.insert("at".into(), to_json(at)?);
        }
        self.edge(from, target, label, Value::Object(props));
        Ok(())
    }

    fn declared(ws: &Workspace) -> Result<Self> {
        let mut graph = Self::default();
        // Register all knowledge before resolving any reference targets.
        for knowledge in ws.knowledge() {
            graph.node(&knowledge.id, "Evidence", Value::Null);
        }
        for template in ws.templates() {
            let mut props = to_json(&template.document)?;
            props["id"] = json!(template.id);
            props["evid"] = json!(template.rel);
            graph.node(&template.id, "Template", props);
        }
        for template in ws.templates() {
            let from = &template.each().from;
            let target = template.input().unwrap_or(&from.target);
            if !graph.by_id.contains_key(target) {
                graph.node(target, "Unresolved", json!({ "id": target }));
            }
            graph.edge(&template.id, target, "READS", json!({ "ref": from }));
        }
        for (index, knowledge) in ws.knowledge().iter().enumerate() {
            let definition = &knowledge.definition;
            let mut props = to_json(definition)?;
            if definition.id.is_none() {
                props["id"] = json!(knowledge.id);
            }
            if definition.subject.is_none() {
                props["subject"] = json!(knowledge.subject_rel);
            }
            props["resolved_subject"] = json!(knowledge.subject_rel);
            props["dirs"] = json!(directories(&knowledge.subject_rel));
            props["evid"] = json!(knowledge.evid_rel);
            if let Some(source) = &knowledge.derivation() {
                graph.edge(
                    &knowledge.id,
                    &source.template,
                    "DEFINED_BY",
                    to_json(source)?,
                );
            }
            props["origin"] = json!(definition.origin().as_str());
            graph.nodes[index].props = props;
            if let Some((entry, name, Some(command))) = definition.subject_producer() {
                let id = command_node(&knowledge.id, name);
                let mut properties = to_json(command)?;
                properties["name"] = json!(name);
                if let Some(reason) = &entry.unreliable {
                    properties["unreliable"] = json!(reason);
                }
                graph.node(&id, "Command", properties);
                graph.edge(&knowledge.id, &id, "HAS_COMMAND", json!({}));
                for input in entry.from.refs() {
                    graph.reference(knowledge, &id, input, "INPUT")?;
                }
            }
            for claim in definition.claims() {
                let key = claim.key();
                let id = claim_node(&knowledge.id, &key);
                let mut properties = to_json(claim)?;
                if claim.id.is_none() {
                    properties["id"] = json!(key);
                }
                graph.node(&id, "Claim", properties);
                graph.edge(&knowledge.id, &id, "HAS_CLAIM", json!({}));
                for reference in claim.from.refs() {
                    graph.reference(knowledge, &id, reference, "CITES")?;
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

    fn store(&self) -> Result<MemoryGraphStore> {
        MemoryGraphStore::from_json_value(&to_json(self)?)
            .map_err(|error| Error::Invalid(format!("building the evidence graph: {error}")))
    }

    fn query(&self, query: &str) -> Result<(Selection, Option<GraphTable>, Vec<String>)> {
        let compiled = compile(query)?;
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
            let store = self.store()?;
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

/// The graph as written in the definitions, ready to evaluate queries.
pub(crate) struct DeclaredGraph {
    graph: Graph,
    store: MemoryGraphStore,
}

impl std::fmt::Debug for DeclaredGraph {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeclaredGraph").finish_non_exhaustive()
    }
}

impl DeclaredGraph {
    pub(crate) fn load(ws: &Workspace) -> Result<Self> {
        let graph = Graph::declared(ws)?;
        let store = graph.store()?;
        Ok(Self { graph, store })
    }

    /// The evidence and manual entries `query` returns.
    pub(crate) fn select(&self, query: &str) -> Result<BTreeSet<PinnedTarget>> {
        let compiled = compile(query)?;
        if compiled.query.limit.is_some() {
            return Err(Error::Invalid(
                "`LIMIT` would choose an arbitrary part of the space".into(),
            ));
        }
        if compiled.query.returns.is_none() {
            return Err(Error::Invalid(
                "a query in `from` needs `RETURN` to choose its targets".into(),
            ));
        }
        if compiled.guaranteed_empty {
            return Ok(BTreeSet::new());
        }
        let QueryResult::Projected(rows) = Runtime::new(&self.store).run_query(&compiled.query, 0)
        else {
            return Ok(BTreeSet::new());
        };
        rows.iter()
            .flatten()
            .map(|value| {
                self.target(value).ok_or_else(|| {
                    Error::Invalid(
                        "a query in `from` can only return `Evidence` and `Claim` nodes".into(),
                    )
                })
            })
            .collect()
    }

    fn target(&self, value: &Gql) -> Option<PinnedTarget> {
        let Gql::Node(index) = value else {
            return None;
        };
        let node = self.graph.nodes.get(usize::try_from(*index).ok()?)?;
        match node.labels[0].as_str() {
            "Evidence" => Some(PinnedTarget {
                id: node.id.clone(),
                entry: None,
            }),
            "Claim" => node
                .id
                .split_once(CLAIM_NODE)
                .map(|(id, key)| PinnedTarget {
                    id: id.to_owned(),
                    entry: Some(key.to_owned()),
                }),
            _ => None,
        }
    }
}

const CLAIM_NODE: &str = "#claim:";

fn claim_node(id: &str, key: &str) -> String {
    format!("{id}{CLAIM_NODE}{key}")
}

fn command_node(id: &str, name: &str) -> String {
    format!("{id}#command:{name}")
}

fn compile(query: &str) -> Result<frogql::CompileResult> {
    frogql::compile_query_with_diagnostics(query).map_err(|error| Error::Invalid(error.to_string()))
}

fn to_json(value: &impl Serialize) -> Result<Value> {
    serde_json::to_value(value).map_err(|error| Error::Invalid(error.to_string()))
}

/// Every directory containing `path`, outermost first (`a/b/c.md` → `a`, `a/b`).
fn directories(path: &str) -> Vec<&str> {
    path.match_indices('/')
        .map(|(end, _)| &path[..end])
        .collect()
}

/// The full graph: the declared graph, the selections of its queries, and the entries marked
/// `unreliable` that others rest on. A query that cannot be evaluated is a warning here and
/// makes its entry `broken`.
fn full(ws: &Workspace) -> Result<(Graph, Vec<String>)> {
    let declared = DeclaredGraph::load(ws)?;
    let mut selections = Vec::new();
    let mut warnings = Vec::new();
    for knowledge in ws.knowledge() {
        for claim in knowledge.definition.claims() {
            let from = claim_node(&knowledge.id, &claim.key());
            for query in claim.from.queries() {
                match declared.select(query) {
                    Ok(targets) => selections.extend(
                        targets
                            .into_iter()
                            .filter(|target| target.id != knowledge.id)
                            .map(|target| (from.clone(), target, query)),
                    ),
                    Err(error) => warnings.push(format!("{from}: query `{query}`: {error}")),
                }
            }
        }
    }
    let mut graph = declared.graph;
    for (from, PinnedTarget { id, entry }, query) in selections {
        let to = entry.map_or_else(|| id.clone(), |key| claim_node(&id, &key));
        graph.edge(&from, &to, "SELECTS", json!({ "query": query }));
    }
    let node_id = |node: &Node| match node {
        Node::Claim(id, key) => claim_node(id, key),
        Node::Command(id, name) => command_node(id, name),
    };
    for (node, origin, lines) in Resolver::for_inspection(ws).reliability().edges() {
        let (from, to) = (node_id(node), node_id(origin));
        // An undeclared command has no node to link.
        if graph.by_id.contains_key(&from) && graph.by_id.contains_key(&to) {
            let properties = if lines.is_empty() {
                json!({})
            } else {
                json!({ "lines": join_lines(lines, ",") })
            };
            graph.edge(&from, &to, "INHERITS_UNRELIABLE", properties);
        }
    }
    Ok((graph, warnings))
}

/// Builds the evidence graph of `ws` and selects the part `query` matches.
pub(crate) fn read(ws: &Workspace, query: Option<&str>) -> Result<GraphReport> {
    let (graph, mut warnings) = full(ws)?;
    let (selected, result) = match query {
        Some(query) => {
            let (selected, result, compiler) = graph.query(query)?;
            warnings.extend(compiler);
            (selected, result)
        }
        None => (graph.full(), None),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directories_are_listed_from_the_outermost() {
        assert_eq!(directories("a/b/c.md"), ["a", "a/b"]);
        assert_eq!(directories("c.md"), Vec::<&str>::new());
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
