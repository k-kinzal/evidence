use std::collections::{BTreeMap, BTreeSet, VecDeque};

use anyhow::{Context as _, Result, bail, ensure};
use evidence::format::Selector;
use evidence::format::{EvidenceEntry, FromRefs, ObjectId, RefVersion, Reference};
use evidence::state::{RunRecord, SnapshotStorage};
use evidence::{ClaimReason, ClaimState, ClaimStatus, Knowledge, KnowledgeStatus, Project};
use jiff::civil::Date;
use serde_json::{Value, json};

use crate::Read;
use crate::model::{Citation, Graph};

pub(crate) fn read(project: &Project, id: &str, local: bool, request: Read) -> Result<Value> {
    let knowledge = project
        .get(id)
        .with_context(|| format!("unknown graph Evidence ID `{id}`"))?;
    ensure!(
        !knowledge.outside_project && (local || project.public_subjects().contains(id)),
        "graph `{id}` has no publishable current subject"
    );
    let status = project.status(knowledge);
    let response = |data: Value| {
        json!({
            "version": 1, "graph": id, "snapshot": status.snapshot, "access": if local { "local" } else { "public" },
            "currency": status.currency, "reasons": status.reasons,
            "commands": status.commands, "result": data
        })
    };
    if let Read::History { limit } = request {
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
        return Ok(response(
            json!({"versions": entries, "truncated": truncated}),
        ));
    }
    let text = project
        .inspect()
        .subject(id, RefVersion::Current)?
        .text(None)?;
    let snapshot_id = ObjectId::of(text.as_bytes());
    let snapshot = snapshot_id.to_string();
    ensure!(
        status.snapshot.as_deref() == Some(&snapshot),
        "graph `{id}` changed while reading it"
    );
    let graph = Graph::parse(&text)?;
    let provenance = Provenance::new(project, knowledge, &status, &graph, snapshot_id, local)?;
    let data = match request {
        Read::Ontology => json!({
            "ontology": graph.ontology, "evidence": provenance.trace("/ontology")
        }),
        Read::Check => json!({
            "entities": graph.entities.len(), "statements": graph.statements.len(),
            "claims": status.claims
        }),
        Read::History { .. } => unreachable!("history was handled above"),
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
    Ok(response(data))
}

struct ProducedContext<'a> {
    cmd_name: &'a str,
    declared: BTreeMap<String, &'a Reference>,
    run: Option<&'a RunRecord>,
    current_snapshot: ObjectId,
}

struct Provenance<'a> {
    project: &'a Project,
    knowledge: &'a Knowledge,
    local: bool,
    manual: BTreeMap<String, Vec<&'a EvidenceEntry>>,
    produced_citations: BTreeMap<String, Vec<Citation>>,
    produced: Option<ProducedContext<'a>>,
    statuses: BTreeMap<&'a str, &'a ClaimStatus>,
}

impl<'a> Provenance<'a> {
    fn new(
        project: &'a Project,
        knowledge: &'a Knowledge,
        status: &'a KnowledgeStatus,
        graph: &Graph,
        current_snapshot: ObjectId,
        local: bool,
    ) -> Result<Self> {
        let entries: BTreeSet<_> = graph.entries().collect();
        let mut manual = BTreeMap::<String, Vec<&'a EvidenceEntry>>::new();
        for entry in knowledge.definition.citations() {
            if let Some(Selector::Json(pointer)) = &entry.at
                && entries.contains(pointer)
                && !entry.from.refs().is_empty()
                && entry.from.refs().iter().all(|r| is_external(knowledge, r))
            {
                manual.entry(pointer.clone()).or_default().push(entry);
            }
        }
        let produced = knowledge
            .definition
            .subject_producer()
            .map(|(prod_entry, cmd_name, _)| {
                let declared = prod_entry
                    .from
                    .entries()
                    .into_iter()
                    .filter(|(_, r)| is_external(knowledge, r))
                    .map(|(alias, r)| (FromRefs::input_name(alias, r), r))
                    .collect();
                let run = knowledge.state.as_ref().and_then(|s| s.runs.get(cmd_name));
                ProducedContext {
                    cmd_name,
                    declared,
                    run,
                    current_snapshot,
                }
            });
        let mut produced_citations = BTreeMap::new();
        for pointer in entries {
            if manual.contains_key(&pointer) {
                continue;
            }
            if let Some(prod) = &produced
                && let Some(citations) = graph.citations.get(&pointer)
                && !citations.is_empty()
                && citations
                    .iter()
                    .all(|citation| prod.declared.contains_key(&citation.input))
            {
                produced_citations.insert(pointer, citations.clone());
                continue;
            }
            bail!("missing external Evidence citation for `{pointer}`");
        }
        let statuses = status
            .claims
            .iter()
            .map(|claim| (claim.id.as_str(), claim))
            .collect();
        Ok(Self {
            project,
            knowledge,
            local,
            manual,
            produced_citations,
            produced,
            statuses,
        })
    }

    fn trace(&self, pointer: &str) -> Vec<Value> {
        let inspection = self.project.inspect();
        if let Some(entries) = self.manual.get(pointer) {
            return entries
                .iter()
                .map(|entry| {
                    let key = entry.key();
                    let status = self.statuses.get(key.as_str()).copied();
                    let sources: Vec<_> = status
                        .into_iter()
                        .flat_map(|s| &s.references)
                        .map(|citation| {
                            let excerpt = inspection
                                .pinned_excerpt(citation, !self.local)
                                .ok()
                                .flatten()
                                .map(|selected| truncate_excerpt(&selected));
                            json!({
                                "reference": citation.reference,
                                "key": citation.key,
                                "pinned_snapshot": citation.pinned_snapshot,
                                "resolved_snapshot": citation.snapshot,
                                "excerpt": excerpt
                            })
                        })
                        .collect();
                    json!({
                        "claim": key,
                        "pointer": pointer,
                        "state": status.map(|s| s.state),
                        "reasons": status.map(|s| &s.reasons),
                        "pinned_at": status.and_then(|s| s.pinned_at),
                        "pinned_by": status.and_then(|s| s.pinned_by.as_deref()),
                        "pinned_run": status.and_then(|s| s.pinned_run.as_deref()),
                        "pinned_subject": status.and_then(|s| s.pinned_subject),
                        "sources": sources
                    })
                })
                .collect();
        }
        let (Some(prod), Some(citations)) = (&self.produced, self.produced_citations.get(pointer))
        else {
            return Vec::new();
        };
        let mut health = ClaimState::Matched;
        let mut reasons = Vec::new();
        let mut push_reason = |next: ClaimState, code: &'static str, message: String| {
            health = health.max(next);
            reasons.push(ClaimReason {
                state: next,
                code,
                message,
            });
        };
        match prod.run {
            None => push_reason(
                ClaimState::Stale,
                "unpinned",
                format!("no recorded run for command `{}`", prod.cmd_name),
            ),
            Some(run) if run.subject != Some(prod.current_snapshot) => push_reason(
                ClaimState::Stale,
                "subject-changed",
                "graph changed since the last recorded run".into(),
            ),
            Some(_) => {}
        }
        let mut sources = Vec::with_capacity(citations.len());
        for citation in citations {
            let declared_ref = prod.declared[&citation.input];
            let selector = citation
                .select
                .as_deref()
                .and_then(|raw| raw.parse::<Selector>().ok());
            let effective_ref = Reference {
                target: declared_ref.target.clone(),
                path: declared_ref.path.clone(),
                revision: declared_ref.revision,
                at: selector.clone(),
            };
            let used = prod.run.and_then(|r| r.inputs.get(&citation.input));
            let target_id = self
                .knowledge
                .resolve_target(&declared_ref.target)
                .or_else(|| used.map(|u| u.id.as_str()))
                .unwrap_or(&declared_ref.target);
            let current = inspection.subject(target_id, declared_ref.version());
            let resolved_snapshot = current.as_ref().ok().map(|s| s.snapshot().to_string());
            if let Some(used) = used {
                match &current {
                    Err(err) => push_reason(
                        ClaimState::Broken,
                        "unknown-evidence",
                        format!("`{}`: {err}", effective_ref.key()),
                    ),
                    Ok(cur) => {
                        if let Some(sel) = &selector {
                            match cur.text(declared_ref.path()) {
                                Ok(cur_text) => {
                                    if let Err(err) = sel.extract(&cur_text) {
                                        push_reason(
                                            ClaimState::Broken,
                                            "range-unresolvable",
                                            format!("`{}`: {err}", effective_ref.key()),
                                        );
                                    } else if cur.snapshot() != used.snapshot {
                                        let input_changed = match declared_ref.selector() {
                                            Some(declared_sel) => {
                                                declared_sel
                                                    .extract(&cur_text)
                                                    .ok()
                                                    .map(|part| ObjectId::of(part.as_bytes()))
                                                    != used.fragment
                                            }
                                            None if declared_ref.path().is_some() => {
                                                Some(ObjectId::of(cur_text.as_bytes()))
                                                    != used.fragment
                                            }
                                            None => true,
                                        };
                                        if input_changed {
                                            push_reason(
                                                ClaimState::Stale,
                                                "reference-changed",
                                                format!(
                                                    "`{}` changed since the run",
                                                    effective_ref.key()
                                                ),
                                            );
                                        }
                                    }
                                }
                                Err(err) => push_reason(
                                    ClaimState::Broken,
                                    "subject-unavailable",
                                    format!("`{}`: {err}", effective_ref.key()),
                                ),
                            }
                        } else if cur.snapshot() != used.snapshot {
                            let input_changed = match declared_ref.path() {
                                Some(path) => {
                                    cur.bytes(Some(path)).ok().map(|bytes| ObjectId::of(&bytes))
                                        != used.fragment
                                }
                                None => true,
                            };
                            if input_changed {
                                push_reason(
                                    ClaimState::Stale,
                                    "reference-changed",
                                    format!("`{}` changed since the run", effective_ref.key()),
                                );
                            }
                        }
                    }
                }
            } else if prod.run.is_some() {
                push_reason(
                    ClaimState::Broken,
                    "missing-input",
                    format!(
                        "input `{}` was not recorded in run `{}`",
                        citation.input, prod.cmd_name
                    ),
                );
            }
            let excerpt = used.and_then(|used| {
                if !self.local && used.storage != Some(SnapshotStorage::Plain) {
                    return None;
                }
                let text = self
                    .project
                    .revision_text(&used.id, used.snapshot, declared_ref.path(), !self.local)
                    .ok()?;
                let selected = match &selector {
                    Some(sel) => sel.extract(&text).ok()?.to_owned(),
                    None => text,
                };
                Some(truncate_excerpt(&selected))
            });
            sources.push(json!({
                "reference": effective_ref,
                "key": effective_ref.key(),
                "pinned_snapshot": used.map(|u| u.snapshot),
                "resolved_snapshot": resolved_snapshot,
                "excerpt": excerpt
            }));
        }
        vec![json!({
            "claim": pointer_claim_id(pointer),
            "pointer": pointer,
            "state": health,
            "reasons": reasons,
            "pinned_at": prod.run.map(|r| r.at),
            "pinned_by": Value::Null,
            "pinned_run": prod.run.and_then(|r| r.run.as_deref()),
            "pinned_subject": prod.run.and_then(|r| r.subject),
            "sources": sources
        })]
    }
}

fn is_external(knowledge: &Knowledge, reference: &Reference) -> bool {
    knowledge
        .resolve_target(&reference.target)
        .map_or(reference.target != knowledge.id, |resolved| {
            resolved != knowledge.id
        })
}

fn pointer_claim_id(pointer: &str) -> String {
    pointer.trim_start_matches('/').replace('/', ".")
}

fn truncate_excerpt(selected: &str) -> Value {
    let (start, truncated) = match selected.char_indices().nth(1_000) {
        Some((end, _)) => (&selected[..end], true),
        None => (selected, false),
    };
    json!({"text": start, "truncated": truncated})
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
