//! Snapshot encryption follows the versions used to produce or substantiate a subject,
//! enforcing the Ledger's confidentiality propagation invariants.

use std::collections::{HashMap, HashSet};

use evidence_ledger::Visibility;
use evidence_ledger::confidentiality::{DependencyVisibility, propagate};

use crate::format::{KnowledgeOrigin, Reference, VisibilityPolicy};
use crate::state::SnapshotStorage;
use crate::snapshot::{ResolveError, Resolver};
use crate::workspace::Pair;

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
        pair: &Pair,
    ) -> Result<SnapshotStorage, ResolveError> {
        let requested = pair.file.visibility.map(|vis| match vis {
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
                        pair.id,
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
                        pair.id
                    )))
                }
            }
        }
    }
}

pub(crate) fn subject_dependencies(
    pair: &Pair,
    reference_storage: &mut impl FnMut(&Reference) -> Option<SnapshotStorage>,
) -> Dependencies {
    let mut deps = Dependencies::default();
    if let Some(source) = &pair.derivation {
        deps.add(&source.rule, Some(source.storage));
    }
    for entry in pair.file.citations() {
        for reference in entry.from.refs() {
            let target_id = pair
                .resolve_target(&reference.target)
                .unwrap_or(&reference.target);
            if target_id != pair.id || reference.is_fixed() {
                deps.add(target_id, reference_storage(reference));
            }
        }
    }
    deps
}

pub(crate) fn reference_storage(
    resolver: &Resolver<'_>,
    from_pair: &Pair,
    reference: &Reference,
) -> Option<SnapshotStorage> {
    match target(resolver, from_pair, reference) {
        Target::Known(class) => class,
        Target::Editable(pair) => class_of(resolver, pair),
    }
}

pub(crate) fn editable(
    resolver: &Resolver<'_>,
    pair: &Pair,
) -> Result<SnapshotStorage, ResolveError> {
    settle_from(resolver, pair);
    subject_dependencies(pair, &mut |reference| {
        reference_storage(resolver, pair, reference)
    })
    .decide(resolver, pair)
}

/// What the class of a cited version rests on: a class already known, or the current version
/// of a hand-written subject, whose class follows from its own dependencies.
enum Target<'a> {
    Known(Option<SnapshotStorage>),
    Editable(&'a Pair),
}

fn target<'a>(resolver: &Resolver<'a>, from_pair: &Pair, reference: &Reference) -> Target<'a> {
    let Some(pair) = resolver.ws.resolve_ref(from_pair, reference) else {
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
                .and_then(|rev| resolver.fixed(Some(pair), rev).ok())
                .and_then(|version| version.storage()),
        );
    }
    match pair.file.origin() {
        KnowledgeOrigin::Generated => {
            Target::Known(resolver.current(pair).ok().and_then(|v| v.storage()))
        }
        KnowledgeOrigin::Written if pair.subject_path.exists() => Target::Editable(pair),
        KnowledgeOrigin::Written => Target::Known(None),
    }
}

fn class_of(resolver: &Resolver<'_>, pair: &Pair) -> Option<SnapshotStorage> {
    settle_from(resolver, pair);
    resolver
        .storage_classes
        .borrow()
        .get(&pair.id)
        .copied()
        .flatten()
}

/// Decides the class of every hand-written subject reachable from `pair` that is not decided
/// yet. Citations may form cycles, so the subjects are taken one strongly connected component
/// at a time, dependencies first (Tarjan).
fn settle_from<'a: 'p, 'p>(resolver: &Resolver<'a>, pair: &'p Pair) {
    if resolver.storage_classes.borrow().contains_key(&pair.id) {
        return;
    }
    let mut tarjan = Tarjan {
        resolver,
        index: HashMap::new(),
        low: HashMap::new(),
        stack: Vec::new(),
        on_stack: HashSet::new(),
    };
    tarjan.visit(pair);
}

struct Tarjan<'r, 'a: 'p, 'p> {
    resolver: &'r Resolver<'a>,
    index: HashMap<String, usize>,
    low: HashMap<String, usize>,
    stack: Vec<&'p Pair>,
    on_stack: HashSet<String>,
}

impl<'a: 'p, 'p> Tarjan<'_, 'a, 'p> {
    fn visit(&mut self, pair: &'p Pair) {
        let resolver = self.resolver;
        let order = self.index.len();
        self.index.insert(pair.id.clone(), order);
        self.low.insert(pair.id.clone(), order);
        self.stack.push(pair);
        self.on_stack.insert(pair.id.clone());

        let mut next: Vec<&'p Pair> = Vec::new();
        subject_dependencies(pair, &mut |reference| {
            if let Target::Editable(dep) = target(resolver, pair, reference) {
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
                let low = self.low[&pair.id].min(self.low[&dep.id]);
                self.low.insert(pair.id.clone(), low);
            } else if self.on_stack.contains(&dep.id) {
                let low = self.low[&pair.id].min(self.index[&dep.id]);
                self.low.insert(pair.id.clone(), low);
            }
        }

        if self.low[&pair.id] == self.index[&pair.id] {
            let mut component = Vec::new();
            while let Some(member) = self.stack.pop() {
                self.on_stack.remove(&member.id);
                let root = member.id == pair.id;
                component.push(member);
                if root {
                    break;
                }
            }
            settle(resolver, &component);
        }
    }
}

fn settle(resolver: &Resolver<'_>, component: &[&Pair]) {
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
