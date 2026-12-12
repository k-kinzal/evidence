//! Snapshot encryption follows the versions used to produce or substantiate a subject,
//! enforcing the Ledger's confidentiality propagation invariants.

use std::collections::{HashMap, HashSet};

use evidence_ledger::Visibility;
use evidence_ledger::confidentiality::{DependencyVisibility, propagate};

use crate::format::{KnowledgeOrigin, Reference, VisibilityPolicy};
use crate::snapshot::{ResolveError, Resolver};
use crate::state::SnapshotStorage;
use crate::workspace::Knowledge;

#[derive(Default)]
pub(crate) struct Dependencies {
    entries: Vec<(String, DependencyVisibility)>,
}

impl Dependencies {
    pub(crate) fn add(&mut self, id: &str, storage: Option<SnapshotStorage>) {
        let vis = match storage {
            Some(SnapshotStorage::Plain) => DependencyVisibility::Public,
            Some(SnapshotStorage::Encrypted) => DependencyVisibility::Confidential,
            None => DependencyVisibility::Unknown,
        };
        self.entries.push((id.to_owned(), vis));
    }

    pub(crate) fn decide(
        &self,
        resolver: &Resolver<'_>,
        knowledge: &Knowledge,
    ) -> Result<SnapshotStorage, ResolveError> {
        let requested = knowledge.definition.visibility.map(|vis| match vis {
            VisibilityPolicy::Public => Visibility::Public,
            VisibilityPolicy::Confidential | VisibilityPolicy::Local => Visibility::Confidential,
        });
        let default_encrypted = resolver.ws.encryption_enabled();
        let deps = self.entries.iter().map(|(id, vis)| (id.as_str(), *vis));
        match propagate(requested, default_encrypted, deps) {
            Ok(Visibility::Public) => Ok(SnapshotStorage::Plain),
            Ok(Visibility::Confidential) => Ok(SnapshotStorage::Encrypted),
            Err(conflict) => {
                if default_encrypted {
                    Err(ResolveError::StorageConflict(format!(
                        "`{}` requests public snapshots (visibility = \"public\"), but {}",
                        knowledge.id,
                        conflict.reason()
                    )))
                } else {
                    let reason = if conflict.blocker == "the definition requires encryption" {
                        conflict.blocker
                    } else {
                        conflict.reason()
                    };
                    Err(ResolveError::StorageConflict(format!(
                        "`{}` cannot be stored with project encryption disabled: {reason}",
                        knowledge.id
                    )))
                }
            }
        }
    }
}

pub(crate) fn subject_dependencies(
    knowledge: &Knowledge,
    reference_storage: &mut impl FnMut(&Reference) -> Option<SnapshotStorage>,
) -> Dependencies {
    let mut deps = Dependencies::default();
    if let Some(source) = &knowledge.derivation() {
        deps.add(&source.input, Some(source.storage));
    }
    for entry in knowledge.definition.citations() {
        for reference in entry.from.refs() {
            let target_id = knowledge
                .resolve_target(&reference.target)
                .unwrap_or(&reference.target);
            if target_id != knowledge.id || reference.is_fixed() {
                deps.add(target_id, reference_storage(reference));
            }
        }
    }
    deps
}

pub(crate) fn reference_storage(
    resolver: &Resolver<'_>,
    from_knowledge: &Knowledge,
    reference: &Reference,
) -> Option<SnapshotStorage> {
    match target(resolver, from_knowledge, reference) {
        Target::Known(class) => class,
        Target::Editable(knowledge) => class_of(resolver, knowledge),
    }
}

pub(crate) fn editable(
    resolver: &Resolver<'_>,
    knowledge: &Knowledge,
) -> Result<SnapshotStorage, ResolveError> {
    settle_from(resolver, knowledge);
    subject_dependencies(knowledge, &mut |reference| {
        reference_storage(resolver, knowledge, reference)
    })
    .decide(resolver, knowledge)
}

/// What the class of a cited version rests on: a class already known, or the current version
/// of a hand-written subject, whose class follows from its own dependencies.
enum Target<'a> {
    Known(Option<SnapshotStorage>),
    Editable(&'a Knowledge),
}

fn target<'a>(
    resolver: &Resolver<'a>,
    from_knowledge: &Knowledge,
    reference: &Reference,
) -> Target<'a> {
    let Some(knowledge) = resolver.ws.resolve_ref(from_knowledge, reference) else {
        if let Some(rev) = reference.revision() {
            return Target::Known(
                resolver
                    .fixed(None, rev)
                    .ok()
                    .and_then(|version| version.storage()),
            );
        }
        return Target::Known(None);
    };
    if reference.is_fixed() {
        return Target::Known(
            reference
                .revision()
                .and_then(|rev| resolver.fixed(Some(knowledge), rev).ok())
                .and_then(|version| version.storage()),
        );
    }
    match knowledge.definition.origin() {
        KnowledgeOrigin::Generated => {
            Target::Known(resolver.current(knowledge).ok().and_then(|v| v.storage()))
        }
        KnowledgeOrigin::Written if knowledge.subject_path.exists() => Target::Editable(knowledge),
        KnowledgeOrigin::Written => Target::Known(None),
    }
}

fn class_of(resolver: &Resolver<'_>, knowledge: &Knowledge) -> Option<SnapshotStorage> {
    settle_from(resolver, knowledge);
    resolver
        .storage_classes
        .borrow()
        .get(&knowledge.id)
        .copied()
        .flatten()
}

/// Decides the class of every hand-written subject reachable from `knowledge` that is not decided
/// yet. Citations may form cycles, so the subjects are taken one strongly connected component
/// at a time, dependencies first (Tarjan).
fn settle_from<'a: 'p, 'p>(resolver: &Resolver<'a>, knowledge: &'p Knowledge) {
    if resolver
        .storage_classes
        .borrow()
        .contains_key(&knowledge.id)
    {
        return;
    }
    let mut tarjan = Tarjan {
        resolver,
        index: HashMap::new(),
        low: HashMap::new(),
        stack: Vec::new(),
        on_stack: HashSet::new(),
    };
    tarjan.visit(knowledge);
}

struct Tarjan<'r, 'a: 'p, 'p> {
    resolver: &'r Resolver<'a>,
    index: HashMap<String, usize>,
    low: HashMap<String, usize>,
    stack: Vec<&'p Knowledge>,
    on_stack: HashSet<String>,
}

impl<'a: 'p, 'p> Tarjan<'_, 'a, 'p> {
    fn visit(&mut self, knowledge: &'p Knowledge) {
        let resolver = self.resolver;
        let order = self.index.len();
        self.index.insert(knowledge.id.clone(), order);
        self.low.insert(knowledge.id.clone(), order);
        self.stack.push(knowledge);
        self.on_stack.insert(knowledge.id.clone());

        let mut next: Vec<&'p Knowledge> = Vec::new();
        subject_dependencies(knowledge, &mut |reference| {
            if let Target::Editable(dep) = target(resolver, knowledge, reference) {
                next.push(dep);
            }
            None
        });
        for dep in next {
            if resolver.storage_classes.borrow().contains_key(&dep.id) {
                continue;
            }
            if !self.index.contains_key(&dep.id) {
                self.visit(dep);
                let low = self.low[&knowledge.id].min(self.low[&dep.id]);
                self.low.insert(knowledge.id.clone(), low);
            } else if self.on_stack.contains(&dep.id) {
                let low = self.low[&knowledge.id].min(self.index[&dep.id]);
                self.low.insert(knowledge.id.clone(), low);
            }
        }

        if self.low[&knowledge.id] == self.index[&knowledge.id] {
            let mut component = Vec::new();
            while let Some(member) = self.stack.pop() {
                self.on_stack.remove(&member.id);
                let root = member.id == knowledge.id;
                component.push(member);
                if root {
                    break;
                }
            }
            settle(resolver, &component);
        }
    }
}

fn settle(resolver: &Resolver<'_>, component: &[&Knowledge]) {
    let mut assumed: HashMap<String, Option<SnapshotStorage>> = component
        .iter()
        .map(|member| (member.id.clone(), Some(SnapshotStorage::Plain)))
        .collect();
    loop {
        let mut changed = false;
        for member in component {
            let class = subject_dependencies(member, &mut |reference| match target(
                resolver, member, reference,
            ) {
                Target::Known(class) => class,
                Target::Editable(dep) => match assumed.get(&dep.id) {
                    Some(class) => *class,
                    None => resolver
                        .storage_classes
                        .borrow()
                        .get(&dep.id)
                        .copied()
                        .flatten(),
                },
            })
            .decide(resolver, member)
            .ok();
            if assumed.get(&member.id) != Some(&class) {
                assumed.insert(member.id.clone(), class);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    resolver.storage_classes.borrow_mut().extend(assumed);
}
