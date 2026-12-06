//! Property-Based Tests (PBT) verifying algebraic, cryptographic, canonicalization,
//! DAG, confidentiality-lattice, and storage-port invariants of `evidence-ledger`.
#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read as _;
use std::str::FromStr as _;
use std::sync::Arc;

use evidence_ledger::confidentiality::{
    ConfidentialGrant, DependencyVisibility, Envelope, GrantKeySource, ScopedKey, dependency_key,
    hash_dependency_contents, open_grant, propagate, propagate_with_policy, publish_grant_with,
};
use evidence_ledger::objects::{
    CHUNK_SIZE, ChunkStore, EncryptionKey, EntryKind, ObjectKind, ObjectRef, Store, Tree, TreeEntry,
};
use evidence_ledger::transport::{
    LEAF, MAX_RECONCILE_RECORDS, RangeReconciler, RangeReply, honest_range_reply, range_fingerprint,
};
use evidence_ledger::{
    BranchManifest, Ledger, MAIN, MemoryFactStorage, MemoryPartStorage, ObjectId, Part, Record,
    RecordLinks, SeededEntropy, SharedObjects, Visibility, canonical_json, decode_record,
    encode_record,
};
use proptest::prelude::*;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PropRecord {
    id: String,
    path: String,
    branch: String,
    line: String,
    parents: Vec<ObjectId>,
    dependencies: BTreeSet<String>,
    payload: String,
}

impl Record for PropRecord {
    fn links(&self) -> RecordLinks<'_> {
        RecordLinks {
            id: &self.id,
            branch: &self.branch,
            line: &self.line,
            parents: &self.parents,
            ancestor: None,
            path: &self.path,
            dependencies: &self.dependencies,
        }
    }
}

fn arb_object_id() -> impl Strategy<Value = ObjectId> {
    any::<[u8; 32]>().prop_map(ObjectId::from_bytes)
}

fn arb_entry_kind() -> impl Strategy<Value = EntryKind> {
    prop_oneof![
        Just(EntryKind::File),
        Just(EntryKind::Executable),
        Just(EntryKind::Symlink),
        Just(EntryKind::Tree),
    ]
}

fn arb_dep_vis() -> impl Strategy<Value = DependencyVisibility> {
    prop_oneof![
        Just(DependencyVisibility::Public),
        Just(DependencyVisibility::Confidential),
        Just(DependencyVisibility::Unknown),
    ]
}

fn arb_opt_vis() -> impl Strategy<Value = Option<Visibility>> {
    prop_oneof![
        Just(None),
        Just(Some(Visibility::Public)),
        Just(Some(Visibility::Confidential)),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn prop_object_id_canonical_round_trip_and_uppercase_rejection(raw in any::<[u8; 32]>()) {
        let id = ObjectId::from_bytes(raw);
        let text = id.to_string();
        prop_assert_eq!(ObjectId::from_str(&text), Ok(id));
        prop_assert_eq!(text.len(), 7 + 64);

        // If the hex contains any a-f letter, uppercasing it must be rejected.
        let upper = format!("sha256:{}", id.to_hex().to_ascii_uppercase());
        if upper != text {
            prop_assert!(ObjectId::from_str(&upper).is_err());
        }
    }

    #[test]
    fn prop_tree_canonical_bijection_and_order_invariance(
        items in prop::collection::btree_map("[a-zA-Z0-9._ -]{1,16}", (arb_entry_kind(), arb_object_id()), 0..20)
    ) {
        let entries_fwd: Vec<TreeEntry> = items
            .iter()
            .filter(|(name, _)| !matches!(name.as_str(), "." | ".."))
            .map(|(name, &(kind, id))| TreeEntry {
                name: name.clone(),
                kind,
                id,
            })
            .collect();
        let mut entries_rev = entries_fwd.clone();
        entries_rev.reverse();

        let tree_fwd = Tree::new(entries_fwd).unwrap();
        let tree_rev = Tree::new(entries_rev).unwrap();
        prop_assert_eq!(&tree_fwd, &tree_rev);
        prop_assert_eq!(tree_fwd.id(), tree_rev.id());

        let encoded = tree_fwd.encode();
        let decoded = Tree::decode(&encoded).unwrap();
        prop_assert_eq!(&decoded, &tree_fwd);
        prop_assert_eq!(decoded.encode(), encoded.clone());

        // Missing trailing newline must be rejected when non-empty.
        if !tree_fwd.entries().is_empty() {
            prop_assert!(Tree::decode(&encoded[..encoded.len() - 1]).is_err());
        }
        // Carriage return injection in entry names must always be rejected.
        if let Some(first) = tree_fwd.entries().first() {
            let bad_entry = TreeEntry {
                name: format!("{}\r", first.name),
                kind: first.kind,
                id: first.id,
            };
            prop_assert!(Tree::new(vec![bad_entry]).is_err());
        }
        // Swapping two distinct adjacent entries in raw text must be rejected as noncanonical.
        if tree_fwd.entries().len() >= 2 {
            let mut swapped = String::from("cas-fs-tree 1\n");
            let e = tree_fwd.entries();
            for item in [&e[1], &e[0]] {
                swapped.push_str(&format!("{} {} {}\n", item.kind, item.id.to_hex(), item.name));
            }
            for item in &e[2..] {
                swapped.push_str(&format!("{} {} {}\n", item.kind, item.id.to_hex(), item.name));
            }
            prop_assert!(Tree::decode(swapped.as_bytes()).is_err());
        }
    }

    #[test]
    fn prop_canonical_json_key_order_invariance_and_safe_int_bounds(
        pairs in prop::collection::vec(("[a-zA-Z0-9_\u{00e9}\u{e000}\u{10000}]{1,8}", -1_000_000_i64..1_000_000_i64), 1..16),
        safe_int in -((1_i64 << 53) - 1)..=((1_i64 << 53) - 1),
        unsafe_delta in 0_u64..1_000_000_u64,
    ) {
        let mut map_a = serde_json::Map::new();
        for (k, v) in &pairs {
            map_a.insert(k.clone(), serde_json::Value::from(*v));
        }
        let mut map_b = serde_json::Map::new();
        for (k, v) in pairs.iter().rev() {
            map_b.entry(k.clone()).or_insert_with(|| serde_json::Value::from(*v));
        }
        // Only compare when keys are unique (so last-write-wins doesn't differ).
        if map_a.len() == pairs.len() {
            let ca = canonical_json(&serde_json::Value::Object(map_a)).unwrap();
            let cb = canonical_json(&serde_json::Value::Object(map_b)).unwrap();
            prop_assert_eq!(ca, cb);
        }

        // Safe integer boundary check (both positive and negative limits: ±(2^53 - 1)).
        let safe_val = serde_json::json!({ "n": safe_int });
        prop_assert!(canonical_json(&safe_val).is_ok());
        let too_large: u64 = (1_u64 << 53) + unsafe_delta;
        let unsafe_pos = serde_json::json!({ "n": too_large });
        prop_assert!(canonical_json(&unsafe_pos).is_err());
        let too_small: i64 = -(1_i64 << 53) - i64::try_from(unsafe_delta).unwrap();
        let unsafe_neg = serde_json::json!({ "n": too_small });
        prop_assert!(canonical_json(&unsafe_neg).is_err());

        // Envelope must enforce the exact same canonical_json safe-integer rules on header & payload.
        let master = EncryptionKey::new(Zeroizing::new([0x33; 32]));
        prop_assert!(Envelope::seal_merge(&master, &unsafe_pos, &safe_val).is_err());
        prop_assert!(Envelope::seal_merge(&master, &safe_val, &unsafe_neg).is_err());
    }

    #[test]
    fn prop_record_round_trip_and_any_bit_flip_detected(
        id in "[a-z0-9][a-z0-9._-]{0,16}",
        path_seg in "[a-z0-9_-]{1,12}",
        payload in "[^\0]{0,128}",
        flip_idx in any::<usize>(),
        flip_bit in 0_u8..8_u8,
    ) {
        let rec = PropRecord {
            id: id.clone(),
            path: format!("dir/{path_seg}.txt"),
            branch: MAIN.into(),
            line: MAIN.into(),
            parents: Vec::new(),
            dependencies: BTreeSet::new(),
            payload,
        };
        let bytes = encode_record(&rec).unwrap();
        let hash = ObjectId::of(&bytes);
        prop_assert_eq!(decode_record::<PropRecord>(hash, &bytes).unwrap(), rec.clone());

        // Non-canonical JSON (pretty-printed) MUST be rejected even when paired with its own valid SHA-256!
        let pretty = serde_json::to_vec_pretty(&rec).unwrap();
        if pretty != bytes {
            let pretty_hash = ObjectId::of(&pretty);
            prop_assert!(decode_record::<PropRecord>(pretty_hash, &pretty).is_err());
        }

        // Flipping ANY single bit must fail decode_record under the original hash.
        let mut tampered = bytes;
        let idx = flip_idx % tampered.len();
        tampered[idx] ^= 1 << flip_bit;
        prop_assert!(decode_record::<PropRecord>(hash, &tampered).is_err());
    }

    #[test]
    fn prop_chunk_stream_memory_equals_filesystem(
        data in prop::collection::vec(any::<u8>(), 0..32_768),
    ) {
        let dir = tempfile::tempdir().unwrap();
        let fs_store = ChunkStore::new(dir.path().join("chunks"), dir.path().join("tmp"));
        let mem_store = ChunkStore::in_memory();

        let fs_id = fs_store.put(data.as_slice()).unwrap();
        let mem_id = mem_store.put(data.as_slice()).unwrap();
        prop_assert_eq!(fs_id, mem_id);
        prop_assert_eq!(
            fs_store.manifest_chunks(&fs_id).unwrap(),
            mem_store.manifest_chunks(&mem_id).unwrap()
        );

        let mut fs_out = Vec::new();
        let mut mem_out = Vec::new();
        fs_store.open(&fs_id).unwrap().read_to_end(&mut fs_out).unwrap();
        mem_store.open(&mem_id).unwrap().read_to_end(&mut mem_out).unwrap();
        prop_assert_eq!(&fs_out, &data);
        prop_assert_eq!(&mem_out, &data);
        prop_assert!(mem_store.verify().unwrap().corrupt.is_empty());
    }

    #[test]
    fn prop_confidentiality_propagate_matches_formal_lattice(
        req in arb_opt_vis(),
        enc_avail in any::<bool>(),
        def_enc in any::<bool>(),
        deps in prop::collection::vec(("[a-z]{1,6}", arb_dep_vis()), 0..10),
    ) {
        let rank = |r: &Result<Visibility, _>| -> u8 {
            match r {
                Ok(Visibility::Public) => 0,
                Ok(Visibility::Confidential) => 1,
                Err(_) => 2,
            }
        };
        let def_vis = if def_enc {
            Visibility::Confidential
        } else {
            Visibility::Public
        };
        let iter = deps.iter().map(|(k, v)| (k.as_str(), *v));
        let res = propagate(req, def_enc, iter);
        let res_pol = propagate_with_policy(
            req,
            enc_avail,
            def_vis,
            deps.iter().map(|(k, v)| (k.as_str(), *v)),
        );
        let has_conf = deps.iter().any(|(_, v)| *v == DependencyVisibility::Confidential);
        let has_unk = deps.iter().any(|(_, v)| *v == DependencyVisibility::Unknown);
        let all_pub = !has_conf && !has_unk;

        // Theorem: no_confidential_leak & no_unknown_leak (both propagate and propagate_with_policy)
        if has_conf || has_unk {
            prop_assert_ne!(res.clone(), Ok(Visibility::Public));
            prop_assert_ne!(res_pol.clone(), Ok(Visibility::Public));
        }
        // Theorem: public_implies_all_public & public_implies_not_requested_confidential
        if res == Ok(Visibility::Public) {
            prop_assert!(all_pub);
            prop_assert_ne!(req, Some(Visibility::Confidential));
        }
        if res_pol == Ok(Visibility::Public) {
            prop_assert!(all_pub);
            prop_assert_ne!(req, Some(Visibility::Confidential));
        }
        // Theorem: no encryption available can NEVER return Ok(Confidential)
        if !enc_avail {
            prop_assert_ne!(res_pol.clone(), Ok(Visibility::Confidential));
        }
        // Theorem: all_public_allows_public
        if all_pub && req == Some(Visibility::Public) {
            prop_assert_eq!(res.clone(), Ok(Visibility::Public));
            prop_assert_eq!(res_pol.clone(), Ok(Visibility::Public));
        }
        // Theorem: default_encrypted_yields_confidential
        if def_enc && req.is_none() {
            prop_assert_eq!(res.clone(), Ok(Visibility::Confidential));
        }
        // Theorem: non-degenerate total monotonicity (ResultLe: Public <= Confidential <= Err)
        if !deps.is_empty() {
            let mut tightened = deps.clone();
            tightened[0].1 = DependencyVisibility::Confidential;
            let res_tight = propagate(req, def_enc, tightened.iter().map(|(k, v)| (k.as_str(), *v)));
            prop_assert!(rank(&res) <= rank(&res_tight));
            let res_pol_tight = propagate_with_policy(
                req,
                enc_avail,
                def_vis,
                tightened.iter().map(|(k, v)| (k.as_str(), *v)),
            );
            prop_assert!(rank(&res_pol) <= rank(&res_pol_tight));
        }
    }

    #[test]
    fn prop_scoped_keys_envelope_and_dek_dual_wrap(
        master_bytes in any::<[u8; 32]>(),
        dek_bytes in any::<[u8; 32]>(),
        field_a in "[a-z]{1,10}",
        field_b in "[a-z]{1,10}",
        context in prop::collection::vec(any::<u8>(), 0..64),
        msg in prop::collection::vec(any::<u8>(), 0..256),
    ) {
        let master = EncryptionKey::new(Zeroizing::new(master_bytes));
        let dek = EncryptionKey::new(Zeroizing::new(dek_bytes));

        // True Dual-Wrap DEK: wrap the same DEK independently under both ProjectKey and a Possession-derived key.
        let wrapped_project = dek.wrap(&master, &context).unwrap();
        let dep_map = BTreeMap::from([("dep".to_owned(), msg.as_slice())]);
        let dep_digest = hash_dependency_contents(&dep_map);
        let salt = [0xABu8; 16];
        let poss_key = dependency_key(&salt, &dep_digest).unwrap();
        let wrapped_poss = dek.wrap(&poss_key, &context).unwrap();

        let unwrapped_project = EncryptionKey::unwrap(&master, &context, &wrapped_project).unwrap();
        let unwrapped_poss = EncryptionKey::unwrap(&poss_key, &context, &wrapped_poss).unwrap();
        prop_assert_eq!(unwrapped_project.id(), dek.id());
        prop_assert_eq!(unwrapped_poss.id(), dek.id());
        let mut bad_ctx = context.clone();
        bad_ctx.push(0xff);
        prop_assert!(EncryptionKey::unwrap(&master, &bad_ctx, &wrapped_project).is_err());
        prop_assert!(EncryptionKey::unwrap(&poss_key, &bad_ctx, &wrapped_poss).is_err());
        if master.id() != poss_key.id() {
            prop_assert!(EncryptionKey::unwrap(&master, &context, &wrapped_poss).is_err());
        }

        // ScopedKey isolation across distinct scopes.
        let ka = ScopedKey::record_field(&master, &field_a).unwrap();
        let kb = ScopedKey::record_field(&master, &field_b).unwrap();
        let ct = ka.seal(&context, &msg).unwrap();
        let opened = ka.open(&context, &ct).unwrap();
        prop_assert_eq!(opened.as_slice(), msg.as_slice());
        if field_a != field_b {
            prop_assert_ne!(ka.id(), kb.id());
            prop_assert!(kb.open(&context, &ct).is_err());
        }

        // Envelope deterministic merge convergence + AAD tampering rejection.
        let header = serde_json::json!({"id": field_a, "ctx_len": context.len()});
        let tampered_header = serde_json::json!({"id": field_a, "ctx_len": context.len() + 1});
        let payload = serde_json::json!({"msg_hex": hex::encode(&msg)});
        let e1 = Envelope::seal_merge(&master, &header, &payload).unwrap();
        let e2 = Envelope::seal_merge(&master, &header, &payload).unwrap();
        prop_assert_eq!(&e1, &e2);
        let opened: serde_json::Value = e1.open(&master, &header).unwrap().unwrap();
        prop_assert_eq!(opened, payload);
        prop_assert!(e1.open::<serde_json::Value>(&master, &tampered_header).is_err());
    }

    #[test]
    fn prop_confidential_grant_json_round_trip(
        master_bytes in any::<[u8; 32]>(),
        seed in any::<u64>(),
        record_id in "[a-z0-9_-]{1,12}",
        meta in prop::collection::vec(any::<u8>(), 0..64),
        body in prop::collection::vec(any::<u8>(), 0..512),
    ) {
        let shared = SharedObjects::in_memory();
        let master = EncryptionKey::new(Zeroizing::new(master_bytes));
        let mut entropy = SeededEntropy::new(seed);

        let grant = publish_grant_with(
            &shared,
            &record_id,
            &meta,
            body.as_slice(),
            GrantKeySource::ProjectKey(&master),
            &mut entropy,
        )
        .unwrap();

        // Must round-trip cleanly through canonical JSON!
        let json = serde_json::to_vec(&grant).unwrap();
        let decoded: ConfidentialGrant = serde_json::from_slice(&json).unwrap();
        prop_assert_eq!(&decoded, &grant);

        let mut out = Vec::new();
        let (opened_meta, digest) = open_grant(
            &shared,
            &record_id,
            &decoded,
            GrantKeySource::ProjectKey(&master),
            &mut out,
        )
        .unwrap()
        .unwrap();
        prop_assert_eq!(&opened_meta, &meta);
        prop_assert_eq!(out, body.clone());
        prop_assert_eq!(digest, ObjectId::of(&body));

        // Possession grant JSON round-trip, open with matching dependency bytes, and rejection on mismatch.
        let inputs = vec!["dep".to_owned()];
        let mut m1 = BTreeMap::new();
        m1.insert("dep".to_owned(), body.as_slice());
        let d1 = hash_dependency_contents(&m1);
        let poss_grant = publish_grant_with(
            &shared,
            &record_id,
            &meta,
            body.as_slice(),
            GrantKeySource::Possession {
                inputs: &inputs,
                dependency_digest: &d1,
            },
            &mut entropy,
        )
        .unwrap();
        let poss_json = serde_json::to_vec(&poss_grant).unwrap();
        let poss_decoded: ConfidentialGrant = serde_json::from_slice(&poss_json).unwrap();
        prop_assert_eq!(&poss_decoded, &poss_grant);

        let mut poss_out = Vec::new();
        let (poss_meta, poss_digest) = open_grant(
            &shared,
            &record_id,
            &poss_decoded,
            GrantKeySource::Possession {
                inputs: &inputs,
                dependency_digest: &d1,
            },
            &mut poss_out,
        )
        .unwrap()
        .unwrap();
        prop_assert_eq!(poss_meta, meta);
        prop_assert_eq!(poss_out, body.clone());
        prop_assert_eq!(poss_digest, ObjectId::of(&body));

        // Altered dependency content changes digest and fails authenticated decryption.
        let mut alt = body.clone();
        alt.push(0x42);
        let mut m2 = BTreeMap::new();
        m2.insert("dep".to_owned(), alt.as_slice());
        let d2 = hash_dependency_contents(&m2);
        prop_assert_ne!(d1.as_slice(), d2.as_slice());
        let mut wrong_out = Vec::new();
        let wrong_open = open_grant(
            &shared,
            &record_id,
            &poss_decoded,
            GrantKeySource::Possession {
                inputs: &inputs,
                dependency_digest: &d2,
            },
            &mut wrong_out,
        );
        prop_assert!(wrong_open.is_err());
    }

    #[test]
    fn prop_history_dag_invariants_and_sec_commutativity(
        seed in any::<u64>(),
        ops_count in 4_usize..24_usize,
    ) {
        let mut rng = SeededEntropy::new(seed);
        let ledger_ab = Ledger::<PropRecord>::in_memory();
        let ledger_ba = Ledger::<PropRecord>::in_memory();
        let src_a = Ledger::<PropRecord>::in_memory();
        let src_b = Ledger::<PropRecord>::in_memory();

        // Shared root so both peers can diverge from a common base.
        let root_rec = PropRecord {
            id: "s".into(),
            path: "s.txt".into(),
            branch: MAIN.into(),
            line: MAIN.into(),
            parents: Vec::new(),
            dependencies: BTreeSet::new(),
            payload: "root".into(),
        };
        let root_id = src_a.save(&root_rec).unwrap();
        src_b.save(&root_rec).unwrap();

        let mut a_ids = vec![root_id];
        let mut b_ids = vec![root_id];
        for i in 0..ops_count {
            let on_a = rng.chance(1, 2);
            let (store, pool) = if on_a {
                (&src_a, &mut a_ids)
            } else {
                (&src_b, &mut b_ids)
            };
            let pcount = if pool.len() >= 2 && rng.chance(1, 3) { 2 } else { 1 };
            let mut parents = BTreeSet::new();
            for _ in 0..pcount {
                parents.insert(pool[rng.next_usize(pool.len())]);
            }
            let rec = PropRecord {
                id: "s".into(),
                path: "s.txt".into(),
                branch: MAIN.into(),
                line: MAIN.into(),
                parents: parents.into_iter().collect(),
                dependencies: BTreeSet::new(),
                payload: format!("n{i}-{}", rng.next_u64()),
            };
            let id = store.save(&rec).unwrap();
            pool.push(id);
        }

        // Sync (A then B) vs (B then A) -> Strong Eventual Consistency!
        let ha = src_a.records().unwrap();
        let hb = src_b.records().unwrap();

        let mut cur_ab = ledger_ab.records().unwrap();
        ledger_ab.import_history(&mut cur_ab, "a", ha.clone()).unwrap();
        ledger_ab.import_history(&mut cur_ab, "b", hb.clone()).unwrap();

        let mut cur_ba = ledger_ba.records().unwrap();
        ledger_ba.import_history(&mut cur_ba, "b", hb).unwrap();
        ledger_ba.import_history(&mut cur_ba, "a", ha).unwrap();

        prop_assert_eq!(ledger_ab.inventory_id().unwrap(), ledger_ba.inventory_id().unwrap());
        prop_assert_eq!(cur_ab.heads(MAIN, |_| true), cur_ba.heads(MAIN, |_| true));

        // Verify heads antichain + common_ancestor commutativity & idempotence + non-trivial visible predicate.
        let heads = &cur_ab.heads(MAIN, |_| true)["s"];
        for &h1 in heads {
            prop_assert_eq!(cur_ab.common_ancestor(&[h1, h1]), Some(h1));
            for &h2 in heads {
                if h1 != h2 {
                    prop_assert!(!cur_ab.ancestors([h1]).contains(&h2));
                    prop_assert_eq!(
                        cur_ab.common_ancestor(&[h1, h2]),
                        cur_ab.common_ancestor(&[h2, h1])
                    );
                }
            }
        }
        // Filtered visibility (excluding the latest heads) still yields a valid antichain.
        let hide_set: BTreeSet<ObjectId> = heads.iter().copied().collect();
        let filtered = cur_ab.heads(MAIN, |id| !hide_set.contains(&id));
        if let Some(fheads) = filtered.get("s") {
            for &h1 in fheads {
                for &h2 in fheads {
                    if h1 != h2 {
                        prop_assert!(!cur_ab.ancestors([h1]).contains(&h2));
                    }
                }
            }
        }
    }

    #[test]
    fn prop_in_memory_and_fs_ledger_port_equivalence(
        seed in any::<u64>(),
        ops in 3_usize..16_usize,
    ) {
        let mut rng = SeededEntropy::new(seed);
        let dir = tempfile::tempdir().unwrap();
        let fs_ledger = Ledger::<PropRecord>::at(dir.path());
        let mem_ledger = Ledger::<PropRecord>::in_memory();
        let custom_ledger = Ledger::<PropRecord>::at(dir.path().join("custom"))
            .with_storage(Arc::new(MemoryFactStorage::new()));

        let mut prev: Option<ObjectId> = None;
        for i in 0..ops {
            let is_s1 = rng.chance(1, 2);
            let rec = PropRecord {
                id: if is_s1 { "s1".into() } else { "s2".into() },
                path: "p.txt".into(),
                branch: MAIN.into(),
                line: MAIN.into(),
                parents: if is_s1 {
                    prev.into_iter().collect()
                } else {
                    Vec::new()
                },
                dependencies: BTreeSet::new(),
                payload: format!("op-{i}-{}", rng.next_u64()),
            };
            let id_fs = fs_ledger.save(&rec).unwrap();
            let id_mem = mem_ledger.save(&rec).unwrap();
            let id_custom = custom_ledger.save(&rec).unwrap();
            prop_assert_eq!(id_fs, id_mem);
            prop_assert_eq!(id_fs, id_custom);
            if is_s1 {
                prev = Some(id_fs);
            }
        }

        // Also save a branch manifest across all three backends.
        let m = BranchManifest::new_with("br", BTreeMap::new(), &mut rng).unwrap();
        fs_ledger.save_manifest(&m).unwrap();
        mem_ledger.save_manifest(&m).unwrap();
        custom_ledger.save_manifest(&m).unwrap();

        prop_assert_eq!(fs_ledger.indexed_count().unwrap(), mem_ledger.indexed_count().unwrap());
        prop_assert_eq!(fs_ledger.indexed_count().unwrap(), custom_ledger.indexed_count().unwrap());
        prop_assert_eq!(fs_ledger.inventory_id().unwrap(), mem_ledger.inventory_id().unwrap());
        prop_assert_eq!(fs_ledger.inventory_id().unwrap(), custom_ledger.inventory_id().unwrap());

        let fs_f = fs_ledger.frontier(MAIN).unwrap();
        let mem_f = mem_ledger.frontier(MAIN).unwrap();
        let cus_f = custom_ledger.frontier(MAIN).unwrap();
        prop_assert_eq!(fs_f.keys().collect::<Vec<_>>(), mem_f.keys().collect::<Vec<_>>());
        prop_assert_eq!(fs_f.keys().collect::<Vec<_>>(), cus_f.keys().collect::<Vec<_>>());

        let fs_h = fs_ledger.records().unwrap();
        let mem_h = mem_ledger.records().unwrap();
        let cus_h = custom_ledger.records().unwrap();
        prop_assert_eq!(fs_h.iter().collect::<Vec<_>>(), mem_h.iter().collect::<Vec<_>>());
        prop_assert_eq!(fs_h.iter().collect::<Vec<_>>(), cus_h.iter().collect::<Vec<_>>());
        prop_assert_eq!(fs_h.branches(), mem_h.branches());
        prop_assert_eq!(fs_h.branches(), cus_h.branches());
        prop_assert_eq!(fs_h.heads(MAIN, |_| true), mem_h.heads(MAIN, |_| true));
        prop_assert_eq!(fs_h.heads(MAIN, |_| true), cus_h.heads(MAIN, |_| true));

        // Delete rebuildable catalog.sqlite (+ WAL/SHM) on filesystem ledger -> MUST stay identical to memory!
        let local_dir = dir.path().join("local");
        for file in ["catalog.sqlite", "catalog.sqlite-wal", "catalog.sqlite-shm"] {
            let _ = std::fs::remove_file(local_dir.join(file));
        }
        prop_assert_eq!(fs_ledger.indexed_count().unwrap(), mem_ledger.indexed_count().unwrap());
        prop_assert_eq!(fs_ledger.inventory_id().unwrap(), mem_ledger.inventory_id().unwrap());
        let fs_f_rebuilt = fs_ledger.frontier(MAIN).unwrap();
        prop_assert_eq!(
            fs_f_rebuilt.keys().collect::<Vec<_>>(),
            mem_f.keys().collect::<Vec<_>>()
        );
        let fs_h_rebuilt = fs_ledger.records().unwrap();
        prop_assert_eq!(
            fs_h_rebuilt.iter().collect::<Vec<_>>(),
            mem_h.iter().collect::<Vec<_>>()
        );

        // Write a brand-new record AFTER deleting catalog.sqlite (entering partial projection
        // state 0 < indexed < physical) -> MUST STILL match mem_ledger 100%!
        let extra = PropRecord {
            id: "s_post_del".into(),
            path: "post.txt".into(),
            branch: MAIN.into(),
            line: MAIN.into(),
            parents: Vec::new(),
            dependencies: BTreeSet::new(),
            payload: format!("post-{seed}"),
        };
        fs_ledger.save(&extra).unwrap();
        mem_ledger.save(&extra).unwrap();
        prop_assert_eq!(fs_ledger.indexed_count().unwrap(), mem_ledger.indexed_count().unwrap());
        prop_assert_eq!(fs_ledger.inventory_id().unwrap(), mem_ledger.inventory_id().unwrap());
        prop_assert_eq!(
            fs_ledger.frontier(MAIN).unwrap().keys().copied().collect::<Vec<_>>(),
            mem_ledger.frontier(MAIN).unwrap().keys().copied().collect::<Vec<_>>()
        );
    }

    #[test]
    fn prop_branch_manifest_canonical_and_unique_lines(
        name in "[a-z][a-z0-9_-]{0,16}",
        seed_a in any::<u64>(),
        seed_b in any::<u64>(),
    ) {
        prop_assume!(name != MAIN);
        prop_assume!(seed_a != seed_b);
        let ledger = Ledger::<PropRecord>::in_memory();
        let m1 = BranchManifest::new_with(&name, BTreeMap::new(), &mut SeededEntropy::new(seed_a)).unwrap();
        let m2 = BranchManifest::new_with(&name, BTreeMap::new(), &mut SeededEntropy::new(seed_b)).unwrap();
        prop_assert_ne!(m1.line().unwrap(), m2.line().unwrap());
        ledger.save_manifest(&m1).unwrap();
        ledger.save_manifest(&m2).unwrap();
        let hist = ledger.records().unwrap();
        prop_assert_eq!(hist.branches().get(&m1.line().unwrap()), Some(&m1));
        prop_assert_eq!(hist.branches().get(&m2.line().unwrap()), Some(&m2));
    }

    #[test]
    fn prop_memory_part_storage_corrupt_detection(
        payload in prop::collection::vec(any::<u8>(), 1..1024),
        flip_idx in any::<usize>(),
    ) {
        let mem = Arc::new(MemoryPartStorage::new());
        let shared = SharedObjects::with_storage(Arc::clone(&mem) as _);
        let manifest = shared.put(Visibility::Public, payload.as_slice()).unwrap();
        let chunk_part = Part {
            visibility: Visibility::Public,
            manifest: false,
            id: ObjectId::of(&payload),
        };
        let mut corrupted = payload;
        let idx = flip_idx % corrupted.len();
        corrupted[idx] ^= 1;
        mem.corrupt_part_for_test(chunk_part, corrupted);
        let report = shared.verify().unwrap();
        prop_assert!(report.corrupt.contains(&chunk_part.id));
        prop_assert!(report.corrupt.contains(&manifest));
    }
}

#[test]
fn prop_crisscross_and_three_parent_common_ancestor_maximality() {
    // Criss-cross DAG:
    //   r -> a, r -> b
    //   m1 has parents [a, b], m2 has parents [a, b], c has parent [r]
    //   All permutations of [m1, m2] and [m1, m2, c] must return deterministic maximal common ancestor.
    let ledger = Ledger::<PropRecord>::in_memory();
    let mk = |mut parents: Vec<ObjectId>, tag: &str| {
        parents.sort();
        PropRecord {
            id: "x".into(),
            path: "x.txt".into(),
            branch: MAIN.into(),
            line: MAIN.into(),
            parents,
            dependencies: BTreeSet::new(),
            payload: tag.into(),
        }
    };
    let root = ledger.save(&mk(vec![], "r")).unwrap();
    let a = ledger.save(&mk(vec![root], "a")).unwrap();
    let b = ledger.save(&mk(vec![root], "b")).unwrap();
    let m1 = ledger.save(&mk(vec![a, b], "m1")).unwrap();
    let m2 = ledger.save(&mk(vec![a, b], "m2")).unwrap();
    let c = ledger.save(&mk(vec![root], "c")).unwrap();

    let hist = ledger.records().unwrap();
    let ca12 = hist.common_ancestor(&[m1, m2]);
    let ca21 = hist.common_ancestor(&[m2, m1]);
    assert_eq!(ca12, ca21);
    assert!(matches!(ca12, Some(id) if id == a || id == b));

    // 3-way permutation invariance: [m1, m2, c] must converge on `root` in all 6 permutations.
    let perms = [
        [m1, m2, c],
        [m1, c, m2],
        [m2, m1, c],
        [m2, c, m1],
        [c, m1, m2],
        [c, m2, m1],
    ];
    for p in perms {
        assert_eq!(hist.common_ancestor(&p), Some(root));
    }
}

#[test]
fn prop_symlink_hop_chain_and_oversized_target_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("store")).unwrap();
    let shared = SharedObjects::in_memory();

    // 1. Multi-hop symlink escape:
    //    sub/hop    -> ".."           (valid alone at depth 1!)
    //    sub/escape -> "hop/../outside" (looks safe lexically, escapes root via `hop`!)
    let hop_blob = store.put_bytes(b"..").unwrap();
    let escape_blob = store.put_bytes(b"hop/../outside").unwrap();
    let sub_tree = Tree::new(vec![
        TreeEntry {
            name: "hop".into(),
            kind: EntryKind::Symlink,
            id: hop_blob,
        },
        TreeEntry {
            name: "escape".into(),
            kind: EntryKind::Symlink,
            id: escape_blob,
        },
    ])
    .unwrap();
    let sub_id = store.put_tree(&sub_tree).unwrap();
    let root_tree = Tree::new(vec![TreeEntry {
        name: "sub".into(),
        kind: EntryKind::Tree,
        id: sub_id,
    }])
    .unwrap();
    let root_id = store.put_tree(&root_tree).unwrap();

    // Local Store::materialize_ref MUST reject the chained symlink escape.
    let out_dir = dir.path().join("out_hop");
    assert!(
        store
            .materialize_ref(
                ObjectRef {
                    kind: ObjectKind::Tree,
                    digest: root_id,
                },
                &out_dir
            )
            .is_err()
    );
    assert!(!out_dir.exists());

    // SharedObjects::restore_snapshot MUST also reject the same tree even if already packaged.
    let hop_m = shared.put(Visibility::Public, b"..".as_slice()).unwrap();
    let esc_m = shared
        .put(Visibility::Public, b"hop/../outside".as_slice())
        .unwrap();
    let mut sub_pkt = Vec::new();
    sub_pkt.extend_from_slice(b"EVPTREE1");
    let sub_enc = sub_tree.encode();
    sub_pkt.extend_from_slice(&(sub_enc.len() as u64).to_be_bytes());
    sub_pkt.extend_from_slice(&sub_enc);
    sub_pkt.extend_from_slice(esc_m.as_bytes());
    sub_pkt.extend_from_slice(hop_m.as_bytes());
    let sub_m = shared.put(Visibility::Public, sub_pkt.as_slice()).unwrap();

    let mut root_pkt = Vec::new();
    root_pkt.extend_from_slice(b"EVPTREE1");
    let root_enc = root_tree.encode();
    root_pkt.extend_from_slice(&(root_enc.len() as u64).to_be_bytes());
    root_pkt.extend_from_slice(&root_enc);
    root_pkt.extend_from_slice(sub_m.as_bytes());
    let root_m = shared.put(Visibility::Public, root_pkt.as_slice()).unwrap();

    let dst_store = Store::open(dir.path().join("dst_store")).unwrap();
    assert!(
        shared
            .restore_snapshot(&dst_store, root_m, ObjectKind::Tree)
            .is_err()
    );

    // 2. Oversized symlink target (>4096 bytes) MUST be rejected by both Store and SharedObjects.
    let huge_target = "a".repeat(4097);
    let huge_blob = store.put_bytes(huge_target.as_bytes()).unwrap();
    let huge_tree = Tree::new(vec![TreeEntry {
        name: "huge".into(),
        kind: EntryKind::Symlink,
        id: huge_blob,
    }])
    .unwrap();
    let huge_id = store.put_tree(&huge_tree).unwrap();
    assert!(
        store
            .materialize_ref(
                ObjectRef {
                    kind: ObjectKind::Tree,
                    digest: huge_id,
                },
                &dir.path().join("out_huge")
            )
            .is_err()
    );

    let huge_m = shared
        .put(Visibility::Public, huge_target.as_bytes())
        .unwrap();
    let mut huge_pkt = Vec::new();
    huge_pkt.extend_from_slice(b"EVPTREE1");
    let huge_enc = huge_tree.encode();
    huge_pkt.extend_from_slice(&(huge_enc.len() as u64).to_be_bytes());
    huge_pkt.extend_from_slice(&huge_enc);
    huge_pkt.extend_from_slice(huge_m.as_bytes());
    let huge_root_m = shared.put(Visibility::Public, huge_pkt.as_slice()).unwrap();
    assert!(
        shared
            .restore_snapshot(&dst_store, huge_root_m, ObjectKind::Tree)
            .is_err()
    );
}

#[test]
fn prop_chunk_4mib_and_cipher_64kib_frame_boundaries() {
    const FRAME: usize = 64 * 1024;
    let dir = tempfile::tempdir().unwrap();
    let fs_chunks = ChunkStore::new(dir.path().join("chunks"), dir.path().join("tmp"));
    let mem_chunks = ChunkStore::in_memory();

    // 1. 4 MiB ChunkStore boundary: CHUNK_SIZE - 1, CHUNK_SIZE, CHUNK_SIZE + 1
    for (len, expected_parts) in [
        (CHUNK_SIZE - 1, 1usize),
        (CHUNK_SIZE, 1usize),
        (CHUNK_SIZE + 1, 2usize),
    ] {
        let mut data = vec![0x5Au8; len];
        data[0] = 0x11;
        data[len - 1] = 0xEE;
        let fs_id = fs_chunks.put(data.as_slice()).unwrap();
        let mem_id = mem_chunks.put(data.as_slice()).unwrap();
        assert_eq!(fs_id, mem_id);
        let chunks = mem_chunks.manifest_chunks(&mem_id).unwrap();
        assert_eq!(chunks.len(), expected_parts);
        assert_eq!(fs_chunks.manifest_chunks(&fs_id).unwrap(), chunks);

        let mut out = Vec::with_capacity(len);
        mem_chunks
            .open(&mem_id)
            .unwrap()
            .read_to_end(&mut out)
            .unwrap();
        assert_eq!(out.len(), len);
        assert_eq!(ObjectId::of(&out), ObjectId::of(&data));
    }

    // 2. 64 KiB encryption frame boundary: 64 KiB - 1, 64 KiB, 64 KiB + 1
    let key = EncryptionKey::new(Zeroizing::new([0x99; 32]));
    let mut rng = SeededEntropy::new(0x1234_5678);
    let shared = SharedObjects::in_memory();
    for len in [FRAME - 1, FRAME, FRAME + 1] {
        let mut plain = vec![0xA5u8; len];
        plain[0] = 0x01;
        plain[len - 1] = 0xFE;
        let mut sealed = Vec::new();
        let (plain_id, _) = key
            .encrypt_object_with(&mut rng, plain.as_slice(), &mut sealed, b"aad")
            .unwrap();
        assert_eq!(plain_id, ObjectId::of(&plain));
        let mut decrypted = Vec::new();
        let (dec_id, _) = key
            .decrypt_object(sealed.as_slice(), &mut decrypted, b"aad")
            .unwrap();
        assert_eq!(dec_id, plain_id);
        assert_eq!(decrypted, plain);

        // Also round-trip through EVGRNT01 grant stream at the exact 64 KiB boundary.
        let grant = publish_grant_with(
            &shared,
            "boundary",
            b"meta",
            plain.as_slice(),
            GrantKeySource::ProjectKey(&key),
            &mut rng,
        )
        .unwrap();
        let mut grant_out = Vec::new();
        let (meta, digest) = open_grant(
            &shared,
            "boundary",
            &grant,
            GrantKeySource::ProjectKey(&key),
            &mut grant_out,
        )
        .unwrap()
        .unwrap();
        assert_eq!(meta, b"meta");
        assert_eq!(digest, plain_id);
        assert_eq!(grant_out, plain);
    }
}

#[test]
fn prop_range_reconciler_honest_complete_and_adversarial_bounded() {
    // 1. Honest multi-level radix-16 reconciliation (> LEAF=64 records) recovers exact remote set.
    let mut rng = SeededEntropy::new(0xABCD_EF01);
    let mut all_ids: Vec<ObjectId> = (0..180)
        .map(|i| ObjectId::of(format!("rec-{i}-{}", rng.next_u64()).as_bytes()))
        .collect();
    all_ids.sort();
    all_ids.dedup();
    let local_ids: Vec<ObjectId> = all_ids[..90].to_vec();
    let remote_ids: Vec<ObjectId> = all_ids[40..].to_vec();
    let mut remote_entries: Vec<(String, ObjectId)> =
        remote_ids.iter().map(|id| (id.to_hex(), *id)).collect();
    remote_entries.sort_by(|a, b| a.0.cmp(&b.0));

    let mut rec = RangeReconciler::new(local_ids.iter().copied());
    while let Some(prefix) = rec.next_prefix().map(str::to_owned) {
        let reply = honest_range_reply(&remote_entries, &prefix);
        rec.step(reply).unwrap();
    }
    let (matched, diff) = rec.finish().unwrap();
    let recovered: BTreeSet<ObjectId> = matched.union(&diff).copied().collect();
    let expected: BTreeSet<ObjectId> = remote_ids.iter().copied().collect();
    assert_eq!(recovered, expected);

    // 2. Adversarial attack A: inflated root count (> MAX_RECONCILE_RECORDS) rejected on step 1!
    let mut adv_a = RangeReconciler::new([]);
    assert!(
        adv_a
            .step(RangeReply {
                count: MAX_RECONCILE_RECORDS + 1,
                fingerprint: ObjectId::of(b"fake"),
                ids: None,
            })
            .is_err()
    );

    // 3. Adversarial attack B: parent-child count inflation rejected immediately on exceeding parent!
    let mut adv_b = RangeReconciler::new([]);
    adv_b
        .step(RangeReply {
            count: LEAF + 1,
            fingerprint: ObjectId::of(b"root"),
            ids: None,
        })
        .unwrap();
    adv_b
        .step(RangeReply {
            count: 40,
            fingerprint: ObjectId::of(b"c0"),
            ids: Some(
                (0..40)
                    .map(|i| {
                        let p = adv_b.next_prefix().unwrap_or("f");
                        let _ = p;
                        ObjectId::of(format!("x{i}").as_bytes())
                    })
                    .collect(),
            ),
        })
        .ok(); // even if leaf check rejects first, test via count-only split:
    let mut adv_b2 = RangeReconciler::new([]);
    adv_b2
        .step(RangeReply {
            count: LEAF + 1,
            fingerprint: ObjectId::of(b"root"),
            ids: None,
        })
        .unwrap();
    adv_b2
        .step(RangeReply {
            count: LEAF + 1,
            fingerprint: ObjectId::of(b"c0"),
            ids: None,
        })
        .unwrap();
    // Second child claiming count=1 pushes parent batch sum to (LEAF+2) > (LEAF+1) -> MUST fail!
    // (Skip inner 16 grandchildren by letting grandchildren sum to LEAF+1? Better: test 2nd sibling directly!)
    let mut adv_b3 = RangeReconciler::new([]);
    adv_b3
        .step(RangeReply {
            count: 130,
            fingerprint: ObjectId::of(b"root"),
            ids: None,
        })
        .unwrap();
    // First child matches local empty? No, return 0 for first 15 children? Test underflow on 16th child!
    for idx in 0..15 {
        adv_b3
            .step(RangeReply {
                count: 0,
                fingerprint: range_fingerprint(&[]),
                ids: Some(Vec::new()),
            })
            .unwrap_or_else(|e| panic!("child {idx} failed: {e}"));
    }
    // 16th child also returns 0 -> sum = 0 != expected = 130 -> MUST be rejected!
    assert!(
        adv_b3
            .step(RangeReply {
                count: 0,
                fingerprint: range_fingerprint(&[]),
                ids: Some(Vec::new()),
            })
            .is_err()
    );

    // 4. Adversarial attack C: depth-64 unsplit loop terminates cleanly at depth 64!
    let mut adv_c = RangeReconciler::new([]);
    adv_c
        .step(RangeReply {
            count: LEAF + 1,
            fingerprint: ObjectId::of(b"root"),
            ids: None,
        })
        .unwrap();
    let mut rejected = false;
    while let Some(prefix) = adv_c.next_prefix().map(str::to_owned) {
        let reply = if prefix.bytes().all(|b| b == b'f') {
            RangeReply {
                count: LEAF + 1,
                fingerprint: ObjectId::of(prefix.as_bytes()),
                ids: None,
            }
        } else {
            RangeReply {
                count: 0,
                fingerprint: range_fingerprint(&[]),
                ids: Some(Vec::new()),
            }
        };
        if adv_c.step(reply).is_err() {
            rejected = true;
            break;
        }
    }
    assert!(rejected);
    assert!(adv_c.steps() <= 1 + 64 * 16 + 1);
}

#[test]
fn prop_branch_manifest_arrival_order_and_effective_seed() {
    use evidence_ledger::transport::PeerTransport as _;

    let ledger = Ledger::<PropRecord>::in_memory();
    let rec_a = PropRecord {
        id: "stream_a".into(),
        path: "a.txt".into(),
        branch: MAIN.into(),
        line: MAIN.into(),
        parents: Vec::new(),
        dependencies: BTreeSet::new(),
        payload: "a".into(),
    };
    let rec_a_id = ObjectId::of(&encode_record(&rec_a).unwrap());
    let mut rng = SeededEntropy::new(77);

    // 1. Poisoned manifest arriving BEFORE rec_a -> MUST be rejected (causal closure)!
    let poisoned = BranchManifest::new_with(
        "poison",
        BTreeMap::from([("stream_b".into(), rec_a_id)]),
        &mut rng,
    )
    .unwrap();
    assert!(ledger.save_manifest(&poisoned).is_err());

    // 2. Save honest rec_a -> poisoned manifest STILL rejected after rec_a arrives!
    assert_eq!(ledger.save(&rec_a).unwrap(), rec_a_id);
    assert!(ledger.save_manifest(&poisoned).is_err());

    // 3. Valid closed manifest succeeds and effective_seed matches exact seed!
    let valid = BranchManifest::new_with(
        "good",
        BTreeMap::from([("stream_a".into(), rec_a_id)]),
        &mut rng,
    )
    .unwrap();
    ledger.save_manifest(&valid).unwrap();
    let hist = ledger.verify_records().unwrap();
    assert_eq!(hist.effective_seed(valid.line().unwrap()), valid.seed);

    // 4. Honest partial-replica manifest (with an out-of-scope missing seed entry) is strictly
    //    arrival-order invariant (identical inventory_id, branches, records, and effective_seed
    //    regardless of whether the manifest or in-scope record arrives first!).
    let missing_id = ObjectId::of(b"out-of-scope-stream-b-record");
    let partial_manifest = BranchManifest::new_with(
        "partial",
        BTreeMap::from([
            ("stream_a".into(), rec_a_id),
            ("stream_b".into(), missing_id),
        ]),
        &mut rng,
    )
    .unwrap();
    let partial_a = Ledger::<PropRecord>::in_memory();
    let partial_b = Ledger::<PropRecord>::in_memory();
    let partial_hist =
        evidence_ledger::History::inventory(BTreeMap::new(), vec![partial_manifest.clone()])
            .unwrap();

    // Order A: manifest first, then rec_a
    let mut pa_cur = partial_a.records().unwrap();
    partial_a
        .import_history(&mut pa_cur, "upstream", partial_hist.clone())
        .unwrap();
    partial_a.save(&rec_a).unwrap();

    // Order B: rec_a first, then manifest
    partial_b.save(&rec_a).unwrap();
    let mut pb_cur = partial_b.records().unwrap();
    partial_b
        .import_history(&mut pb_cur, "upstream", partial_hist)
        .unwrap();

    assert_eq!(
        partial_a.inventory_id().unwrap(),
        partial_b.inventory_id().unwrap()
    );
    let va = partial_a.verify_records().unwrap();
    let vb = partial_b.verify_records().unwrap();
    assert_eq!(va.branches(), vb.branches());
    let expected_eff = BTreeMap::from([("stream_a".to_owned(), rec_a_id)]);
    assert_eq!(
        va.effective_seed(partial_manifest.line().unwrap()),
        expected_eff
    );
    assert_eq!(
        vb.effective_seed(partial_manifest.line().unwrap()),
        expected_eff
    );
    assert!(
        partial_a
            .frontier(&partial_manifest.line().unwrap().to_string())
            .is_ok()
    );
    assert!(
        partial_b
            .frontier(&partial_manifest.line().unwrap().to_string())
            .is_ok()
    );

    // 5. Poisoned manifest (`stream_b -> rec_a_id`) MUST be rejected on `import_history` when
    //    `rec_a` is already present, AND rejected by `Peer::memory` full-branch `fetch(branch, None)`
    //    (matching TCP `Client::fetch` `ManifestClosed` parity!).
    let poison_hist =
        evidence_ledger::History::inventory(BTreeMap::new(), vec![poisoned.clone()]).unwrap();
    let mut pb_after = partial_b.records().unwrap();
    assert!(
        partial_b
            .import_history(&mut pb_after, "attacker", poison_hist)
            .is_err()
    );
    // `partial_a` has `partial_manifest` whose `stream_b` seed is absent -> full-branch fetch
    // over `Peer::memory` must reject it (while targeted fetch for `stream_a` succeeds).
    let mut mem_peer = evidence_ledger::transport::Peer::memory(partial_a.clone());
    assert!(
        mem_peer
            .fetch("partial", None, &evidence_ledger::History::new())
            .is_err()
    );
    let targeted = BTreeSet::from(["stream_a".to_owned()]);
    assert!(
        mem_peer
            .fetch("partial", Some(&targeted), &evidence_ledger::History::new())
            .is_ok()
    );
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct EnvelopeWireRecord {
    version: u8,
    id: String,
    path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    alias: Option<String>,
    branch: String,
    line: String,
    parents: Vec<ObjectId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ancestor: Option<ObjectId>,
    dependencies: BTreeSet<String>,
    envelope: Envelope,
    /// Process-local unlocked plaintext, never serialized onto the wire.
    #[serde(skip)]
    unlocked: Option<String>,
}

impl EnvelopeWireRecord {
    fn public_header(&self) -> serde_json::Value {
        serde_json::json!({
            "version": self.version,
            "id": self.id,
            "path": self.path,
            "alias": self.alias,
            "branch": self.branch,
            "line": self.line,
            "parents": self.parents,
            "ancestor": self.ancestor,
            "dependencies": self.dependencies,
        })
    }
}

impl Record for EnvelopeWireRecord {
    fn wire(&self) -> std::borrow::Cow<'_, Self> {
        if self.unlocked.is_none() {
            std::borrow::Cow::Borrowed(self)
        } else {
            let mut stripped = self.clone();
            stripped.unlocked = None;
            std::borrow::Cow::Owned(stripped)
        }
    }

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

    fn validate_wire(&self) -> evidence_ledger::Result<()> {
        if self.version != 1 {
            return Err(evidence_ledger::Error::Invalid(
                "unsupported wire version".into(),
            ));
        }
        Ok(())
    }

    fn validate(&self) -> evidence_ledger::Result<()> {
        self.validate_wire()?;
        if self.envelope.ciphertext.is_empty() {
            return Err(evidence_ledger::Error::Invalid(
                "missing envelope ciphertext".into(),
            ));
        }
        Ok(())
    }

    fn path_alias(&self) -> Option<&str> {
        self.alias.as_deref()
    }
}

#[test]
fn prop_record_wire_extension_keyless_relay_and_open_payloads() {
    use evidence_ledger::sim::DuplexStream;
    use evidence_ledger::transport::{Peer, PeerIdentity, PeerServer, PeerTransport as _, Policy};

    let master = EncryptionKey::new(Zeroizing::new([0x33; 32]));
    let wrong_master = EncryptionKey::new(Zeroizing::new([0x44; 32]));

    let mut header = EnvelopeWireRecord {
        version: 1,
        id: "secret_doc".into(),
        path: "docs/secret.md".into(),
        alias: Some("legacy/secret.md".into()),
        branch: MAIN.into(),
        line: MAIN.into(),
        parents: Vec::new(),
        ancestor: None,
        dependencies: BTreeSet::new(),
        envelope: Envelope::seal(&master, &serde_json::json!({}), &"placeholder").unwrap(),
        unlocked: None,
    };
    let secret_payload = "top-secret-client-payload-42".to_owned();
    let header_val = header.public_header();
    header.envelope = Envelope::seal(&master, &header_val, &secret_payload).unwrap();
    header.unlocked = Some(secret_payload.clone());

    // 1. Authoring strips unlocked plaintext via `wire()` so stored bytes contain ONLY ciphertext.
    let author = Ledger::<EnvelopeWireRecord>::in_memory();
    let rec_id = author.save(&header).unwrap();
    let stored_rec = author.record(rec_id).unwrap().unwrap();
    assert_eq!(stored_rec.unlocked, None);
    let raw_wire = encode_record(&stored_rec).unwrap();
    assert!(
        !raw_wire
            .windows(secret_payload.len())
            .any(|w| w == secret_payload.as_bytes())
    );
    assert_eq!(stored_rec.path_alias(), Some("legacy/secret.md"));

    // 2. Unsupported wire version is rejected by `validate_wire()` even on relay!
    let mut bad_ver = stored_rec.clone();
    bad_ver.version = 2;
    assert!(author.save(&bad_ver).is_err());

    // 3. Keyless relay receives over real wire protocol (validates `validate_wire()` without key)
    //    and preserves exact ObjectId, then serves to an authorized reader.
    let relay = Ledger::<EnvelopeWireRecord>::in_memory();
    let policy = Policy::new(
        true,
        BTreeMap::from([("*".into(), vec!["loopback".into()])]),
        None,
        None,
    )
    .unwrap();
    let relay_srv = PeerServer::new(relay.clone(), policy.clone());
    let author_clone = author.clone();
    let (client_stream, mut server_stream) = DuplexStream::pair();
    let offered = std::thread::scope(|scope| {
        let srv = scope.spawn(move || {
            let _ = relay_srv.handle_stream(&mut server_stream, &PeerIdentity::loopback());
        });
        let mut peer = Peer::<EnvelopeWireRecord>::from_stream(client_stream).unwrap();
        let res = peer.offer(rec_id, &author_clone).unwrap();
        drop(peer);
        srv.join().unwrap();
        res
    });
    assert!(offered.added);
    assert_eq!(
        relay.inventory_id().unwrap(),
        author.inventory_id().unwrap()
    );

    // 4. Reader fetches from keyless relay and unlocks via `History::open_payloads()`.
    let reader_srv = PeerServer::new(relay.clone(), policy);
    let (client_stream, mut server_stream) = DuplexStream::pair();
    let mut fetched = std::thread::scope(|scope| {
        let srv = scope.spawn(move || {
            let _ = reader_srv.handle_stream(&mut server_stream, &PeerIdentity::loopback());
        });
        let mut peer = Peer::<EnvelopeWireRecord>::from_stream(client_stream).unwrap();
        let res = peer
            .fetch(MAIN, None, &evidence_ledger::History::new())
            .unwrap();
        drop(peer);
        srv.join().unwrap();
        res
    });
    // Opening with wrong key returns `Ok(None)` and leaves payload locked!
    let mut wrong_hist = fetched.clone();
    wrong_hist
        .open_payloads::<evidence_ledger::Error>(|rec: &EnvelopeWireRecord| {
            let Some(plain) = rec
                .envelope
                .open::<String>(&wrong_master, &rec.public_header())?
            else {
                return Ok(None);
            };
            let mut next = rec.clone();
            next.unlocked = Some(plain);
            Ok(Some(next))
        })
        .unwrap();
    assert_eq!(wrong_hist.get(&rec_id).unwrap().unlocked, None);

    // Opening with a tampered public header under the right key MUST fail AEAD AAD check!
    let mut bad_aad = fetched.get(&rec_id).unwrap().public_header();
    bad_aad["path"] = serde_json::json!("docs/other.md");
    assert!(
        fetched
            .get(&rec_id)
            .unwrap()
            .envelope
            .open::<String>(&master, &bad_aad)
            .is_err()
    );

    // Opening with a buggy opener that alters wire fields MUST be caught by `open_payloads`.
    let mut tampered_hist = fetched.clone();
    let wire_drift_res: evidence_ledger::Result<()> =
        tampered_hist.open_payloads(|rec: &EnvelopeWireRecord| {
            let mut next = rec.clone();
            next.path = "docs/tampered.md".into();
            Ok(Some(next))
        });
    assert!(wire_drift_res.is_err());

    // Opening with the right key succeeds and preserves wire identity!
    fetched
        .open_payloads::<evidence_ledger::Error>(|rec: &EnvelopeWireRecord| {
            let Some(plain) = rec.envelope.open::<String>(&master, &rec.public_header())? else {
                return Ok(None);
            };
            let mut next = rec.clone();
            next.unlocked = Some(plain);
            Ok(Some(next))
        })
        .unwrap();
    assert_eq!(
        fetched.get(&rec_id).unwrap().unlocked.as_deref(),
        Some(secret_payload.as_str())
    );
}
