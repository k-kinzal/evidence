//! Snapshot encryption follows the versions used to produce or substantiate a subject.

use std::collections::{HashMap, HashSet};

use crate::format::{ClaimSource, ContentMode, Reference, SnapshotStorage};
use crate::snapshot::{ResolveError, Resolver};
use crate::workspace::Pair;

#[derive(Default)]
pub(crate) struct Dependencies {
    any: bool,
    blocker: Option<String>,
}

impl Dependencies {
    pub(crate) fn add(&mut self, id: &str, storage: Option<SnapshotStorage>) {
        self.any = true;
        if storage != Some(SnapshotStorage::Plain) && self.blocker.is_none() {
            let reason = if storage.is_some() {
                "is encrypted"
            } else {
                "has unknown storage"
            };
            self.blocker = Some(format!("`{id}` {reason}"));
        }
    }

    pub(crate) fn decide(
        &self,
        resolver: &Resolver<'_>,
        pair: &Pair,
    ) -> Result<SnapshotStorage, ResolveError> {
        let request = pair.file.storage.as_ref().and_then(|s| s.encryption);
        if !resolver.ws.encryption_enabled() {
            let blocker = if request == Some(true) {
                Some("the definition requires encryption")
            } else {
                self.blocker.as_deref()
            };
            return blocker.map_or(Ok(SnapshotStorage::Plain), |reason| {
                Err(ResolveError::StorageConflict(format!(
                    "`{}` cannot be stored with project encryption disabled: {reason}",
                    pair.id
                )))
            });
        }
        match request {
            Some(false) => match &self.blocker {
                None => Ok(SnapshotStorage::Plain),
                Some(reason) => Err(ResolveError::StorageConflict(format!(
                    "`{}` requests plaintext snapshots ([storage] encryption = false), but {reason}",
                    pair.id
                ))),
            },
            None if self.any && self.blocker.is_none() => Ok(SnapshotStorage::Plain),
            Some(true) | None => Ok(SnapshotStorage::Encrypted),
        }
    }
}

pub(crate) fn subject_dependencies(
    pair: &Pair,
    replacing_claims: Option<&str>,
    reference_storage: &mut impl FnMut(&Reference) -> Option<SnapshotStorage>,
) -> Dependencies {
    let mut deps = Dependencies::default();
    if let Some(membership) = &pair.membership {
        let storage = membership
            .current
            .as_ref()
            .and_then(|_| reference_storage(&Reference::Id(membership.parent.clone())));
        deps.add(&membership.parent, storage);
    }
    if pair
        .file
        .state
        .as_ref()
        .is_some_and(|s| s.pending.is_some())
        && pair
            .file
            .productions
            .iter()
            .any(|p| p.writes_claims() && Some(p.name.as_str()) != replacing_claims)
    {
        deps.add("previous evidence state", None);
    }
    for (claim, source) in pair.file.all_claims() {
        if let ClaimSource::Generated(production) = source {
            if Some(production) == replacing_claims {
                continue;
            }
            if let Some(state) = &pair.file.state {
                if let Some(run) = state.runs.get(production) {
                    for input in run.inputs.values() {
                        deps.add(&input.id, input.storage);
                    }
                }
                if let Some(pin) = state.pins.get(&claim.id) {
                    for (index, reference) in claim.evidence.iter().enumerate() {
                        if reference.id() != pair.id || reference.is_fixed() {
                            let storage = pin
                                .evidence
                                .get(index)
                                .filter(|p| p.key == reference.key())
                                .and_then(|p| p.storage);
                            deps.add(reference.id(), storage);
                        }
                    }
                    continue;
                }
            }
        }
        for reference in &claim.evidence {
            if reference.id() != pair.id || reference.is_fixed() {
                deps.add(reference.id(), reference_storage(reference));
            }
        }
    }
    deps
}

pub(crate) fn reference_storage(
    resolver: &Resolver<'_>,
    reference: &Reference,
) -> Option<SnapshotStorage> {
    match target(resolver, reference) {
        Target::Known(class) => class,
        Target::Editable(pair) => class_of(resolver, pair),
    }
}

pub(crate) fn editable(
    resolver: &Resolver<'_>,
    pair: &Pair,
) -> Result<SnapshotStorage, ResolveError> {
    settle_from(resolver, pair);
    subject_dependencies(pair, None, &mut |reference| {
        reference_storage(resolver, reference)
    })
    .decide(resolver, pair)
}

/// What the class of a cited version rests on: a class already known, or the current version
/// of a hand-written subject, whose class follows from its own dependencies.
enum Target<'a> {
    Known(Option<SnapshotStorage>),
    Editable(&'a Pair),
}

fn target<'a>(resolver: &Resolver<'a>, reference: &Reference) -> Target<'a> {
    let Some(pair) = resolver.ws.get(reference.id()) else {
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
    match pair.file.content_mode() {
        ContentMode::Produced => {
            Target::Known(resolver.current(pair).ok().and_then(|v| v.storage()))
        }
        ContentMode::Editable if pair.subject_path.exists() => Target::Editable(pair),
        ContentMode::Editable => Target::Known(None),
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
/// at a time, dependencies first (Tarjan). Within a component every member starts as
/// plaintext and becomes encrypted once something it rests on is not plaintext; a member only
/// ever moves away from plaintext, so this ends after at most one round per member. The result
/// is the largest set of plaintext subjects whose dependencies are all plaintext: a cycle of
/// public knowledge stays public, and one confidential member makes the whole cycle
/// confidential. Every subject is examined a bounded number of times, however many paths lead
/// to it.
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
        subject_dependencies(pair, None, &mut |reference| {
            if let Target::Editable(dep) = target(resolver, reference) {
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
            let class = subject_dependencies(member, None, &mut |reference| match target(
                resolver, reference,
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
