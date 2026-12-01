//! Object store maintenance and garbage-collection roots.

use std::collections::HashSet;

use evidence_ledger::objects::{ObjectId, ObjectKind, Storage};

use crate::error::Result;
use crate::history;
use crate::layout::Layout;
use crate::workspace::Workspace;

type Root = (ObjectId, Option<ObjectKind>, Option<Storage>);

fn kind(directory: Option<bool>) -> Option<ObjectKind> {
    directory.map(|tree| {
        if tree {
            ObjectKind::Tree
        } else {
            ObjectKind::Blob
        }
    })
}

/// Snapshot ids the current project needs (GC roots): adopted content, the inputs of run
/// records, the subject and reference versions of pins, and every fixed revision written in
/// a definition (even without any state).
fn referenced_snapshots(ws: &Workspace) -> HashSet<Root> {
    let mut out = HashSet::new();
    for pair in ws.pairs() {
        for production in &pair.file.productions {
            out.extend(
                production
                    .inputs
                    .iter()
                    .filter_map(|r| r.revision().map(|id| (id, None, None))),
            );
        }
        for (claim, _) in pair.file.all_claims() {
            out.extend(
                claim
                    .evidence
                    .iter()
                    .filter_map(|r| r.revision().map(|id| (id, None, None))),
            );
        }
        let Some(state) = &pair.file.state else {
            continue;
        };
        out.extend(
            state
                .content
                .as_ref()
                .map(|c| (c.snapshot, kind(c.directory), c.storage.map(Into::into))),
        );
        for run in state.runs.values() {
            out.extend(run.subject.map(|id| {
                (
                    id,
                    state
                        .content
                        .as_ref()
                        .filter(|c| c.snapshot == id)
                        .and_then(|c| kind(c.directory)),
                    run.subject_storage.map(Into::into),
                )
            }));
            out.extend(
                run.inputs
                    .values()
                    .map(|i| (i.snapshot, kind(i.directory), i.storage.map(Into::into))),
            );
        }
        for pin in state.pins.values() {
            out.extend(pin.content.snapshot.map(|id| {
                (
                    id,
                    kind(pin.content.directory),
                    pin.content.storage.map(Into::into),
                )
            }));
            out.extend(
                pin.evidence
                    .iter()
                    .map(|p| (p.snapshot, kind(p.directory), p.storage.map(Into::into))),
            );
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
        crate::distributed::retained_snapshots(layout, drop_history)?,
    )
}

pub(crate) fn prune_locked(
    layout: &Layout,
    drop_history: bool,
    persisted: impl IntoIterator<Item = (ObjectId, Option<ObjectKind>)>,
) -> Result<evidence_ledger::objects::PruneReport> {
    let ws = Workspace::load(layout)?;
    let mut roots = referenced_snapshots(&ws);
    roots.extend(persisted.into_iter().map(|(id, kind)| (id, kind, None)));
    let attachments = crate::attachments::load(layout)?;
    roots.extend(crate::attachments::roots(&attachments).map(|(id, class)| (id, None, class)));
    if !drop_history {
        roots.extend(
            history::referenced_snapshots(layout)?
                .iter()
                .filter_map(|(s, class)| {
                    s.parse::<ObjectId>()
                        .ok()
                        .map(|id| (id, None, class.map(Into::into)))
                }),
        );
    }
    Ok(layout.store()?.prune_roots(roots)?)
}
