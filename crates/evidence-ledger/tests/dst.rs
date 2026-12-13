//! Deterministic Simulation Testing (DST) suite for `evidence-ledger`.
//!
//! Every scenario is driven solely by a `u64` seed with injected storage, entropy, and
//! fault-injecting in-memory wire channels. Any failure prints its exact seed for instant
//! deterministic reproduction.
#![cfg(test)]

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read as _, Write as _};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;

use evidence_ledger::confidentiality::{GrantKeySource, open_grant, publish_grant_with};
use evidence_ledger::objects::{EncryptionKey, ObjectKind};
use evidence_ledger::sim::{
    DuplexStream, FaultConfig, FaultyFactStorage, FaultyPartStorage, WireFault,
};
use evidence_ledger::transport::{Peer, PeerIdentity, PeerServer, PeerTransport, Policy};
use evidence_ledger::{
    BranchManifest, History, Ledger, MAIN, ObjectId, ObjectRoot, Part, Record, RecordLinks,
    SeededEntropy, SharedObjects, Visibility, decode_record, encode_record,
};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

/// Generic client record type completely independent of Evidence Core.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SimRecord {
    id: String,
    path: String,
    branch: String,
    line: String,
    parents: Vec<ObjectId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ancestor: Option<ObjectId>,
    dependencies: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    public_blob: Option<ObjectId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    grant: Option<evidence_ledger::confidentiality::ConfidentialGrant>,
    seq: u64,
    note: String,
}

impl Record for SimRecord {
    fn links(&self) -> RecordLinks<'_> {
        RecordLinks {
            id: &self.id,
            branch: &self.branch,
            line: &self.line,
            parents: &self.parents,
            ancestor: self.ancestor,
            path: &self.path,
            dependencies: &self.dependencies,
        }
    }

    fn objects(&self) -> Vec<ObjectRoot> {
        let mut roots = Vec::new();
        if let Some(id) = self.public_blob {
            roots.push(ObjectRoot::public(id, ObjectKind::Blob));
        }
        if let Some(grant) = &self.grant {
            roots.push(ObjectRoot::confidential(grant.object));
        }
        roots
    }
}

struct SimNode {
    name: String,
    facts: Arc<FaultyFactStorage>,
    parts: Arc<FaultyPartStorage>,
    ledger: Ledger<SimRecord>,
    /// Ground-truth immutability tracker: once accepted, a record's canonical bytes never change.
    observed_records: BTreeMap<ObjectId, Vec<u8>>,
}

impl SimNode {
    fn new(name: String, seed: u64, faults: FaultConfig) -> Self {
        let facts = Arc::new(FaultyFactStorage::new(seed ^ 0x1111_2222, faults));
        let parts = Arc::new(FaultyPartStorage::new(seed ^ 0x3333_4444, faults));
        let objects = SharedObjects::with_storage(Arc::clone(&parts) as _);
        let ledger = Ledger::with_backends(Arc::clone(&facts) as _, objects);
        Self {
            name,
            facts,
            parts,
            ledger,
            observed_records: BTreeMap::new(),
        }
    }

    fn set_faults(&self, enabled: bool) {
        self.facts.set_enabled(enabled);
        self.parts.set_enabled(enabled);
    }
}

/// Independent brute-force reference oracle verifying all Ledger DAG invariants on a node.
fn assert_node_invariants(node: &mut SimNode, seed: u64, step: usize) {
    // Temporarily disable transient I/O faults while auditing the node's durable state.
    node.set_faults(false);
    let history = node.ledger.verify_records().unwrap_or_else(|e| {
        panic!(
            "seed={seed} step={step} node={} verify_records failed: {e}",
            node.name
        )
    });

    // 1. Immutability: every previously accepted record still exists with identical canonical bytes.
    for (&id, old_bytes) in &node.observed_records {
        let rec = history.get(&id).unwrap_or_else(|| {
            panic!(
                "seed={seed} step={step} node={} lost immutable record {id}",
                node.name
            )
        });
        let cur_bytes = encode_record(rec).unwrap();
        assert_eq!(
            cur_bytes, *old_bytes,
            "seed={seed} step={step} node={} mutated record {id}",
            node.name
        );
    }
    for (&id, rec) in history.iter() {
        let bytes = encode_record(rec).unwrap();
        assert_eq!(ObjectId::of(&bytes), id);
        assert_eq!(decode_record::<SimRecord>(id, &bytes).unwrap(), *rec);
        node.observed_records.entry(id).or_insert(bytes);
    }

    // 2. Topological parent-first validity.
    let order = history.parent_first();
    assert_eq!(
        order.len(),
        history.len(),
        "seed={seed} step={step} parent_first omitted or duplicated records"
    );
    let mut emitted = BTreeSet::new();
    for id in &order {
        let rec = &history[id];
        for p in &rec.parents {
            assert!(
                emitted.contains(p),
                "seed={seed} step={step} parent {p} appeared after child {id}"
            );
            assert_eq!(
                history[p].id, rec.id,
                "seed={seed} step={step} cross-stream parent edge"
            );
        }
        assert!(
            emitted.insert(*id),
            "seed={seed} step={step} duplicate in parent_first"
        );
    }

    // 3. Heads antichain & dominance on every branch line.
    let mut lines: BTreeSet<String> = history.branches().keys().map(ToString::to_string).collect();
    lines.insert(MAIN.into());
    for line in &lines {
        let heads = history.heads(line, |_| true);
        let head_set: BTreeSet<ObjectId> = heads.values().flatten().copied().collect();
        // Antichain: no head is an ancestor of another head.
        for &h1 in &head_set {
            let anc1 = history.ancestors([h1]);
            for &h2 in &head_set {
                if h1 != h2 {
                    assert!(
                        !anc1.contains(&h2),
                        "seed={seed} step={step} heads violate antichain: {h2} is ancestor of {h1}"
                    );
                }
            }
        }
        // Dominance: every record on `line` is an ancestor of some head on `line`.
        for (&id, rec) in history.iter() {
            if rec.line == *line {
                let stream_heads = heads.get(&rec.id).unwrap_or_else(|| {
                    panic!(
                        "seed={seed} step={step} stream {} missing head on {line}",
                        rec.id
                    )
                });
                let dominated = stream_heads
                    .iter()
                    .any(|&h| history.ancestors([h]).contains(&id));
                assert!(
                    dominated,
                    "seed={seed} step={step} record {id} not dominated by heads on {line}"
                );
            }
        }
        // Common ancestor: permutation invariance & maximality for all forked streams.
        for stream_heads in heads.values() {
            if stream_heads.len() >= 2 {
                let fwd = history.common_ancestor(stream_heads);
                let mut rev = stream_heads.clone();
                rev.reverse();
                let bwd = history.common_ancestor(&rev);
                assert_eq!(
                    fwd, bwd,
                    "seed={seed} step={step} common_ancestor not permutation-invariant"
                );
                if let Some(ca) = fwd {
                    for &h in stream_heads {
                        assert!(
                            history.ancestors([h]).contains(&ca),
                            "seed={seed} step={step} common_ancestor {ca} is not ancestor of {h}"
                        );
                    }
                    // Maximality: no other common ancestor strictly descends from `ca`.
                    for &cand in history.keys() {
                        if cand != ca
                            && stream_heads
                                .iter()
                                .all(|&h| history.ancestors([h]).contains(&cand))
                        {
                            assert!(
                                !history.ancestors([cand]).contains(&ca),
                                "seed={seed} step={step} common_ancestor {ca} is strictly below {cand}"
                            );
                        }
                    }
                }
            }
        }
    }
}

/// Runs a wire-protocol session between a client closure and a `PeerServer` over `DuplexStream`.
fn run_wire_session<T: Send>(
    server: &PeerServer<SimRecord>,
    peer_id: &PeerIdentity,
    client_fault: WireFault,
    server_fault: WireFault,
    client_fn: impl FnOnce(DuplexStream) -> T + Send,
) -> T {
    let (client_stream, mut server_stream) =
        DuplexStream::pair_with_faults(client_fault, server_fault);
    std::thread::scope(|scope| {
        let srv = scope.spawn(move || {
            let _ = server.handle_stream(&mut server_stream, peer_id);
        });
        let out = client_fn(client_stream);
        srv.join().unwrap();
        out
    })
}

fn permissive_policy() -> Policy {
    Policy::new(
        true,
        BTreeMap::from([("*".into(), vec!["loopback".into()])]),
        None,
        None,
    )
    .unwrap()
}

/// Runs one full deterministic multi-node simulation for `seed`, returning final cluster fingerprint.
fn run_cluster_simulation(seed: u64, steps: usize) -> (Vec<ObjectId>, u64, usize) {
    let mut rng = SeededEntropy::new(seed);
    let node_count = 5usize;
    let streams = ["doc_a", "doc_b", "doc_c", "doc_d"];
    let master_key = EncryptionKey::new(Zeroizing::new([0x77; 32]));
    let faults = FaultConfig {
        read_fail_per_mille: 40,
        write_fail_per_mille: 40,
    };

    let mut nodes: Vec<SimNode> = (0..node_count)
        .map(|i| {
            SimNode::new(
                format!("node_{i}"),
                seed.wrapping_add((i as u64 + 1) * 997),
                faults,
            )
        })
        .collect();

    // Directed (asymmetric) reachability matrix: `can_reach[a][b]` allows one-way partitions.
    let mut can_reach = vec![vec![true; node_count]; node_count];
    let mut branch_names = vec![MAIN.to_owned()];
    let mut seq = 0u64;

    for step in 0..steps {
        for n in &nodes {
            n.set_faults(true);
        }
        let action = rng.next_usize(100);

        if action < 12 {
            // Reconfigure network partitions: full heal, symmetric split-brain, or asymmetric links.
            if rng.chance(1, 3) {
                for row in &mut can_reach {
                    row.fill(true);
                }
            } else {
                for (i, row) in can_reach.iter_mut().enumerate() {
                    for (j, link) in row.iter_mut().enumerate() {
                        *link = i == j || rng.chance(1, 2);
                    }
                }
            }
        } else if action < 48 {
            // Author a new version (possibly with public blob, confidential grant, dependency, or merge).
            let idx = rng.next_usize(node_count);
            let stream = streams[rng.next_usize(streams.len())];
            let branch_idx = rng.next_usize(branch_names.len());
            let branch = branch_names[branch_idx].clone();
            if let Ok(mut history) = nodes[idx].ledger.records() {
                let line = if branch == MAIN {
                    MAIN.to_owned()
                } else {
                    let matching: Vec<String> = history
                        .branches()
                        .iter()
                        .filter(|(_, m)| m.name == branch)
                        .map(|(id, _)| id.to_string())
                        .collect();
                    if matching.is_empty() {
                        continue;
                    }
                    matching[rng.next_usize(matching.len())].clone()
                };
                let heads = history.heads(&line, |_| true);
                let mut parents = heads.get(stream).cloned().unwrap_or_default();
                if parents.is_empty()
                    && line != MAIN
                    && let Ok(line_id) = line.parse::<ObjectId>()
                    && let Some(manifest) = history.branches().get(&line_id)
                    && let Some(&seed_id) = manifest.seed.get(stream)
                    && history.contains_key(&seed_id)
                {
                    parents.push(seed_id);
                }
                parents.sort();
                parents.dedup();
                let ancestor = if parents.len() >= 2 {
                    history.common_ancestor(&parents)
                } else {
                    None
                };

                let mut deps = BTreeSet::new();
                let dep_cand = streams[rng.next_usize(streams.len())];
                if dep_cand != stream && rng.chance(1, 2) {
                    deps.insert(dep_cand.to_owned());
                }

                let objects = nodes[idx].ledger.object_store();
                let public_blob = if rng.chance(1, 2) {
                    let payload = format!("blob-seed-{seed}-step-{step}-node-{idx}");
                    objects.put(Visibility::Public, payload.as_bytes()).ok()
                } else {
                    None
                };
                let grant = if rng.chance(1, 3) {
                    let body = format!("secret-seed-{seed}-step-{step}");
                    if rng.chance(1, 2) {
                        publish_grant_with(
                            &objects,
                            stream,
                            br#"{"sim":true}"#,
                            body.as_bytes(),
                            GrantKeySource::MasterKey(&master_key),
                            &mut rng,
                        )
                        .ok()
                    } else {
                        let poss_inputs = vec!["dep_root".to_owned()];
                        let poss_digest = [0xA5u8; 32];
                        publish_grant_with(
                            &objects,
                            stream,
                            br#"{"sim":true}"#,
                            body.as_bytes(),
                            GrantKeySource::Possession {
                                inputs: &poss_inputs,
                                dependency_digest: &poss_digest,
                            },
                            &mut rng,
                        )
                        .ok()
                    }
                } else {
                    None
                };

                seq += 1;
                let rec = SimRecord {
                    id: stream.to_owned(),
                    path: format!("docs/{stream}.txt"),
                    branch,
                    line,
                    parents,
                    ancestor,
                    dependencies: deps,
                    public_blob,
                    grant,
                    seq,
                    note: format!("s{step}"),
                };
                let _ = nodes[idx].ledger.author(&mut history, rec);
            }
        } else if action < 56 && branch_names.len() < 5 {
            // Create a new branch manifest from a node's current main heads.
            // Deliberately reuse `"feature"` to exercise distinct lines sharing a branch name.
            let idx = rng.next_usize(node_count);
            if let Ok(history) = nodes[idx].ledger.records() {
                let heads = history.heads(MAIN, |_| true);
                if heads.values().all(|h| h.len() == 1) {
                    let seed_map: BTreeMap<String, ObjectId> =
                        heads.into_iter().map(|(k, v)| (k, v[0])).collect();
                    let bname = if rng.chance(1, 2) {
                        "feature".to_owned()
                    } else {
                        format!("br_{}", branch_names.len())
                    };
                    if let Ok(manifest) = BranchManifest::new_with(&bname, seed_map, &mut rng)
                        && nodes[idx].ledger.save_manifest(&manifest).is_ok()
                        && !branch_names.contains(&bname)
                    {
                        branch_names.push(bname);
                    }
                }
            }
        } else if action < 88 {
            // Synchronize two connected nodes (50% Peer::memory, 50% full wire protocol with optional faults!).
            let a = rng.next_usize(node_count);
            let b = rng.next_usize(node_count);
            if a == b || !can_reach[a][b] {
                continue;
            }
            let branch = branch_names[rng.next_usize(branch_names.len())].clone();
            let use_wire = rng.chance(1, 2);

            if use_wire {
                // Inject occasional wire truncation, header OR mid-payload corruption, or tiny reads!
                let client_fault = WireFault {
                    cut_after_bytes: rng.chance(1, 8).then(|| 12 + rng.next_usize(1024)),
                    corrupt_at_byte: rng.chance(1, 10).then(|| 4 + rng.next_usize(2048)),
                    max_read_chunk: rng.chance(1, 3).then(|| 1 + rng.next_usize(11)),
                };
                let server_fault = WireFault {
                    cut_after_bytes: rng.chance(1, 8).then(|| 12 + rng.next_usize(1024)),
                    corrupt_at_byte: rng.chance(1, 10).then(|| 4 + rng.next_usize(2048)),
                    max_read_chunk: rng.chance(1, 3).then(|| 1 + rng.next_usize(11)),
                };
                let server = PeerServer::new(nodes[b].ledger.clone(), permissive_policy());
                let peer_id = PeerIdentity::loopback();
                let src_ledger = nodes[a].ledger.clone();
                let b_name = nodes[b].name.clone();
                let target_subset = if rng.chance(1, 2) {
                    Some(BTreeSet::from([
                        streams[rng.next_usize(streams.len())].to_owned()
                    ]))
                } else {
                    None
                };
                let fetched = run_wire_session(
                    &server,
                    &peer_id,
                    client_fault,
                    server_fault,
                    move |stream| {
                        let Ok(mut peer) = Peer::<SimRecord>::from_stream(stream) else {
                            return None;
                        };
                        if let Ok(hist_a) = src_ledger.records() {
                            for id in hist_a.parent_first() {
                                if peer.offer(id, &src_ledger).is_err() {
                                    return None;
                                }
                            }
                            for manifest in hist_a.branches().values() {
                                if peer.offer_branch(manifest).is_err() {
                                    return None;
                                }
                            }
                            if let Ok(known) = src_ledger.received(&hist_a, &b_name) {
                                return peer.fetch(&branch, target_subset.as_ref(), &known).ok();
                            }
                        }
                        None
                    },
                );
                if let Some(incoming) = fetched
                    && let Ok(mut hist_a) = nodes[a].ledger.records()
                {
                    let b_name = nodes[b].name.clone();
                    let _ = nodes[a]
                        .ledger
                        .import_history(&mut hist_a, &b_name, incoming);
                }
            } else {
                let mut peer = Peer::memory(nodes[b].ledger.clone());
                if let Ok(hist_a) = nodes[a].ledger.records() {
                    for id in hist_a.parent_first() {
                        let _ = peer.offer(id, &nodes[a].ledger);
                    }
                    for manifest in hist_a.branches().values() {
                        let _ = peer.offer_branch(manifest);
                    }
                }
            }
        } else {
            // Byzantine attack against a random honest node — MUST always be rejected!
            let victim = rng.next_usize(node_count);
            nodes[victim].set_faults(false);
            let before_inv = nodes[victim].ledger.inventory_id().unwrap();

            // Attack 1: Record with missing parent
            let forged_missing_parent = SimRecord {
                id: "doc_a".into(),
                path: "docs/doc_a.txt".into(),
                branch: MAIN.into(),
                line: MAIN.into(),
                parents: vec![ObjectId::of(b"nonexistent-parent")],
                ancestor: None,
                dependencies: BTreeSet::new(),
                public_blob: None,
                grant: None,
                seq: 999_999,
                note: "byzantine".into(),
            };
            assert!(nodes[victim].ledger.save(&forged_missing_parent).is_err());

            // Attack 2: Record with self-dependency
            let forged_self_dep = SimRecord {
                id: "doc_a".into(),
                path: "docs/doc_a.txt".into(),
                branch: MAIN.into(),
                line: MAIN.into(),
                parents: Vec::new(),
                ancestor: None,
                dependencies: BTreeSet::from(["doc_a".into()]),
                public_blob: None,
                grant: None,
                seq: 999_998,
                note: "byzantine".into(),
            };
            assert!(nodes[victim].ledger.save(&forged_self_dep).is_err());

            // Attack 3: Corrupted object part offered via receive
            let good_obj = ObjectId::of(b"legitimate");
            let mut rec_with_obj = SimRecord {
                id: "doc_a".into(),
                path: "docs/doc_a.txt".into(),
                branch: MAIN.into(),
                line: MAIN.into(),
                parents: Vec::new(),
                ancestor: None,
                dependencies: BTreeSet::new(),
                public_blob: Some(good_obj),
                grant: None,
                seq: 999_997,
                note: "byzantine-obj".into(),
            };
            // Only corrupt bytes; `receive` must fail digest verification and not persist the record.
            let res = nodes[victim]
                .ledger
                .receive(&rec_with_obj, |_| Ok(Some(b"tampered bytes".to_vec())));
            assert!(res.is_err());

            // Attack 4: Cross-stream parent if victim already has any record
            if let Ok(hist) = nodes[victim].ledger.records()
                && let Some((&existing_id, existing_rec)) = hist.iter().next()
            {
                rec_with_obj.id = if existing_rec.id == "doc_a" {
                    "doc_b".into()
                } else {
                    "doc_a".into()
                };
                rec_with_obj.public_blob = None;
                rec_with_obj.parents = vec![existing_id];
                assert!(nodes[victim].ledger.save(&rec_with_obj).is_err());

                // Attack 5: Wire-level Byzantine OfferBranch with poisoned seed (stream mismatch)
                let wrong_stream = if existing_rec.id == "doc_a" {
                    "doc_b".to_owned()
                } else {
                    "doc_a".to_owned()
                };
                let poisoned = BranchManifest::new_with(
                    "poisoned",
                    BTreeMap::from([(wrong_stream, existing_id)]),
                    &mut rng,
                )
                .unwrap();
                let server = PeerServer::new(nodes[victim].ledger.clone(), permissive_policy());
                let peer_id = PeerIdentity::loopback();
                let wire_res = run_wire_session(
                    &server,
                    &peer_id,
                    WireFault::default(),
                    WireFault::default(),
                    move |stream| {
                        let mut peer = Peer::<SimRecord>::from_stream(stream)?;
                        peer.offer_branch(&poisoned)
                    },
                );
                assert!(
                    wire_res.is_err(),
                    "seed={seed} step={step} wire OfferBranch accepted poisoned seed"
                );
            }

            // Attack 6: Reverse-order OfferBranch referencing an unarrived record hash under wrong stream
            let future_rec = SimRecord {
                id: "doc_a".into(),
                path: "docs/doc_a.txt".into(),
                branch: MAIN.into(),
                line: MAIN.into(),
                parents: Vec::new(),
                ancestor: None,
                dependencies: BTreeSet::new(),
                public_blob: None,
                grant: None,
                seq: 888_000 + u64::try_from(step).unwrap(),
                note: "unarrived-target".into(),
            };
            let future_id = ObjectId::of(&encode_record(&future_rec).unwrap());
            let reverse_poison = BranchManifest::new_with(
                "reverse_poison",
                BTreeMap::from([("doc_b".into(), future_id)]),
                &mut rng,
            )
            .unwrap();
            let rev_server = PeerServer::new(nodes[victim].ledger.clone(), permissive_policy());
            let rev_res = run_wire_session(
                &rev_server,
                &PeerIdentity::loopback(),
                WireFault::default(),
                WireFault::default(),
                move |stream| {
                    let mut peer = Peer::<SimRecord>::from_stream(stream)?;
                    peer.offer_branch(&reverse_poison)
                },
            );
            assert!(
                rev_res.is_err(),
                "seed={seed} step={step} reverse-order OfferBranch accepted unarrived seed"
            );

            assert_eq!(
                nodes[victim].ledger.inventory_id().unwrap(),
                before_inv,
                "seed={seed} step={step} Byzantine attack altered honest node state"
            );
        }

        // Periodically run full brute-force invariant oracle across all nodes.
        if step % 10 == 0 {
            for node in &mut nodes {
                assert_node_invariants(node, seed, step);
            }
        }
    }

    // === HEAL ALL PARTITIONS & DISABLE TRANSIENT FAULTS -> VERIFY STRONG EVENTUAL CONSISTENCY ===
    for node in &nodes {
        node.set_faults(false);
    }
    // Two full ring passes over the REAL wire protocol propagate every node's authored records
    // and shared objects to every other node (even records previously fetched without objects).
    for round in 0..2 {
        for i in 0..node_count {
            let next = (i + 1) % node_count;
            let server = PeerServer::new(nodes[next].ledger.clone(), permissive_policy());
            let src = nodes[i].ledger.clone();
            let peer_id = PeerIdentity::loopback();
            run_wire_session(
                &server,
                &peer_id,
                WireFault::default(),
                WireFault::default(),
                move |stream| {
                    let mut peer = Peer::<SimRecord>::from_stream(stream).unwrap();
                    let hist = src.records().unwrap();
                    for id in hist.parent_first() {
                        let offer = peer.offer(id, &src).unwrap();
                        if round == 1 && i == node_count - 1 {
                            assert!(offer.complete, "seed={seed} final healed offer incomplete");
                        }
                    }
                    for manifest in hist.branches().values() {
                        peer.offer_branch(manifest).unwrap();
                    }
                },
            );
        }
    }

    // Verify all invariants AND exact Strong Eventual Consistency across all nodes!
    let mut final_invs = Vec::with_capacity(node_count);
    let mut total_faults = 0u64;
    for node in &mut nodes {
        assert_node_invariants(node, seed, steps);
        final_invs.push(node.ledger.inventory_id().unwrap());
        total_faults += node.facts.injected_faults() + node.parts.injected_faults();
    }

    let expected_inv = final_invs[0];
    let expected_hist = nodes[0].ledger.records().unwrap();
    for i in 1..node_count {
        assert_eq!(
            final_invs[i], expected_inv,
            "seed={seed} SEC violation: node_{i} inventory diverged from node_0"
        );
        let hist_i = nodes[i].ledger.records().unwrap();
        assert_eq!(
            hist_i.keys().collect::<Vec<_>>(),
            expected_hist.keys().collect::<Vec<_>>(),
            "seed={seed} SEC violation: node_{i} record set diverged"
        );
        assert_eq!(
            hist_i.branches(),
            expected_hist.branches(),
            "seed={seed} SEC violation: node_{i} branch manifests diverged"
        );
        let mut all_lines: BTreeSet<String> = expected_hist
            .branches()
            .keys()
            .map(ToString::to_string)
            .collect();
        all_lines.insert(MAIN.into());
        for line in &all_lines {
            assert_eq!(
                hist_i.heads(line, |_| true),
                expected_hist.heads(line, |_| true),
                "seed={seed} SEC violation: node_{i} heads diverged on line {line}"
            );
        }
        // Verify all shared objects & confidential grants are complete and decryptable on every node!
        let objs = nodes[i].ledger.object_store();
        let live_roots: Vec<ObjectRoot> = hist_i.values().flat_map(Record::objects).collect();
        let report = objs.verify_roots(live_roots.clone()).unwrap();
        assert!(
            report.missing.is_empty() && report.corrupt.is_empty(),
            "seed={seed} node_{i} shared objects damaged: {report:?}"
        );
        // Verify GC preserves every live shared object root and collects unreferenced garbage.
        let orphan = objs
            .put(Visibility::Public, b"orphan-gc-garbage".as_slice())
            .unwrap();
        let removed = objs.gc(live_roots.clone()).unwrap();
        assert!(
            removed >= 1,
            "seed={seed} node_{i} GC failed to collect unreferenced orphan {orphan}"
        );
        let post_gc_report = objs.verify_roots(live_roots).unwrap();
        assert!(
            post_gc_report.missing.is_empty() && post_gc_report.corrupt.is_empty(),
            "seed={seed} node_{i} GC damaged live objects: {post_gc_report:?}"
        );
        for rec in hist_i.values() {
            if let Some(grant) = &rec.grant {
                let mut plain = Vec::new();
                let opened = match &grant.access {
                    evidence_ledger::confidentiality::GrantAccess::MasterKey { .. } => open_grant(
                        &objs,
                        &rec.id,
                        grant,
                        GrantKeySource::MasterKey(&master_key),
                        &mut plain,
                    )
                    .unwrap()
                    .unwrap(),
                    evidence_ledger::confidentiality::GrantAccess::Possession { inputs } => {
                        let poss_digest = [0xA5u8; 32];
                        let wrong_digest = [0x5Au8; 32];
                        assert!(
                            open_grant(
                                &objs,
                                &rec.id,
                                grant,
                                GrantKeySource::Possession {
                                    inputs,
                                    dependency_digest: &wrong_digest,
                                },
                                &mut Vec::new(),
                            )
                            .is_err(),
                            "seed={seed} Possession grant opened with wrong dependency digest"
                        );
                        open_grant(
                            &objs,
                            &rec.id,
                            grant,
                            GrantKeySource::Possession {
                                inputs,
                                dependency_digest: &poss_digest,
                            },
                            &mut plain,
                        )
                        .unwrap()
                        .unwrap()
                    }
                };
                assert_eq!(opened.0, br#"{"sim":true}"#);
                assert_eq!(opened.1, ObjectId::of(&plain));
            }
        }
    }

    (final_invs, total_faults, expected_hist.len())
}

#[test]
fn dst_multi_node_partitions_faults_byzantine_and_sec_convergence() {
    let mut total_records = 0usize;
    let mut total_faults = 0u64;
    for seed in 1..=16u64 {
        let (_, faults, records) = run_cluster_simulation(seed * 0x9e37_79b9, 60);
        total_records += records;
        total_faults += faults;
    }
    assert!(
        total_records > 100,
        "simulation should exercise substantial history"
    );
    assert!(
        total_faults > 0,
        "simulation should actually inject transient faults"
    );
}

#[test]
fn dst_is_bit_for_bit_reproducible_from_seed() {
    let seed = 0xdead_beef_cafe_1234;
    let run1 = run_cluster_simulation(seed, 50);
    let run2 = run_cluster_simulation(seed, 50);
    assert_eq!(
        run1, run2,
        "same DST seed must produce identical cluster state"
    );
}

#[test]
fn dst_range_reconciliation_over_large_divergent_sets_with_wire_faults() {
    let mut rng = SeededEntropy::new(0x5151_5151);
    let alice = Ledger::<SimRecord>::in_memory();
    let bob = Ledger::<SimRecord>::in_memory();

    // Populate >160 records across 10 streams (exceeding LEAF = 64 to trigger multi-level radix-16 splits).
    let mut shared_ids = Vec::new();
    for s in 0..10 {
        let mut parent = None;
        for step in 0..16 {
            let rec = SimRecord {
                id: format!("stream_{s}"),
                path: format!("s/stream_{s}.txt"),
                branch: MAIN.into(),
                line: MAIN.into(),
                parents: parent.into_iter().collect(),
                ancestor: None,
                dependencies: BTreeSet::new(),
                public_blob: None,
                grant: None,
                seq: u64::try_from(s * 100 + step).unwrap(),
                note: format!("v{step}"),
            };
            let id = alice.save(&rec).unwrap();
            // Give Bob the first half of every stream so sets partially overlap.
            if step < 8 {
                bob.save(&rec).unwrap();
                shared_ids.push(id);
            }
            parent = Some(id);
        }
    }

    // Add 10 Bob-only records on another stream.
    let mut bob_parent = None;
    for step in 0..10 {
        let rec = SimRecord {
            id: "bob_only".into(),
            path: "s/bob_only.txt".into(),
            branch: MAIN.into(),
            line: MAIN.into(),
            parents: bob_parent.into_iter().collect(),
            ancestor: None,
            dependencies: BTreeSet::new(),
            public_blob: None,
            grant: None,
            seq: step,
            note: "bob".into(),
        };
        bob_parent = Some(bob.save(&rec).unwrap());
    }

    let server = PeerServer::new(alice.clone(), permissive_policy());
    let peer_id = PeerIdentity::loopback();

    // First attempt with deliberate mid-stream cut: must cleanly error without corrupting Bob.
    let before_bob = bob.inventory_id().unwrap();
    let cut_res = run_wire_session(
        &server,
        &peer_id,
        WireFault::default(),
        WireFault {
            cut_after_bytes: Some(256),
            corrupt_at_byte: None,
            max_read_chunk: Some(5),
        },
        |stream| {
            let mut peer = Peer::<SimRecord>::from_stream(stream)?;
            peer.fetch(MAIN, None, &History::new())
        },
    );
    assert!(cut_res.is_err());
    assert_eq!(bob.inventory_id().unwrap(), before_bob);

    // Second attempt with tiny 7-byte chunked reads (stressing frame reassembly) succeeds and reconciles exact delta!
    let bob_known = bob.records().unwrap();
    let fetched = run_wire_session(
        &server,
        &peer_id,
        WireFault {
            max_read_chunk: Some(7),
            ..WireFault::default()
        },
        WireFault {
            max_read_chunk: Some(7),
            ..WireFault::default()
        },
        move |stream| {
            let mut peer = Peer::<SimRecord>::from_stream(stream).unwrap();
            peer.fetch(MAIN, None, &bob_known).unwrap()
        },
    );

    let alice_hist = alice.records().unwrap();
    assert_eq!(fetched.len(), alice_hist.len());
    assert_eq!(
        fetched.keys().collect::<Vec<_>>(),
        alice_hist.keys().collect::<Vec<_>>()
    );
    let mut bob_hist = bob.records().unwrap();
    let added = bob.import_history(&mut bob_hist, "alice", fetched).unwrap();
    assert_eq!(added, 80); // 10 streams * 8 missing records
    for id in alice_hist.keys() {
        assert!(bob.has_receipt("alice", *id));
    }
    // Prevent unused warning for rng
    assert_ne!(rng.next_u64(), 0);
}

#[test]
fn dst_partial_replica_targeted_sync_and_missing_vs_corrupt_verification() {
    let hub = Ledger::<SimRecord>::in_memory();
    let partial_facts = Arc::new(FaultyFactStorage::new(1, FaultConfig::default()));
    let partial_parts = Arc::new(FaultyPartStorage::new(2, FaultConfig::default()));
    let partial = Ledger::with_backends(
        Arc::clone(&partial_facts) as _,
        SharedObjects::with_storage(Arc::clone(&partial_parts) as _),
    );

    let hub_objs = hub.object_store();
    let blob_a = hub_objs
        .put(Visibility::Public, b"data a".as_slice())
        .unwrap();
    let blob_b = hub_objs
        .put(Visibility::Public, b"data b".as_slice())
        .unwrap();
    let blob_c = hub_objs
        .put(Visibility::Public, b"unrelated c".as_slice())
        .unwrap();

    let rec_a = SimRecord {
        id: "a".into(),
        path: "p/a.txt".into(),
        branch: MAIN.into(),
        line: MAIN.into(),
        parents: vec![],
        ancestor: None,
        dependencies: BTreeSet::new(),
        public_blob: Some(blob_a),
        grant: None,
        seq: 1,
        note: "a".into(),
    };
    let rec_b = SimRecord {
        id: "b".into(),
        path: "p/b.txt".into(),
        branch: MAIN.into(),
        line: MAIN.into(),
        parents: vec![],
        ancestor: None,
        dependencies: BTreeSet::from(["a".into()]),
        public_blob: Some(blob_b),
        grant: None,
        seq: 2,
        note: "b".into(),
    };
    let rec_c = SimRecord {
        id: "c".into(),
        path: "p/c.txt".into(),
        branch: MAIN.into(),
        line: MAIN.into(),
        parents: vec![],
        ancestor: None,
        dependencies: BTreeSet::new(),
        public_blob: Some(blob_c),
        grant: None,
        seq: 3,
        note: "c".into(),
    };
    let id_a = hub.save(&rec_a).unwrap();
    let id_b = hub.save(&rec_b).unwrap();
    let id_c = hub.save(&rec_c).unwrap();

    // Partial replica fetches ONLY target "b" -> must receive "b" AND transitive dependency "a", NOT "c".
    let server = PeerServer::new(hub.clone(), permissive_policy());
    let peer_id = PeerIdentity::loopback();
    let targets = BTreeSet::from(["b".into()]);
    let incoming = run_wire_session(
        &server,
        &peer_id,
        WireFault::default(),
        WireFault::default(),
        move |stream| {
            let mut peer = Peer::<SimRecord>::from_stream(stream).unwrap();
            peer.fetch(MAIN, Some(&targets), &History::new()).unwrap()
        },
    );
    assert!(incoming.contains_key(&id_a));
    assert!(incoming.contains_key(&id_b));
    assert!(!incoming.contains_key(&id_c));

    let mut partial_hist = partial.records().unwrap();
    partial
        .import_history(&mut partial_hist, "hub", incoming)
        .unwrap();

    // Neither object has been downloaded yet -> verify_roots reports BOTH as missing, ZERO corrupt.
    let report = partial
        .object_store()
        .verify_roots(partial_hist.values().flat_map(Record::objects))
        .unwrap();
    assert_eq!(report.missing.len(), 2);
    assert_eq!(report.corrupt, []);

    // Fetch ONLY blob_b's manifest + chunk, leave blob_a missing -> missing=[blob_a], corrupt=[].
    let mut mem_peer = Peer::memory(hub.clone());
    assert!(
        partial
            .object_store()
            .copy_from([ObjectRoot::public(blob_b, ObjectKind::Blob)], |part| {
                mem_peer.get(part)
            })
            .unwrap()
    );
    let report = partial
        .object_store()
        .verify_roots(partial_hist.values().flat_map(Record::objects))
        .unwrap();
    assert_eq!(report.missing, vec![blob_a]);
    assert_eq!(report.corrupt, []);

    // Inject silent bit-rot into blob_b's chunk -> verify_roots MUST flag corruption!
    let chunk_b = Part {
        visibility: Visibility::Public,
        manifest: false,
        id: ObjectId::of(b"data b"),
    };
    partial_parts.corrupt_part(chunk_b, b"BITROT".to_vec());
    let report = partial
        .object_store()
        .verify_roots(partial_hist.values().flat_map(Record::objects))
        .unwrap();
    assert_eq!(report.missing, vec![blob_a]);
    assert!(report.corrupt.contains(&blob_b));
    assert!(report.corrupt.contains(&chunk_b.id));
}

#[test]
fn dst_policy_acl_and_per_principal_quota_isolation() {
    let hub = Ledger::<SimRecord>::in_memory();
    let alice_cert = ObjectId::of(b"alice-cert");
    let bob_cert = ObjectId::of(b"bob-cert");

    let policy = Policy::new(
        true,
        BTreeMap::from([
            ("main".into(), vec![alice_cert.to_string()]),
            ("*".into(), vec![bob_cert.to_string()]),
        ]),
        Some(512),
        Some(700),
    )
    .unwrap()
    .with_read_allow(&[alice_cert.to_string(), bob_cert.to_string()])
    .unwrap();
    let server = PeerServer::new(hub.clone(), policy);

    let alice_id = PeerIdentity::new(IpAddr::V4(Ipv4Addr::LOCALHOST), Some(alice_cert));
    let bob_id = PeerIdentity::new(IpAddr::V4(Ipv4Addr::LOCALHOST), Some(bob_cert));
    let outsider_id = PeerIdentity::new(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 99)), None);

    // Outsider cannot even read.
    let outsider_res = run_wire_session(
        &server,
        &outsider_id,
        WireFault::default(),
        WireFault::default(),
        Peer::<SimRecord>::from_stream,
    );
    assert!(outsider_res.is_err());

    let src = Ledger::<SimRecord>::in_memory();
    let rec1 = SimRecord {
        id: "k".into(),
        path: "k.txt".into(),
        branch: MAIN.into(),
        line: MAIN.into(),
        parents: vec![],
        ancestor: None,
        dependencies: BTreeSet::new(),
        public_blob: None,
        grant: None,
        seq: 1,
        note: "x".repeat(250),
    };
    let id1 = src.save(&rec1).unwrap();

    // Bob is denied writing to `main` (specific `main` rule overrides `*`).
    let src_clone = src.clone();
    let bob_push = run_wire_session(
        &server,
        &bob_id,
        WireFault::default(),
        WireFault::default(),
        move |stream| {
            let mut peer = Peer::<SimRecord>::from_stream(stream)?;
            peer.offer(id1, &src_clone)
        },
    );
    assert!(bob_push.is_err());
    assert!(hub.records().unwrap().is_empty());

    // Alice can push rec1 (within 512 session budget and 700 peer quota).
    let src_clone = src.clone();
    let alice_push1 = run_wire_session(
        &server,
        &alice_id,
        WireFault::default(),
        WireFault::default(),
        move |stream| {
            let mut peer = Peer::<SimRecord>::from_stream(stream)?;
            peer.offer(id1, &src_clone)
        },
    );
    assert!(alice_push1.unwrap().added);

    // Second large record from Alice across a NEW session exceeds persisted 700-byte peer quota!
    let rec2 = SimRecord {
        parents: vec![id1],
        seq: 2,
        note: "y".repeat(300),
        ..rec1
    };
    let id2 = src.save(&rec2).unwrap();
    let alice_push2 = run_wire_session(
        &server,
        &alice_id,
        WireFault::default(),
        WireFault::default(),
        move |stream| {
            let mut peer = Peer::<SimRecord>::from_stream(stream)?;
            peer.offer(id2, &src)
        },
    );
    assert!(alice_push2.is_err());
    assert_eq!(hub.records().unwrap().len(), 1);
}

#[test]
fn dst_journal_crash_at_every_point_and_recovery_idempotence() {
    use evidence_ledger::index::Index;
    use evidence_ledger::journal::Journal;

    // Test every crash phase for single-transaction redo journal (including final_entries):
    // 0: crash while staging (no manifest, no COMMITTED) -> rollback to old
    // 1: crash after manifest, before COMMITTED -> rollback to old
    // 2: crash right after COMMITTED (0 entries applied) -> roll forward to new
    // 3: crash after 1st entry applied -> roll forward to new
    // 4: crash after 2nd entry applied -> roll forward to new
    // 5: crash after deletion applied (before final_entries) -> roll forward to new
    // 6: crash after all entries + deletions + final_entries + index applied, before cleanup -> idempotent
    for crash_phase in 0..=6usize {
        let dir = tempfile::tempdir().unwrap();
        let journal = Journal::at(dir.path().join("meta"));
        let idx = Index::at(dir.path().join("meta/state.sqlite"));
        let f1 = dir.path().join("f1.txt");
        let f2 = dir.path().join("f2.txt");
        let del = dir.path().join("del.txt");
        let fin = dir.path().join("final.txt");
        std::fs::write(&f1, b"old1").unwrap();
        std::fs::write(&f2, b"old2").unwrap();
        std::fs::write(&del, b"old-del").unwrap();
        std::fs::write(&fin, b"old-final").unwrap();
        {
            let _lock = journal.lock().unwrap();
            // Exercise Transaction target-disjointness normalization: overwrite + delete + overwrite f1
            let mut init = journal.begin("init").unwrap();
            init.stage_bytes(&f1, b"superseded-1").unwrap();
            init.stage_delete(&f1);
            init.stage_bytes(&f1, b"old1").unwrap();
            init.stage_index(&idx, "ns", "k", Some(b"old-idx")).unwrap();
            init.commit().unwrap();
        }

        // Manually construct exact on-disk crash state corresponding to `crash_phase`.
        let tx_dir = dir.path().join("meta/journal/sim-tx");
        std::fs::create_dir_all(&tx_dir).unwrap();
        std::fs::write(tx_dir.join("0"), b"new1").unwrap();
        std::fs::write(tx_dir.join("1"), b"new2").unwrap();
        std::fs::write(tx_dir.join("final-0"), b"new-final").unwrap();
        std::fs::write(tx_dir.join("index-0"), b"new-idx").unwrap();

        let idx_key = idx.path().to_str().unwrap();
        let manifest_json = serde_json::json!({
            "indexes": {
                idx_key: [
                    { "table": "ns", "key": "k", "staged": "index-0" }
                ]
            },
            "entries": [
                ["0", f1],
                ["1", f2]
            ],
            "deletions": [del],
            "final_entries": [
                ["final-0", fin]
            ]
        });
        if crash_phase >= 1 {
            let mut mf = std::fs::File::create(tx_dir.join("manifest.json")).unwrap();
            mf.write_all(manifest_json.to_string().as_bytes()).unwrap();
        }
        if crash_phase >= 2 {
            std::fs::write(tx_dir.join("COMMITTED"), b"").unwrap();
        }
        if crash_phase >= 3 {
            std::fs::rename(tx_dir.join("0"), &f1).unwrap();
        }
        if crash_phase >= 4 {
            std::fs::rename(tx_dir.join("1"), &f2).unwrap();
        }
        if crash_phase >= 5 {
            std::fs::remove_file(&del).unwrap();
        }
        if crash_phase >= 6 {
            std::fs::rename(tx_dir.join("final-0"), &fin).unwrap();
        }

        let _lock = journal.lock().unwrap();
        let rolled = journal.recover().unwrap();
        // Second recovery must always be an idempotent no-op!
        assert_eq!(journal.recover().unwrap(), 0);
        assert_eq!(journal.pending(), 0);

        if crash_phase < 2 {
            assert_eq!(rolled, 0, "phase {crash_phase} must discard uncommitted tx");
            assert_eq!(std::fs::read(&f1).unwrap(), b"old1");
            assert_eq!(std::fs::read(&f2).unwrap(), b"old2");
            assert_eq!(std::fs::read(&del).unwrap(), b"old-del");
            assert_eq!(std::fs::read(&fin).unwrap(), b"old-final");
            assert_eq!(
                idx.get("ns", "k").unwrap().as_deref(),
                Some(b"old-idx".as_slice())
            );
        } else {
            assert_eq!(
                rolled, 1,
                "phase {crash_phase} must roll forward committed tx"
            );
            assert_eq!(std::fs::read(&f1).unwrap(), b"new1");
            assert_eq!(std::fs::read(&f2).unwrap(), b"new2");
            assert!(!del.exists());
            assert_eq!(std::fs::read(&fin).unwrap(), b"new-final");
            assert_eq!(
                idx.get("ns", "k").unwrap().as_deref(),
                Some(b"new-idx".as_slice())
            );
        }
    }
}

#[test]
fn dst_journal_operation_undo_crash_mid_rollback_and_wal_cleanup() {
    use evidence_ledger::index::Index;
    use evidence_ledger::journal::Journal;

    // 1. Multi-step operation fails -> rolls back existing files, existing SQLite row,
    //    AND removes newly created SQLite database together with its -wal/-shm sidecars.
    let dir = tempfile::tempdir().unwrap();
    let journal = Journal::at(dir.path().join("meta"));
    let existing_idx = Index::at(dir.path().join("meta/existing.sqlite"));
    let brand_new_idx = Index::at(dir.path().join("meta/fresh.sqlite"));
    let f1 = dir.path().join("a.txt");
    let f2 = dir.path().join("nested/b.txt");
    std::fs::write(&f1, b"orig-a").unwrap();
    {
        let _lock = journal.lock().unwrap();
        let mut init = journal.begin("init").unwrap();
        init.stage_index(&existing_idx, "ns", "k", Some(b"orig-row"))
            .unwrap();
        init.commit().unwrap();
    }

    {
        let _lock = journal.lock().unwrap();
        let res: evidence_ledger::Result<()> = journal.operation(|| {
            let mut tx1 = journal.begin("step1")?;
            tx1.stage_bytes(&f1, b"step1-a")?;
            tx1.stage_index(&existing_idx, "ns", "k", Some(b"step1-row"))?;
            tx1.commit()?;

            let mut tx2 = journal.begin("step2")?;
            tx2.stage_bytes(&f2, b"step2-b")?;
            tx2.stage_index(&brand_new_idx, "ns", "k", Some(b"fresh-row"))?;
            tx2.commit()?;

            // Simulate a WAL/SHM sidecar lingering next to the freshly created DB before abort.
            let wal = dir.path().join("meta/fresh.sqlite-wal");
            let shm = dir.path().join("meta/fresh.sqlite-shm");
            std::fs::write(&wal, b"wal-bytes").unwrap();
            std::fs::write(&shm, b"shm-bytes").unwrap();

            Err(evidence_ledger::Error::Invalid("abort operation".into()))
        });
        assert!(res.is_err());
        // Recovery must be idempotent.
        assert_eq!(journal.recover().unwrap(), 0);
    }

    assert_eq!(std::fs::read(&f1).unwrap(), b"orig-a");
    assert!(!f2.exists());
    assert!(!dir.path().join("nested").exists());
    assert_eq!(
        existing_idx.get("ns", "k").unwrap().as_deref(),
        Some(b"orig-row".as_slice())
    );
    assert!(!brand_new_idx.path().exists());
    assert!(!dir.path().join("meta/fresh.sqlite-wal").exists());
    assert!(!dir.path().join("meta/fresh.sqlite-shm").exists());

    // 2. Crash mid-rollback: step 1 was rolled back and retired to `00000000000000000001.done`,
    //    while step 0 (`00000000000000000000`) is still pending when the process crashes.
    let crash_dir = tempfile::tempdir().unwrap();
    let cjournal = Journal::at(crash_dir.path().join("meta"));
    let target = crash_dir.path().join("target.txt");
    let extra = crash_dir.path().join("extra.txt");
    std::fs::write(&target, b"provisional-1").unwrap();
    let op_dir = crash_dir.path().join("meta/journal/operation");
    let undo0 = op_dir.join("00000000000000000000");
    let undo1_done = op_dir.join("00000000000000000001.done");
    std::fs::create_dir_all(&undo0).unwrap();
    std::fs::create_dir_all(&undo1_done).unwrap();
    std::fs::write(undo0.join("file-0"), b"initial-0").unwrap();
    let m0 = serde_json::json!({
        "entries": [["file-0", target]],
        "deletions": [extra]
    });
    std::fs::write(undo0.join("manifest.json"), m0.to_string()).unwrap();
    // Put a decoy entry inside `.done` to prove recovery skips retired inverses!
    std::fs::write(undo1_done.join("file-0"), b"WRONG-RETIRED").unwrap();
    let m1 = serde_json::json!({
        "entries": [["file-0", target]]
    });
    std::fs::write(undo1_done.join("manifest.json"), m1.to_string()).unwrap();

    {
        let _lock = cjournal.lock().unwrap();
        assert_eq!(cjournal.recover().unwrap(), 0);
        assert_eq!(cjournal.recover().unwrap(), 0);
    }
    assert_eq!(std::fs::read(&target).unwrap(), b"initial-0");
    assert!(!op_dir.exists());
}

fn write_wire_json(stream: &mut DuplexStream, value: &serde_json::Value) {
    let bytes = serde_json::to_vec(value).unwrap();
    let len = u32::try_from(bytes.len()).unwrap();
    let _ = stream.write_all(&len.to_be_bytes());
    let _ = stream.write_all(&bytes);
}

fn read_wire_frame(stream: &mut DuplexStream) -> Option<Vec<u8>> {
    let mut len = [0u8; 4];
    stream.read_exact(&mut len).ok()?;
    let size = u32::from_be_bytes(len) as usize;
    let mut buf = vec![0u8; size];
    stream.read_exact(&mut buf).ok()?;
    Some(buf)
}

#[test]
fn dst_adversarial_server_range_and_record_attacks() {
    use evidence_ledger::transport::range_fingerprint;

    // Attack A: Adversarial server claims count = usize::MAX / 2 at root to defeat step budget.
    {
        let (client_stream, mut server_stream) = DuplexStream::pair();
        std::thread::scope(|scope| {
            let srv = scope.spawn(move || {
                write_wire_json(&mut server_stream, &serde_json::json!("Ready"));
                let _ = read_wire_frame(&mut server_stream); // Scope
                write_wire_json(&mut server_stream, &serde_json::json!("Ready"));
                let _ = read_wire_frame(&mut server_stream); // Range("")
                write_wire_json(
                    &mut server_stream,
                    &serde_json::json!({
                        "Range": {
                            "count": usize::MAX / 2,
                            "fingerprint": ObjectId::of(b"evil-root"),
                            "ids": null
                        }
                    }),
                );
            });
            let mut peer = Peer::<SimRecord>::from_stream(client_stream).unwrap();
            assert!(peer.fetch(MAIN, None, &History::new()).is_err());
            srv.join().unwrap();
        });
    }

    // Attack B: Adversarial server splits root (count=65) then returns count=0 for all 16 children
    // (violating parent-child cardinality conservation).
    {
        let (client_stream, mut server_stream) = DuplexStream::pair();
        std::thread::scope(|scope| {
            let srv = scope.spawn(move || {
                write_wire_json(&mut server_stream, &serde_json::json!("Ready"));
                let _ = read_wire_frame(&mut server_stream); // Scope
                write_wire_json(&mut server_stream, &serde_json::json!("Ready"));
                let _ = read_wire_frame(&mut server_stream); // Range("")
                write_wire_json(
                    &mut server_stream,
                    &serde_json::json!({
                        "Range": {
                            "count": 65,
                            "fingerprint": ObjectId::of(b"evil-65"),
                            "ids": null
                        }
                    }),
                );
                for _ in 0..16 {
                    if read_wire_frame(&mut server_stream).is_none() {
                        break;
                    }
                    write_wire_json(
                        &mut server_stream,
                        &serde_json::json!({
                            "Range": {
                                "count": 0,
                                "fingerprint": range_fingerprint(&[]),
                                "ids": []
                            }
                        }),
                    );
                }
            });
            let mut peer = Peer::<SimRecord>::from_stream(client_stream).unwrap();
            assert!(peer.fetch(MAIN, None, &History::new()).is_err());
            srv.join().unwrap();
        });
    }

    // Attack C: Adversarial server returns valid leaf whose record has a missing parent.
    {
        let orphan = SimRecord {
            id: "doc_a".into(),
            path: "docs/doc_a.txt".into(),
            branch: MAIN.into(),
            line: MAIN.into(),
            parents: vec![ObjectId::of(b"nonexistent-parent")],
            ancestor: None,
            dependencies: BTreeSet::new(),
            public_blob: None,
            grant: None,
            seq: 1,
            note: "orphan".into(),
        };
        let orphan_bytes = encode_record(&orphan).unwrap();
        let orphan_id = ObjectId::of(&orphan_bytes);
        let (client_stream, mut server_stream) = DuplexStream::pair();
        std::thread::scope(|scope| {
            let srv = scope.spawn(move || {
                write_wire_json(&mut server_stream, &serde_json::json!("Ready"));
                let _ = read_wire_frame(&mut server_stream); // Scope
                write_wire_json(&mut server_stream, &serde_json::json!("Ready"));
                let _ = read_wire_frame(&mut server_stream); // Range("")
                write_wire_json(
                    &mut server_stream,
                    &serde_json::json!({
                        "Range": {
                            "count": 1,
                            "fingerprint": range_fingerprint(&[orphan_id]),
                            "ids": [orphan_id]
                        }
                    }),
                );
                let _ = read_wire_frame(&mut server_stream); // Record(orphan_id)
                write_wire_json(&mut server_stream, &serde_json::json!("Found"));
                let len = u32::try_from(orphan_bytes.len()).unwrap();
                let _ = server_stream.write_all(&len.to_be_bytes());
                let _ = server_stream.write_all(&orphan_bytes);
            });
            let mut peer = Peer::<SimRecord>::from_stream(client_stream).unwrap();
            assert!(peer.fetch(MAIN, None, &History::new()).is_err());
            srv.join().unwrap();
        });
    }

    // Attack D: Adversarial server returns a poisoned BranchManifest (unclosed/mismatched seed)
    // on a full-branch `fetch("evil_br", None, ...)` -> client MUST reject!
    {
        let mut rng = SeededEntropy::new(999);
        let poisoned = BranchManifest::new_with(
            "evil_br",
            BTreeMap::from([("doc_b".into(), ObjectId::of(b"missing-seed-rec"))]),
            &mut rng,
        )
        .unwrap();
        let (client_stream, mut server_stream) = DuplexStream::pair();
        std::thread::scope(|scope| {
            let srv = scope.spawn(move || {
                write_wire_json(&mut server_stream, &serde_json::json!("Ready"));
                let _ = read_wire_frame(&mut server_stream); // Scope("evil_br")
                write_wire_json(&mut server_stream, &serde_json::json!("Ready"));
                let _ = read_wire_frame(&mut server_stream); // Range("")
                write_wire_json(
                    &mut server_stream,
                    &serde_json::json!({
                        "Range": {
                            "count": 0,
                            "fingerprint": range_fingerprint(&[]),
                            "ids": []
                        }
                    }),
                );
                let _ = read_wire_frame(&mut server_stream); // Branches("evil_br")
                write_wire_json(
                    &mut server_stream,
                    &serde_json::json!({ "Branches": [poisoned] }),
                );
            });
            let mut peer = Peer::<SimRecord>::from_stream(client_stream).unwrap();
            assert!(peer.fetch("evil_br", None, &History::new()).is_err());
            srv.join().unwrap();
        });
    }
}

#[test]
fn dst_fs_ledger_journal_crash_and_catalog_rebuild() {
    use evidence_ledger::journal::Journal;

    let dir = tempfile::tempdir().unwrap();
    let ledger_root = dir.path().join("distributed");
    let ledger = Ledger::<SimRecord>::at(&ledger_root);
    let journal = Journal::at(dir.path());
    ledger.initialize().unwrap();

    let rec1 = SimRecord {
        id: "doc_a".into(),
        path: "docs/doc_a.txt".into(),
        branch: MAIN.into(),
        line: MAIN.into(),
        parents: Vec::new(),
        ancestor: None,
        dependencies: BTreeSet::new(),
        public_blob: None,
        grant: None,
        seq: 1,
        note: "v1".into(),
    };

    // 1. Author rec1 via real filesystem Journal::begin + Ledger::stage_authored + commit.
    let id1 = {
        let _lock = journal.lock().unwrap();
        let mut hist = ledger.records().unwrap();
        let mut tx = journal.begin("author-v1").unwrap();
        let id = ledger.stage_authored(&hist, &rec1, &mut tx).unwrap();
        tx.commit().unwrap();
        hist.remember(id, rec1.clone());
        id
    };

    // 2. Simulate a pre-commit crash (uncommitted staged rec2 abandoned before COMMITTED).
    let rec2 = SimRecord {
        parents: vec![id1],
        seq: 2,
        note: "v2".into(),
        ..rec1
    };
    {
        let _lock = journal.lock().unwrap();
        let hist = ledger.records().unwrap();
        let mut tx = journal.begin("crashed-v2").unwrap();
        let _ = ledger.stage_authored(&hist, &rec2, &mut tx).unwrap();
        // Drop tx WITHOUT commit -> simulates process crash before COMMITTED!
        drop(tx);
        assert_eq!(journal.recover().unwrap(), 0);
    }
    assert_eq!(ledger.records().unwrap().len(), 1);
    assert_eq!(ledger.indexed_count().unwrap(), 1);

    // 3. Commit rec2 cleanly, then DELETE catalog.sqlite (+ WAL/SHM) to simulate fresh Git clone.
    let id2 = {
        let _lock = journal.lock().unwrap();
        let hist = ledger.records().unwrap();
        let mut tx = journal.begin("author-v2").unwrap();
        let id = ledger.stage_authored(&hist, &rec2, &mut tx).unwrap();
        tx.commit().unwrap();
        id
    };
    let expected_inv = ledger.inventory_id().unwrap();
    let expected_frontier_keys: Vec<_> = ledger.frontier(MAIN).unwrap().keys().copied().collect();

    let local_dir = ledger_root.join("local");
    for file in ["catalog.sqlite", "catalog.sqlite-wal", "catalog.sqlite-shm"] {
        let _ = std::fs::remove_file(local_dir.join(file));
    }

    // Even without catalog.sqlite, indexed_count, frontier, records, verify_records, and inventory_id
    // MUST remain 100% consistent!
    assert_eq!(ledger.indexed_count().unwrap(), 2);
    assert_eq!(ledger.inventory_id().unwrap(), expected_inv);
    assert_eq!(
        ledger
            .frontier(MAIN)
            .unwrap()
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        expected_frontier_keys
    );
    let verified = ledger.verify_records().unwrap();
    assert_eq!(verified.len(), 2);
    assert_eq!(verified.heads(MAIN, |_| true)["doc_a"], vec![id2]);

    // 4. Write a 3rd record on a new stream AFTER catalog.sqlite was deleted (entering partial
    //    projection state: catalog has 1 row, FactStorage has 3 files). indexed_count and frontier
    //    MUST NOT lose doc_a!
    let rec3 = SimRecord {
        id: "doc_b".into(),
        path: "docs/doc_b.txt".into(),
        branch: MAIN.into(),
        line: MAIN.into(),
        parents: Vec::new(),
        ancestor: None,
        dependencies: BTreeSet::new(),
        public_blob: None,
        grant: None,
        seq: 3,
        note: "v3-after-del".into(),
    };
    let id3 = ledger.save(&rec3).unwrap();
    assert_eq!(ledger.indexed_count().unwrap(), 3);
    let frontier_after = ledger.frontier(MAIN).unwrap();
    assert!(frontier_after.contains_key(&id2));
    assert!(frontier_after.contains_key(&id3));
}

#[test]
fn dst_concurrent_offer_staging_author_and_gc() {
    use evidence_ledger::journal::Journal;

    let dir = tempfile::tempdir().unwrap();
    let hub = Ledger::<SimRecord>::at(dir.path().join("distributed"));
    let journal = Journal::at(dir.path().join("distributed").join("local"));
    hub.initialize().unwrap();

    // Pre-populate a source ledger with 12 records + public blobs to stream over a slow chunked wire.
    let src = Ledger::<SimRecord>::in_memory();
    let mut parent = None;
    for i in 0..12u64 {
        let blob = src
            .object_store()
            .put(
                Visibility::Public,
                format!("concurrent-blob-{i}").as_bytes(),
            )
            .unwrap();
        let rec = SimRecord {
            id: "remote_stream".into(),
            path: "docs/remote.txt".into(),
            branch: MAIN.into(),
            line: MAIN.into(),
            parents: parent.into_iter().collect(),
            ancestor: None,
            dependencies: BTreeSet::new(),
            public_blob: Some(blob),
            grant: None,
            seq: i,
            note: format!("r{i}"),
        };
        parent = Some(src.save(&rec).unwrap());
    }

    let server = Arc::new(PeerServer::new(hub.clone(), permissive_policy()));

    std::thread::scope(|scope| {
        // Thread 1+2: Client pushing all 12 records + blobs over slow chunked wire sessions
        // (reconnecting cleanly if PeerServer's commit contends with local writer/GC lock).
        let srv_ref = Arc::clone(&server);
        let src_clone = src.clone();
        let t_wire = scope.spawn(move || {
            let hist = src_clone.records().unwrap();
            let ids = hist.parent_first();
            let mut idx = 0usize;
            while idx < ids.len() {
                let remaining = ids[idx..].to_vec();
                let src_step = src_clone.clone();
                let progressed = run_wire_session(
                    &srv_ref,
                    &PeerIdentity::loopback(),
                    WireFault {
                        max_read_chunk: Some(13),
                        ..WireFault::default()
                    },
                    WireFault {
                        max_read_chunk: Some(13),
                        ..WireFault::default()
                    },
                    move |stream| {
                        let mut peer = Peer::<SimRecord>::from_stream(stream).unwrap();
                        let mut done = 0usize;
                        for id in remaining {
                            match peer.offer(id, &src_step) {
                                Ok(res) => {
                                    assert!(res.complete);
                                    done += 1;
                                }
                                Err(err)
                                    if err.to_string().contains("another writer holds")
                                        || err.to_string().contains("locked") =>
                                {
                                    break;
                                }
                                Err(err) => panic!("unexpected wire offer error: {err}"),
                            }
                        }
                        done
                    },
                );
                idx += progressed;
                if progressed == 0 {
                    std::thread::yield_now();
                }
            }
        });

        // Thread 3: Concurrent local writer authoring records + blobs atomically via WriteLock + overlay.
        let hub_writer = hub.clone();
        let j_writer = journal.clone();
        let t_writer = scope.spawn(move || {
            let mut local_parent = None;
            for i in 0..8u64 {
                loop {
                    match j_writer.lock() {
                        Ok(_lock) => {
                            let hist = hub_writer.records().unwrap();
                            let mut tx = j_writer.begin("local-author").unwrap();
                            let staged_objs = tx.objects(&hub_writer.object_store()).unwrap();
                            let blob = staged_objs
                                .put(Visibility::Public, format!("local-blob-{i}").as_bytes())
                                .unwrap();
                            let rec = SimRecord {
                                id: "local_stream".into(),
                                path: "docs/local.txt".into(),
                                branch: MAIN.into(),
                                line: MAIN.into(),
                                parents: local_parent.into_iter().collect(),
                                ancestor: None,
                                dependencies: BTreeSet::new(),
                                public_blob: Some(blob),
                                grant: None,
                                seq: i,
                                note: format!("l{i}"),
                            };
                            let id = hub_writer.stage_authored(&hist, &rec, &mut tx).unwrap();
                            tx.commit().unwrap();
                            local_parent = Some(id);
                            break;
                        }
                        Err(evidence_ledger::Error::Locked(_)) => std::thread::yield_now(),
                        Err(err) => panic!("unexpected writer lock error: {err}"),
                    }
                }
                let _ = hub_writer.records().unwrap();
            }
        });

        // Thread 4: Concurrent GC acquiring the exclusive writer lock (documented GC lock contract).
        let hub_gc = hub.clone();
        let j_gc = journal.clone();
        let t_gc = scope.spawn(move || {
            for _ in 0..4 {
                loop {
                    match j_gc.lock() {
                        Ok(_lock) => {
                            let hist = hub_gc.verify_records().unwrap();
                            let roots: Vec<ObjectRoot> =
                                hist.values().flat_map(Record::objects).collect();
                            let _ = hub_gc.object_store().gc(roots).unwrap();
                            break;
                        }
                        Err(evidence_ledger::Error::Locked(_)) => std::thread::yield_now(),
                        Err(err) => panic!("unexpected GC lock error: {err}"),
                    }
                }
            }
        });

        t_wire.join().unwrap();
        t_writer.join().unwrap();
        t_gc.join().unwrap();
    });

    let final_hist = hub.verify_records().unwrap();
    assert_eq!(final_hist.len(), 20); // 12 remote + 8 local
    let report = hub
        .object_store()
        .verify_roots(final_hist.values().flat_map(Record::objects))
        .unwrap();
    assert!(report.missing.is_empty() && report.corrupt.is_empty());
}

#[test]
fn dst_journal_hierarchical_disjoint_and_real_crash_paths() {
    use evidence_ledger::journal::Journal;

    // 1. Hierarchical DisjointKeys: Transaction::commit MUST reject ancestor/descendant overlaps
    //    and normalized-path duplicates across entries, deletions, and final_entries.
    let dir = tempfile::tempdir().unwrap();
    let journal = Journal::at(dir.path().join("meta"));
    let parent_dir = dir.path().join("tree");
    let child_file = parent_dir.join("leaf.txt");
    {
        let _lock = journal.lock().unwrap();
        let mut tx = journal.begin("overlap-del-child").unwrap();
        tx.stage_delete(&parent_dir);
        tx.stage_bytes(&child_file, b"child").unwrap();
        assert!(tx.commit().is_err());

        let mut tx = journal.begin("overlap-dir-child").unwrap();
        let src_dir = dir.path().join("src_tree");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::write(src_dir.join("a.txt"), b"a").unwrap();
        tx.stage_path(&parent_dir, &src_dir).unwrap();
        tx.stage_bytes(&child_file, b"child").unwrap();
        assert!(tx.commit().is_err());

        let mut tx = journal.begin("overlap-dotdot").unwrap();
        tx.stage_bytes(&parent_dir.join("./leaf.txt"), b"one")
            .unwrap();
        tx.stage_bytes(&parent_dir.join("sub/../leaf.txt"), b"two")
            .unwrap();
        assert!(tx.commit().is_err());
    }

    // 2. Real `.previous` directory-swap crash recovery:
    //    Commit a directory replacement, interrupt after moving old `target -> .previous`
    //    (leaving `staged` unmoved and `committed` present), and verify `Journal::recover()`
    //    completes the swap idempotently!
    let swap_dir = tempfile::tempdir().unwrap();
    let sjournal = Journal::at(swap_dir.path().join("meta"));
    let target_tree = swap_dir.path().join("worktree");
    std::fs::create_dir_all(&target_tree).unwrap();
    std::fs::write(target_tree.join("old.txt"), b"old-v1").unwrap();
    {
        let _lock = sjournal.lock().unwrap();
        let mut tx = sjournal.begin("dir-swap").unwrap();
        let new_src = swap_dir.path().join("new_tree_src");
        std::fs::create_dir_all(&new_src).unwrap();
        std::fs::write(new_src.join("new.txt"), b"new-v2").unwrap();
        tx.stage_path(&target_tree, &new_src).unwrap();
        // Locate the real transaction directory produced by `journal.begin("dir-swap")`.
        let journal_root = swap_dir.path().join("meta/journal");
        let tx_dir = std::fs::read_dir(&journal_root)
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.path())
            .find(|p| p.is_dir() && p.join("entry-0").exists())
            .unwrap();
        let manifest = serde_json::json!({
            "indexes": {},
            "entries": [["entry-0", target_tree]],
            "deletions": [],
            "final_entries": []
        });
        std::fs::write(tx_dir.join("manifest.json"), manifest.to_string()).unwrap();
        std::fs::write(tx_dir.join("COMMITTED"), b"").unwrap();
        // Simulate crash mid-`place()`: old `target_tree` was moved to `.previous` before staged moved in.
        std::fs::rename(&target_tree, tx_dir.join("entry-0.previous")).unwrap();
        std::mem::forget(tx);

        assert!(!target_tree.exists());
        assert_eq!(sjournal.pending(), 1);
        assert_eq!(sjournal.recover().unwrap(), 1);
        assert_eq!(sjournal.pending(), 0);
        assert_eq!(sjournal.recover().unwrap(), 0);
    }
    assert!(!target_tree.join("old.txt").exists());
    assert_eq!(
        std::fs::read(target_tree.join("new.txt")).unwrap(),
        b"new-v2"
    );

    // 3. Real intra-entry Undo crash recovery (mirrors Journal.lean `undo_intra_entry_crash_idempotent`):
    //    Build a real 2-file `Journal::operation` provisional undo entry via `operation()`,
    //    snapshot the real `journal/operation/` directory before rollback finishes, simulate a
    //    crash midway through applying the single undo entry (file 0 already restored & consumed,
    //    file 1 still in undo dir, NOT renamed to `.done`), and verify repeated `recover()` restores
    //    BOTH files cleanly!
    let undo_dir = tempfile::tempdir().unwrap();
    let ujournal = Journal::at(undo_dir.path().join("meta"));
    let fa = undo_dir.path().join("a.txt");
    let fb = undo_dir.path().join("b.txt");
    std::fs::write(&fa, b"orig-A").unwrap();
    std::fs::write(&fb, b"orig-B").unwrap();
    let captured_op = undo_dir.path().join("captured_op");
    {
        let _lock = ujournal.lock().unwrap();
        let op_path = undo_dir.path().join("meta/journal/operation");
        let res: evidence_ledger::Result<()> = ujournal.operation(|| {
            let mut tx = ujournal.begin("two-files")?;
            tx.stage_bytes(&fa, b"prov-A")?;
            tx.stage_bytes(&fb, b"prov-B")?;
            tx.commit()?;
            // Copy the real provisional undo directory produced by `operation::provisional()`!
            copy_dir_recursive(&op_path, &captured_op);
            Err(evidence_ledger::Error::Invalid("abort".into()))
        });
        assert!(res.is_err());
    }
    assert_eq!(std::fs::read(&fa).unwrap(), b"orig-A");
    assert_eq!(std::fs::read(&fb).unwrap(), b"orig-B");

    // Re-stage the post-provisional disk state + real captured undo entry, then simulate a crash
    // right after file 0 of undo entry 0 was moved into place (destructive rename!) and before
    // file 1 or the `.done` marker was written.
    std::fs::write(&fa, b"orig-A").unwrap(); // already restored before crash
    std::fs::write(&fb, b"prov-B").unwrap(); // NOT yet restored before crash
    let live_op = undo_dir.path().join("meta/journal/operation");
    copy_dir_recursive(&captured_op, &live_op);
    let undo0 = live_op.join("00000000000000000000");
    let manifest_text = std::fs::read_to_string(undo0.join("manifest.json")).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&manifest_text).unwrap();
    let first_staged_name = parsed["entries"][0][0].as_str().unwrap().to_owned();
    let first_target = std::path::PathBuf::from(parsed["entries"][0][1].as_str().unwrap());
    // Ensure whichever file is entries[0] is already restored and its staged copy consumed,
    // while entries[1] still holds provisional bytes on disk!
    if first_target == fa {
        std::fs::write(&fa, b"orig-A").unwrap();
        std::fs::write(&fb, b"prov-B").unwrap();
    } else {
        std::fs::write(&fb, b"orig-B").unwrap();
        std::fs::write(&fa, b"prov-A").unwrap();
    }
    std::fs::remove_file(undo0.join(&first_staged_name)).unwrap();

    {
        let _lock = ujournal.lock().unwrap();
        assert_eq!(ujournal.recover().unwrap(), 0);
        assert_eq!(ujournal.recover().unwrap(), 0);
    }
    assert_eq!(std::fs::read(&fa).unwrap(), b"orig-A");
    assert_eq!(std::fs::read(&fb).unwrap(), b"orig-B");
    assert!(!live_op.exists());
}

fn copy_dir_recursive(src: &std::path::Path, dst: &std::path::Path) {
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let ty = entry.file_type().unwrap();
        let target = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}
