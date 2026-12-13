//! Public plaintext snapshots suitable for Git checkouts.

use std::collections::HashSet;

use evidence_ledger::objects::{ObjectId, ObjectKind, Storage, Store};

use crate::format::{Command, KnowledgeOrigin};
use crate::layout::Layout;
use crate::replay;
use crate::snapshot::disk_snapshot;
use crate::state::{
    ContentRecord, PendingSnapshot, PendingSource, PublicSnapshot, RunRecord, SnapshotStorage,
    State,
};
use crate::workspace::{Knowledge, Workspace};
use crate::{Error, Result};

pub(crate) fn publish(
    layout: &Layout,
    store: &Store,
    knowledge: &Knowledge,
    version: (evidence_ledger::objects::ObjectRef, Option<SnapshotStorage>),
) -> Result<Option<PublicSnapshot>> {
    let (snapshot, Some(SnapshotStorage::Plain)) = version else {
        return Ok(None);
    };
    if knowledge.outside_project
        || knowledge.definition.is_local_only()
        || !replay::safe_subject(layout.root(), &knowledge.subject_path)
    {
        return Ok(None);
    }
    if knowledge
        .definition
        .subject_producer()
        .and_then(|(_, _, cmd)| cmd)
        .is_some_and(Command::has_reproduce)
    {
        return Ok(None);
    }
    let store = store.scoped(Storage::Plain);
    let kind = snapshot.kind;
    let object = layout
        .shared_objects()
        .publish_snapshot(&store, kind, snapshot.digest)?;
    let definition = definition_id(knowledge).ok_or_else(invalid)?;
    Ok(Some(PublicSnapshot {
        object,
        definition,
        directory: kind == ObjectKind::Tree,
    }))
}

fn invalid() -> Error {
    Error::Invalid("invalid shared plaintext snapshot".into())
}

pub(crate) fn definition_id(knowledge: &Knowledge) -> Option<ObjectId> {
    let text = knowledge.definition_text().ok()?;
    let definition = crate::format::document::definition_in(&text)?;
    serde_json::to_vec(&definition)
        .ok()
        .map(|encoded| ObjectId::of(&encoded))
}

pub(crate) fn snapshot_kind(plain: PublicSnapshot) -> ObjectKind {
    if plain.directory {
        ObjectKind::Tree
    } else {
        ObjectKind::Blob
    }
}

pub(crate) fn snapshot_id(layout: &Layout, plain: PublicSnapshot) -> Result<ObjectId> {
    Ok(layout
        .shared_objects()
        .snapshot_id(plain.object, snapshot_kind(plain))?)
}

pub(crate) fn verify(
    layout: &Layout,
    roots: impl IntoIterator<Item = PublicSnapshot>,
) -> Result<evidence_ledger::objects::VerifyReport> {
    Ok(layout.shared_objects().verify_snapshots(
        roots
            .into_iter()
            .map(|root| (snapshot_kind(root), root.object)),
    )?)
}

pub(crate) fn restore_available(
    work: &mut crate::history::Worktree<'_>,
    ws: &mut Workspace,
    only: Option<&HashSet<String>>,
) -> Result<HashSet<String>> {
    let layout = work.layout;
    let mut recovered = Vec::new();
    for knowledge in ws.knowledge() {
        if only.is_some_and(|scope| !scope.contains(&knowledge.id))
            || !replay::safe_subject(layout.root(), &knowledge.subject_path)
        {
            continue;
        }
        let local = knowledge.state();
        let unresolved = local.pending.is_some();
        let replacement = work.replacement(&knowledge.id);
        if !unresolved && knowledge.subject_path.exists() && replacement.is_none() {
            continue;
        }
        let pending = if let Some(value) = local.pending.as_ref() {
            value.clone()
        } else {
            let Some(value) = crate::adoption::AdoptedSubjects::for_id(layout, &knowledge.id)?
                .pending(&knowledge.id)?
            else {
                continue;
            };
            value
        };
        let PendingSource::Public {
            snapshot: plain,
            run: public_run,
        } = &pending.source
        else {
            continue;
        };
        let plain = *plain;
        if !unresolved
            && knowledge.subject_path.exists()
            && replacement == Some(snapshot_id(layout, plain)?)
        {
            continue;
        }
        let store = ws.store().scoped(Storage::Plain);
        let actual =
            layout
                .shared_objects()
                .restore_snapshot(&store, plain.object, snapshot_kind(plain))?;
        let state = recovered_state(
            knowledge,
            &pending,
            local,
            actual,
            plain,
            public_run.as_ref(),
        )?;
        let tmp = replay::staging_dir(layout)?;
        let body = tmp.path().join("subject");
        if !knowledge.subject_path.exists() || replacement.is_some() {
            store.materialize_ref(
                evidence_ledger::objects::ObjectRef {
                    kind: snapshot_kind(plain),
                    digest: actual,
                },
                &body,
            )?;
            if disk_snapshot(&body) != Some(actual) {
                return Err(invalid());
            }
        }
        replay::commit_restored(work, knowledge, &pending, actual, &body, &state)?;
        recovered.push((knowledge.id.clone(), state));
    }
    let mut restored = HashSet::new();
    for (id, state) in recovered {
        if let Some(knowledge) = ws.get_mut(&id) {
            knowledge.state = Some(state);
        }
        restored.insert(id);
    }
    Ok(restored)
}

fn recovered_state(
    knowledge: &Knowledge,
    pending: &PendingSnapshot,
    mut local: State,
    snapshot: ObjectId,
    plain: PublicSnapshot,
    public_run: Option<&RunRecord>,
) -> Result<State> {
    local.observation = Some(crate::state::SubjectObservation::RestoredPlain);
    if local.pending.as_ref() == Some(pending) {
        let producer = knowledge.definition.subject_producer();
        let mut runs = std::collections::BTreeMap::new();
        if let (Some((_, cmd_name, _)), Some(run)) = (producer, public_run) {
            if run.subject != Some(snapshot) {
                return Err(invalid());
            }
            runs.insert(cmd_name.to_owned(), run.clone());
        }
        return Ok(State {
            observation: local.observation,
            pins: local.pins,
            pins_locked: local.pins_locked,
            shared_baseline: Some(plain.definition),
            runs,
            content: (knowledge.definition.origin() == KnowledgeOrigin::Generated).then(|| {
                ContentRecord {
                    directory: plain.directory,
                    snapshot,
                    storage: SnapshotStorage::Plain,
                    updated_at: jiff::Timestamp::UNIX_EPOCH,
                    command: producer.map(|(_, name, _)| name.to_owned()),
                    run: None,
                }
            }),
            ..State::default()
        });
    }
    if local
        .content
        .as_ref()
        .is_some_and(|c| c.snapshot != snapshot || c.storage != SnapshotStorage::Plain)
    {
        return Err(invalid());
    }
    Ok(local)
}
