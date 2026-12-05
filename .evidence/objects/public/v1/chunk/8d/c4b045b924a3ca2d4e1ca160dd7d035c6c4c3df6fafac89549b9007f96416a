use std::collections::{BTreeMap, BTreeSet, VecDeque};

use anyhow::{Context as _, Result, ensure};
use evidence::format::{Claim, ObjectId, RefVersion};
use evidence::{ClaimStatus, Pair, PairStatus, Project};
use jiff::civil::Date;
use serde_json::{Value, json};
use span_select::Selector;

use crate::Read;
use crate::model::Graph;

pub(crate) fn read(project: &Project, id: &str, local: bool, request: Read) -> Result<Value> {
    let pair = project
        .pair(id)
        .with_context(|| format!("unknown graph Evidence ID `{id}`"))?;
    ensure!(
        !pair.outside_project && (local || project.public_subjects().contains(id)),
        "graph `{id}` has no publishable current subject"
    );
    let status = project.status(pair);
    let text = project
        .inspect()
        .subject(id, RefVersion::Current)?
        .text(None)?;
    let snapshot = ObjectId::of(text.as_bytes()).to_string();
    ensure!(
        status.snapshot.as_deref() == Some(&snapshot),
        "graph `{id}` changed while reading it"
    );
    let graph = Graph::parse(&text)?;
    let provenance = Provenance::new(project, pair, &status, &graph, local)?;
    let data = match request {
        Read::Ontology => json!({
            "ontology": graph.ontology, "evidence": provenance.trace("/ontology")
        }),
        Read::Check => json!({
            "entities": graph.entities.len(), "statements": graph.statements.len(),
            "claims": status.claims
        }),
        Read::History { limit } => {
            let records = match project.version_log(id, None, false) {
                Ok(records) => records,
                Err(evidence::Error::NotFound(missing)) if missing == id => Vec::new(),
                Err(error) => return Err(error.into()),
            };
            let truncated = records.len() > limit;
            let entries: Vec<_> = records
                .into_iter()
                .take(limit)
                .map(|entry| {
                    json!({
                        "version": entry.version, "parents": entry.record.parents,
                            "at": entry.record.at, "author": entry.record.author,
                            "kind": entry.record.kind, "changes": entry.changes
                    })
                })
                .collect();
            json!({"versions": entries, "truncated": truncated})
        }
        Read::Search {
            topic,
            as_of,
            limit,
        } => {
            let matches = matches(&graph, &topic, as_of)?;
            let entities: Vec<_> = matches
                .iter()
                .take(limit)
                .map(|(_, id)| entity(&graph, &provenance, id))
                .collect();
            json!({"as_of": as_of, "entities": entities, "truncated": matches.len() > limit})
        }
        Read::Context {
            topic,
            as_of,
            depth,
            limit,
        } => neighborhood(&graph, &provenance, &topic, as_of, depth, limit)?,
    };
    Ok(json!({
        "version": 1, "graph": id, "snapshot": snapshot, "access": if local { "local" } else { "public" },
        "health": status.health, "reasons": status.reasons,
        "productions": status.productions, "result": data
    }))
}

struct Provenance<'a> {
    project: &'a Project,
    local: bool,
    by_pointer: BTreeMap<String, Vec<Claim>>,
    statuses: BTreeMap<&'a str, &'a ClaimStatus>,
}

impl<'a> Provenance<'a> {
    fn new(
        project: &'a Project,
        pair: &'a Pair,
        status: &'a PairStatus,
        graph: &Graph,
        local: bool,
    ) -> Result<Self> {
        let entries: BTreeSet<_> = graph.entries().collect();
        let mut by_pointer = BTreeMap::<_, Vec<_>>::new();
        for (claim, _) in pair.file.all_claims() {
            if let Selector::JsonPointer(pointer) = &claim.select
                && entries.contains(pointer)
                && !claim.evidence.is_empty()
                && claim
                    .evidence
                    .iter()
                    .all(|reference| reference.id() != pair.id)
            {
                by_pointer
                    .entry(pointer.clone())
                    .or_default()
                    .push(claim.clone());
            }
        }
        for pointer in entries {
            ensure!(
                by_pointer.contains_key(&pointer),
                "missing external Evidence claim for `{pointer}`"
            );
        }
        let statuses = status
            .claims
            .iter()
            .map(|claim| (claim.id.as_str(), claim))
            .collect();
        Ok(Self {
            project,
            local,
            by_pointer,
            statuses,
        })
    }

    fn trace(&self, pointer: &str) -> Vec<Value> {
        let inspection = self.project.inspect();
        self.by_pointer[pointer].iter().map(|claim| {
            let status = self.statuses.get(claim.id.as_str());
            let sources: Vec<_> = status.into_iter().flat_map(|s| &s.references).map(|citation| {
                let excerpt = inspection.pinned_excerpt(citation, !self.local).ok().flatten().map(|selected| {
                    let (start, truncated) = match selected.char_indices().nth(1_000) {
                        Some((end, _)) => (&selected[..end], true),
                        None => (selected.as_str(), false),
                    };
                    json!({"text": start, "truncated": truncated})
                });
                json!({
                    "reference": citation.reference, "key": citation.key, "pinned_snapshot": citation.pinned_snapshot,
                    "resolved_snapshot": citation.snapshot,
                    "excerpt": excerpt
                })
            }).collect();
            json!({
                "claim": claim.id, "pointer": pointer,
                "health": status.map(|s| s.health),
                "generated_by": status.and_then(|s| s.generated_by.as_deref()),
                "reasons": status.map(|s| &s.reasons),
                "pinned_at": status.and_then(|s| s.pinned_at),
                "pinned_by": status.and_then(|s| s.pinned_by.as_deref()),
                "pinned_run": status.and_then(|s| s.pinned_run.as_deref()),
                "pinned_subject": status.and_then(|s| s.pinned_subject),
                "sources": sources
            })
        }).collect()
    }
}

fn matches<'a>(graph: &'a Graph, topic: &str, day: Date) -> Result<Vec<(u8, &'a str)>> {
    let query = topic.trim().to_lowercase();
    ensure!(
        !query.is_empty(),
        "enter a topic, label, alias or entity ID"
    );
    let words: Vec<_> = query.split_whitespace().collect();
    let mut results: Vec<_> = graph
        .entities
        .iter()
        .filter(|(_, entity)| entity.visible_at(day))
        .filter_map(|(id, entity)| {
            entity
                .rank(id, &query, &words)
                .map(|rank| (rank, id.as_str()))
        })
        .collect();
    results.sort_unstable();
    Ok(results)
}

fn entity(graph: &Graph, provenance: &Provenance<'_>, id: &str) -> Value {
    json!({"id": id, "entity": graph.entities[id], "evidence": provenance.trace(&format!("/entities/{id}"))})
}

fn neighborhood(
    graph: &Graph,
    provenance: &Provenance<'_>,
    topic: &str,
    day: Date,
    depth: usize,
    limit: usize,
) -> Result<Value> {
    let candidates = matches(graph, topic, day)?;
    let seeds: Vec<_> = candidates.first().map_or_else(Vec::new, |(best, _)| {
        candidates
            .iter()
            .take_while(|(rank, _)| rank == best)
            .map(|(_, id)| *id)
            .collect()
    });
    let active = graph.statements.iter().filter(|(_, statement)| {
        statement.visible_at(day)
            && graph.entities[&statement.subject].visible_at(day)
            && graph.entities[&statement.object].visible_at(day)
    });
    let mut neighbors = BTreeMap::<&str, Vec<(&str, &str)>>::new();
    for (id, statement) in active {
        neighbors
            .entry(&statement.subject)
            .or_default()
            .push((id, &statement.object));
        if statement.subject != statement.object {
            neighbors
                .entry(&statement.object)
                .or_default()
                .push((id, &statement.subject));
        }
    }

    let mut truncated = seeds.len() > limit;
    let mut nodes: BTreeSet<_> = seeds.iter().copied().take(limit).collect();
    let mut queue: VecDeque<_> = seeds
        .iter()
        .copied()
        .take(limit)
        .map(|id| (id, 0))
        .collect();
    let mut ordered = Vec::new();
    let mut edges = BTreeSet::new();
    while let Some((id, distance)) = queue.pop_front() {
        ordered.push(id);
        if distance == depth {
            continue;
        }
        for &(edge, other) in neighbors.get(id).into_iter().flatten() {
            if !nodes.contains(other) {
                if nodes.len() == limit {
                    truncated = true;
                    continue;
                }
                nodes.insert(other);
                queue.push_back((other, distance + 1));
            }
            if edges.len() == limit && !edges.contains(edge) {
                truncated = true;
            } else {
                edges.insert(edge);
            }
        }
    }

    let entities: Vec<_> = ordered
        .into_iter()
        .map(|id| entity(graph, provenance, id))
        .collect();
    let statements: Vec<_> = edges.into_iter().map(|id| json!({
        "id": id, "statement": graph.statements[id], "evidence": provenance.trace(&format!("/statements/{id}"))
    })).collect();
    Ok(json!({
        "as_of": day, "ambiguous": seeds.len() > 1, "seeds": seeds.into_iter().take(limit).collect::<Vec<_>>(),
        "entities": entities, "statements": statements, "truncated": truncated
    }))
}
