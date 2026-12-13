//! Object store maintenance and garbage-collection roots.

use std::collections::HashSet;

use evidence_ledger::objects::{ObjectId, ObjectKind, Storage};

use crate::error::Result;
use crate::layout::Layout;
use crate::workspace::Workspace;

type Root = (ObjectId, Option<ObjectKind>, Option<Storage>);

fn kind(directory: bool) -> ObjectKind {
    if directory {
        ObjectKind::Tree
    } else {
        ObjectKind::Blob
    }
}

/// Snapshot ids the current project needs (GC roots): adopted content, the inputs of run
/// records, the subject and reference versions of pins, and every fixed revision written in
/// a definition (even without any state).
fn referenced_snapshots(ws: &Workspace) -> HashSet<Root> {
    let mut out = HashSet::new();
    for knowledge in ws.knowledge() {
        if let Some(source) = &knowledge.derivation() {
            out.insert((
                source.snapshot,
                Some(ObjectKind::Blob),
                Some(source.storage.into()),
            ));
        }
        for entry in &knowledge.definition.evidence {
            out.extend(
                entry
                    .from
                    .refs()
                    .into_iter()
                    .filter_map(|r| r.revision().map(|id| (id, None, None))),
            );
        }
        let Some(state) = &knowledge.state else {
            continue;
        };
        if let Some(source) = &state.definition_source {
            out.insert((
                source.snapshot,
                Some(ObjectKind::Blob),
                Some(source.storage.into()),
            ));
        }
        out.extend(
            state
                .content
                .as_ref()
                .map(|c| (c.snapshot, Some(kind(c.directory)), Some(c.storage.into()))),
        );
        if let Some(c) = &state.previous_subject
            && knowledge
                .definition
                .subject_producer()
                .and_then(|(_, _, cmd)| cmd)
                .is_some_and(crate::format::Command::uses_previous_subject)
        {
            out.insert((c.snapshot, Some(kind(c.directory)), Some(c.storage.into())));
        }
        for run in state.runs.values() {
            if let Some(c) = run.execution.as_ref().and_then(|e| e.previous.as_ref()) {
                out.insert((c.snapshot, Some(kind(c.directory)), Some(c.storage.into())));
            }
            out.extend(run.subject.map(|id| {
                (
                    id,
                    run.execution
                        .as_ref()
                        .map(|e| kind(e.directory))
                        .or_else(|| {
                            state
                                .content
                                .as_ref()
                                .filter(|c| c.snapshot == id)
                                .map(|c| kind(c.directory))
                        }),
                    run.subject_storage.map(Into::into),
                )
            }));
            out.extend(run.inputs.values().map(|i| {
                (
                    i.snapshot,
                    Some(kind(i.directory)),
                    i.storage.map(Into::into),
                )
            }));
        }
        for pin in state.pins.values() {
            out.insert((
                pin.content.snapshot,
                Some(kind(pin.content.directory)),
                pin.content.storage.map(Into::into),
            ));
            out.extend(pin.evidence.iter().map(|p| {
                (
                    p.snapshot,
                    Some(kind(p.directory)),
                    p.storage.map(Into::into),
                )
            }));
        }
    }
    out
}

/// Removes unreferenced objects. History references are kept unless `drop_history`.
pub(crate) fn prune(
    layout: &Layout,
    drop_history: bool,
) -> Result<evidence_ledger::objects::PruneReport> {
    let _lock = layout.lock()?;
    layout.journal().recover()?;
    prune_locked(
        layout,
        drop_history,
        crate::history::retained_snapshots(layout, drop_history)?,
    )
}

pub(crate) fn prune_locked(
    layout: &Layout,
    _drop_history: bool,
    persisted: impl IntoIterator<Item = (ObjectId, Option<ObjectKind>)>,
) -> Result<evidence_ledger::objects::PruneReport> {
    let ws = Workspace::load(layout)?;
    let mut roots = referenced_snapshots(&ws);
    roots.extend(persisted.into_iter().map(|(id, kind)| (id, kind, None)));
    let derived = crate::derived::load(layout)?;
    roots.extend(crate::derived::roots(&derived).map(|(id, class)| (id, None, class)));
    let retentions = crate::derived::load_retentions(layout)?;
    roots.extend(crate::derived::retention_roots(&retentions).map(|(id, class)| (id, None, class)));
    Ok(layout.store()?.prune_roots(roots)?)
}
