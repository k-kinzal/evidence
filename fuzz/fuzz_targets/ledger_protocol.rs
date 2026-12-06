//! Peer wire-protocol server and client must handle arbitrary and structure-aware adversarial
//! byte streams without panicking, exhausting memory, or violating store invariants.
#![no_main]

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Cursor, Read, Write};

use evidence_ledger::objects::ObjectKind;
use evidence_ledger::transport::{Peer, PeerIdentity, PeerServer, PeerTransport as _, Policy};
use evidence_ledger::{
    encode_record, BranchManifest, History, Ledger, ObjectId, ObjectRoot, Part, Record,
    RecordLinks, Visibility, MAIN,
};
use libfuzzer_sys::fuzz_target;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireFuzzRecord {
    id: String,
    path: String,
    branch: String,
    line: String,
    parents: Vec<ObjectId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ancestor: Option<ObjectId>,
    dependencies: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    blob: Option<ObjectId>,
}

impl Record for WireFuzzRecord {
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
        self.blob
            .into_iter()
            .map(|id| ObjectRoot::public(id, ObjectKind::Blob))
            .collect()
    }
}

struct FuzzStream {
    input: Cursor<Vec<u8>>,
}

impl Read for FuzzStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.input.read(buf)
    }
}

impl Write for FuzzStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn push_frame(out: &mut Vec<u8>, payload: &[u8]) {
    if let Ok(len) = u32::try_from(payload.len()) {
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(payload);
    }
}

fn push_json(out: &mut Vec<u8>, val: &serde_json::Value) {
    if let Ok(bytes) = serde_json::to_vec(val) {
        push_frame(out, &bytes);
    }
}

fn seeded_store() -> (Ledger<WireFuzzRecord>, ObjectId, ObjectId) {
    let store = Ledger::<WireFuzzRecord>::in_memory();
    let blob = store
        .object_store()
        .put(Visibility::Public, b"seed-blob".as_slice())
        .unwrap();
    let root = WireFuzzRecord {
        id: "root".into(),
        path: "root.txt".into(),
        branch: MAIN.into(),
        line: MAIN.into(),
        parents: Vec::new(),
        ancestor: None,
        dependencies: BTreeSet::new(),
        blob: Some(blob),
    };
    let root_id = store.save(&root).unwrap();
    (store, root_id, blob)
}

fuzz_target!(|data: &[u8]| {
    let Some((&mode, rest)) = data.split_first() else {
        return;
    };
    let (store, root_id, blob_id) = seeded_store();
    let policy = Policy::new(
        true,
        BTreeMap::from([("*".into(), vec!["loopback".into()])]),
        Some(1024 * 1024),
        Some(1024 * 1024),
    )
    .unwrap();
    let server = PeerServer::new(store.clone(), policy);

    match mode % 3 {
        // Mode 0: raw arbitrary bytes straight to PeerServer
        0 => {
            let mut stream = FuzzStream {
                input: Cursor::new(rest.to_vec()),
            };
            let _ = server.handle_stream(&mut stream, &PeerIdentity::loopback());
        }
        // Mode 1: structure-aware framed session breaking the SHA-256 preimage wall
        1 => {
            let mut wire = Vec::new();
            let mut i = 0usize;
            while i < rest.len() {
                let op = rest[i];
                i += 1;
                match op % 9 {
                    0 => {
                        push_json(
                            &mut wire,
                            &serde_json::json!({
                                "Scope": { "branch": MAIN, "targets": null }
                            }),
                        );
                    }
                    1 => {
                        let plen = usize::from(*rest.get(i).unwrap_or(&0) % 4);
                        i = i.saturating_add(1);
                        let prefix: String = rest
                            .get(i..i.saturating_add(plen))
                            .unwrap_or(&[])
                            .iter()
                            .map(|b| b"0123456789abcdef"[usize::from(b & 0x0f)] as char)
                            .collect();
                        i = i.saturating_add(plen);
                        push_json(&mut wire, &serde_json::json!({ "Range": prefix }));
                    }
                    2 => {
                        push_json(&mut wire, &serde_json::json!({ "Record": root_id }));
                    }
                    3 => {
                        push_json(&mut wire, &serde_json::json!({ "Branches": MAIN }));
                    }
                    4 => {
                        let part = Part {
                            visibility: Visibility::Public,
                            manifest: true,
                            id: blob_id,
                        };
                        push_json(&mut wire, &serde_json::json!({ "Get": part }));
                    }
                    5 => {
                        // Synthesize a canonically hashed Offer + follow-up record frame
                        let tag = rest.get(i).copied().unwrap_or(0);
                        i = i.saturating_add(1);
                        let with_parent = (tag & 1) != 0;
                        let with_blob = (tag & 2) != 0;
                        let part_bytes = rest.get(i..i.saturating_add(16)).unwrap_or(b"part");
                        i = i.saturating_add(16);
                        let part_id = ObjectId::of(part_bytes);
                        let rec = WireFuzzRecord {
                            id: if (tag & 4) != 0 { "root" } else { "child" }.into(),
                            path: "fuzz.txt".into(),
                            branch: MAIN.into(),
                            line: MAIN.into(),
                            parents: if with_parent { vec![root_id] } else { vec![] },
                            ancestor: None,
                            dependencies: BTreeSet::new(),
                            blob: with_blob.then_some(part_id),
                        };
                        if let Ok(rec_bytes) = encode_record(&rec) {
                            let rec_id = ObjectId::of(&rec_bytes);
                            push_json(&mut wire, &serde_json::json!({ "Offer": rec_id }));
                            push_frame(&mut wire, &rec_bytes);
                            if with_blob {
                                push_json(&mut wire, &serde_json::json!(true));
                                push_frame(&mut wire, part_bytes);
                            }
                        }
                    }
                    6 => {
                        // Synthesize an OfferBranch with valid, poisoned, or unarrived seed
                        let tag = rest.get(i).copied().unwrap_or(0);
                        i = i.saturating_add(1);
                        let mut seed = BTreeMap::new();
                        if (tag & 1) != 0 {
                            let stream_name = if (tag & 2) != 0 {
                                "root"
                            } else {
                                "wrong_stream"
                            };
                            let hash = if (tag & 4) != 0 {
                                root_id
                            } else {
                                ObjectId::of(&[tag; 8])
                            };
                            seed.insert(stream_name.to_owned(), hash);
                        }
                        if let Ok(manifest) = BranchManifest::new_with(
                            "fuzz_br",
                            seed,
                            &mut evidence_ledger::SeededEntropy::new(u64::from(tag)),
                        ) {
                            push_json(&mut wire, &serde_json::json!({ "OfferBranch": manifest }));
                        }
                    }
                    7 => {
                        // Synthesize a 2-parent merge record (with ancestor) on a non-main branch line
                        let tag = rest.get(i).copied().unwrap_or(0);
                        i = i.saturating_add(1);
                        if let Ok(manifest) = BranchManifest::new_with(
                            "topic",
                            BTreeMap::from([("root".into(), root_id)]),
                            &mut evidence_ledger::SeededEntropy::new(u64::from(tag)),
                        ) && let Ok(line_id) = manifest.line()
                        {
                            push_json(&mut wire, &serde_json::json!({ "OfferBranch": manifest }));
                            let mut c1 = WireFuzzRecord {
                                id: "root".into(),
                                path: "root.txt".into(),
                                branch: "topic".into(),
                                line: line_id.to_string(),
                                parents: vec![root_id],
                                ancestor: None,
                                dependencies: BTreeSet::new(),
                                blob: None,
                            };
                            let mut c2 = c1.clone();
                            c2.path = "root2.txt".into();
                            if let (Ok(b1), Ok(b2)) = (encode_record(&c1), encode_record(&c2)) {
                                let id1 = ObjectId::of(&b1);
                                let id2 = ObjectId::of(&b2);
                                push_json(&mut wire, &serde_json::json!({ "Offer": id1 }));
                                push_frame(&mut wire, &b1);
                                push_json(&mut wire, &serde_json::json!({ "Offer": id2 }));
                                push_frame(&mut wire, &b2);
                                let mut parents = vec![id1, id2];
                                parents.sort();
                                c1.parents = parents;
                                c1.ancestor = Some(root_id);
                                if let Ok(bm) = encode_record(&c1) {
                                    let idm = ObjectId::of(&bm);
                                    push_json(&mut wire, &serde_json::json!({ "Offer": idm }));
                                    push_frame(&mut wire, &bm);
                                }
                            }
                        }
                    }
                    _ => {
                        // Reverse-order attack: OfferBranch referencing an unarrived record, then Offer that record
                        let tag = rest.get(i).copied().unwrap_or(0);
                        i = i.saturating_add(1);
                        let unarrived = WireFuzzRecord {
                            id: "stream_x".into(),
                            path: format!("x{tag}.txt"),
                            branch: MAIN.into(),
                            line: MAIN.into(),
                            parents: Vec::new(),
                            ancestor: None,
                            dependencies: BTreeSet::new(),
                            blob: None,
                        };
                        if let Ok(ubytes) = encode_record(&unarrived) {
                            let uid = ObjectId::of(&ubytes);
                            if let Ok(poison) = BranchManifest::new_with(
                                "rev_br",
                                BTreeMap::from([("stream_y".into(), uid)]),
                                &mut evidence_ledger::SeededEntropy::new(u64::from(tag)),
                            ) {
                                push_json(&mut wire, &serde_json::json!({ "OfferBranch": poison }));
                            }
                            push_json(&mut wire, &serde_json::json!({ "Offer": uid }));
                            push_frame(&mut wire, &ubytes);
                        }
                    }
                }
            }
            let mut stream = FuzzStream {
                input: Cursor::new(wire),
            };
            let _ = server.handle_stream(&mut stream, &PeerIdentity::loopback());
        }
        // Mode 2: client-side Peer::from_stream consuming adversarial server reply frames
        _ => {
            let mut replies = Vec::new();
            if (mode & 8) != 0 {
                // Prepend valid Reply::Ready so Peer::from_stream enters RPC parsers!
                push_json(&mut replies, &serde_json::json!("Ready"));
            }
            if (mode & 16) != 0 {
                // Structure-aware adversarial server sequence: emits valid JSON Reply::Ready
                // for Scope, followed by fuzz-driven Reply::Range / Reply::Found / Reply::Branches
                // frames so `RangeReconciler` and `Client::fetch` execute deep multi-step loops!
                push_json(&mut replies, &serde_json::json!("Ready"));
                let mut cursor = rest;
                for _ in 0..32 {
                    let Some((&tag, tail)) = cursor.split_first() else {
                        break;
                    };
                    cursor = tail;
                    match tag % 5 {
                        0 => {
                            let count = usize::from(cursor.first().copied().unwrap_or(0));
                            if !cursor.is_empty() {
                                cursor = &cursor[1..];
                            }
                            let fp = ObjectId::of(&[tag, count as u8]);
                            push_json(
                                &mut replies,
                                &serde_json::json!({
                                    "Range": {
                                        "count": count,
                                        "fingerprint": fp,
                                        "ids": null
                                    }
                                }),
                            );
                        }
                        1 => {
                            let n = usize::from(cursor.first().copied().unwrap_or(0) % 4);
                            if !cursor.is_empty() {
                                cursor = &cursor[1..];
                            }
                            let ids: Vec<ObjectId> = (0..n)
                                .map(|i| {
                                    if i == 0 {
                                        root_id
                                    } else {
                                        ObjectId::of(&[tag, i as u8])
                                    }
                                })
                                .collect();
                            let fp = ObjectId::of(&[tag, n as u8]);
                            push_json(
                                &mut replies,
                                &serde_json::json!({
                                    "Range": {
                                        "count": n,
                                        "fingerprint": fp,
                                        "ids": ids
                                    }
                                }),
                            );
                        }
                        2 => {
                            if let Ok(Some(rec)) = store.record(root_id)
                                && let Ok(root_bytes) = encode_record(&rec)
                            {
                                push_json(&mut replies, &serde_json::json!("Found"));
                                push_frame(&mut replies, &root_bytes);
                            }
                        }
                        3 => {
                            let mut seed = BTreeMap::new();
                            if (tag & 1) != 0 {
                                seed.insert("doc".to_owned(), root_id);
                            }
                            if let Ok(m) = BranchManifest::new_with(
                                "b",
                                seed,
                                &mut evidence_ledger::SeededEntropy::new(u64::from(tag) + 1),
                            ) {
                                push_json(&mut replies, &serde_json::json!({ "Branches": [m] }));
                            }
                        }
                        _ => {
                            push_json(&mut replies, &serde_json::json!("Missing"));
                        }
                    }
                }
            } else {
                replies.extend_from_slice(rest);
            }
            let stream = FuzzStream {
                input: Cursor::new(replies),
            };
            if let Ok(mut peer) = Peer::<WireFuzzRecord>::from_stream(stream) {
                match (mode >> 5) % 4 {
                    0 => {
                        let branch = if (mode & 4) != 0 { "b" } else { MAIN };
                        let _ = peer.fetch(branch, None, &History::new());
                    }
                    1 => {
                        let _ = peer.get(Part {
                            visibility: Visibility::Public,
                            manifest: true,
                            id: blob_id,
                        });
                    }
                    2 => {
                        let _ = peer.offer(root_id, &store);
                    }
                    _ => {
                        if let Ok(m) = BranchManifest::new_with(
                            "b",
                            BTreeMap::new(),
                            &mut evidence_ledger::SeededEntropy::new(1),
                        ) {
                            let _ = peer.offer_branch(&m);
                        }
                    }
                }
            }
        }
    }

    // No matter what wire bytes arrived, the server store must remain completely valid!
    assert!(store.verify_records().is_ok());
});
