//! Ledger binary, canonical JSON, record, branch manifest, grant, EVPTREE1, chunk manifest,
//! encrypted stream, and transport policy parsers must never panic on arbitrary input and must
//! satisfy canonical round-trip invariants.
#![no_main]

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read as _};
use std::str::FromStr as _;

use evidence_ledger::confidentiality::{
    open_grant, ConfidentialGrant, Envelope, GrantAccess, GrantKeySource, ScopedKey,
};
use evidence_ledger::objects::{ChunkStore, EncryptionKey, ObjectKind, Tree};
use evidence_ledger::transport::Policy;
use evidence_ledger::{
    decode_record, encode_record, BranchManifest, ObjectId, ObjectRoot, Record, RecordLinks,
    SeededEntropy, SharedObjects, Visibility,
};
use libfuzzer_sys::fuzz_target;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FuzzRecord {
    id: String,
    path: String,
    branch: String,
    line: String,
    parents: Vec<ObjectId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ancestor: Option<ObjectId>,
    dependencies: BTreeSet<String>,
    #[serde(default)]
    body: String,
}

impl Record for FuzzRecord {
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
}

fuzz_target!(|data: &[u8]| {
    // 1. Canonical tree encoding bijection: decode(b) == Ok(t) => t.encode() == b
    if let Ok(tree) = Tree::decode(data) {
        let reencoded = tree.encode();
        assert_eq!(reencoded, data);
        assert_eq!(Tree::decode(&reencoded).ok(), Some(tree));
    }

    // 2. Encrypted stream (EVOBJ001) & sealed metadata authentication
    let key = EncryptionKey::new(Zeroizing::new([0x42; 32]));
    let mut out = Vec::new();
    let _ = key.decrypt_object(data, &mut out, b"blob");
    let _ = key.open(b"ctx", data);

    // 3. Record canonical decoding bijection
    let id = ObjectId::of(data);
    if let Ok(rec) = decode_record::<FuzzRecord>(id, data) {
        assert_eq!(encode_record(&rec).ok().as_deref(), Some(data));
    }

    // 4. UTF-8 structured parsers: ObjectId, Policy ACLs, RFC 8785 JSON, BranchManifest, Grant, Envelope
    if let Ok(text) = std::str::from_utf8(data) {
        if let Ok(parsed_id) = ObjectId::from_str(text) {
            assert_eq!(parsed_id.to_string(), text);
        }
        if let Ok(policy) = Policy::new(
            true,
            BTreeMap::from([(text.to_owned(), vec![text.to_owned()])]),
            None,
            None,
        ) {
            let _ = policy.with_read_allow(&[text.to_owned()]);
        }
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(text) {
            let _ = evidence_ledger::canonical_json(&val);
        }
        if let Ok(manifest) = serde_json::from_str::<BranchManifest>(text) {
            let _ = manifest.line();
        }
        let _ = serde_json::from_str::<(ObjectId, BranchManifest)>(text);
        if let Ok(grant) = serde_json::from_str::<ConfidentialGrant>(text) {
            let rt = serde_json::to_vec(&grant).unwrap();
            let _: ConfidentialGrant = serde_json::from_slice(&rt).unwrap();
        }
        if let Ok(env) = serde_json::from_str::<Envelope>(text) {
            let _ = env.open::<serde_json::Value>(&key, &serde_json::json!({}));
        }
    }

    // 5. Pure in-memory ChunkStore manifest + full ChunkReader streaming verification
    let store = ChunkStore::in_memory();
    if store.import_part(true, &id, data).is_ok()
        && let Ok(mut reader) = store.open(&id)
    {
        let mut sink = Vec::new();
        let _ = reader.read_to_end(&mut sink);
    }

    // 6. Pure in-memory EVPTREE1 shared public tree & EVGRNT01 grant stream parsers
    let shared = SharedObjects::in_memory();
    if let Ok(pub_manifest) = shared.put(Visibility::Public, data) {
        let _ = shared.verify_roots([ObjectRoot::public(pub_manifest, ObjectKind::Tree)]);
        let _ = shared.verify_snapshots([(ObjectKind::Tree, pub_manifest)]);

        // Seed a structured EVPTREE1 referencing real child blobs/symlinks so traversal
        // enters `read_tree`, `EntryKind::Symlink` target checks, and symlink chain validation
        // instead of stopping at the first `NotFound`.
        let child_bytes = &data[..data.len().min(128)];
        if let Ok(child_manifest) = shared.put(Visibility::Public, child_bytes) {
            let child_id = ObjectId::of(child_bytes);
            let kind_tag: u8 = match data.first().copied().unwrap_or(0) % 4 {
                0 => 0, // File
                1 => 1, // Executable
                2 => 2, // Tree
                _ => 3, // Symlink
            };
            let name = match data.get(1).copied().unwrap_or(0) % 3 {
                0 => b"entry".as_slice(),
                1 => b"link".as_slice(),
                _ => &data[..data.len().min(16)],
            };
            let mut evptree = Vec::with_capacity(8 + 1 + 2 + name.len() + 64);
            evptree.extend_from_slice(b"EVPTREE1");
            evptree.push(kind_tag);
            evptree.extend_from_slice(&(name.len() as u16).to_be_bytes());
            evptree.extend_from_slice(name);
            evptree.extend_from_slice(child_id.as_bytes());
            evptree.extend_from_slice(child_manifest.as_bytes());
            if let Ok(struct_manifest) = shared.put(Visibility::Public, evptree.as_slice()) {
                let _ =
                    shared.verify_roots([ObjectRoot::public(struct_manifest, ObjectKind::Tree)]);
                let _ = shared.verify_snapshots([(ObjectKind::Tree, struct_manifest)]);
            }
        }
    }
    if let Ok(scoped) = ScopedKey::grant_body(&key) {
        // 6a. Raw unencrypted bytes (exercises EVOBJ001 decrypt failure paths)
        if let Ok(conf_manifest) = shared.put(Visibility::Confidential, data) {
            let grant_pk = ConfidentialGrant {
                object: conf_manifest,
                access: GrantAccess::ProjectKey { key: scoped.id() },
            };
            let mut body_out = Vec::new();
            let _ = open_grant(
                &shared,
                "fuzz",
                &grant_pk,
                GrantKeySource::ProjectKey(&key),
                &mut body_out,
            );
            let inputs = vec!["dep".to_owned()];
            let dep_digest = [0x11u8; 32];
            let grant_poss = ConfidentialGrant {
                object: conf_manifest,
                access: GrantAccess::Possession {
                    inputs: inputs.clone(),
                },
            };
            let mut poss_out = Vec::new();
            let _ = open_grant(
                &shared,
                "fuzz",
                &grant_poss,
                GrantKeySource::Possession {
                    inputs: &inputs,
                    dependency_digest: &dep_digest,
                },
                &mut poss_out,
            );
        }

        // 6b. Authenticated ciphertext wrapping arbitrary fuzz plaintext so the fuzzer
        //     passes XChaCha20-Poly1305 AEAD and directly exercises post-decrypt EVGRNT01
        //     magic, u64 metadata-length bounds, truncation, and body streaming!
        let access = GrantAccess::ProjectKey { key: scoped.id() };
        if let Ok(val) = serde_json::to_value(("ledger-grant/v1", "fuzz", &access))
            && let Ok(aad) = evidence_ledger::canonical_json(&val)
        {
            for prepend_magic in [false, true] {
                let mut payload = Vec::with_capacity(data.len() + 8);
                if prepend_magic {
                    payload.extend_from_slice(b"EVGRNT01");
                }
                payload.extend_from_slice(data);
                let mut entropy = SeededEntropy::new(0x5eed);
                if let Ok(enc_manifest) = shared.write_stream(Visibility::Confidential, |w| {
                    scoped
                        .as_encryption_key()
                        .encrypt_object_with(&mut entropy, Cursor::new(&payload), w, &aad)
                        .map(|_| ())
                        .map_err(|e| evidence_ledger::Error::io("fuzz-grant", e))
                }) {
                    let grant = ConfidentialGrant {
                        object: enc_manifest,
                        access: access.clone(),
                    };
                    let mut body_out = Vec::new();
                    let _ = open_grant(
                        &shared,
                        "fuzz",
                        &grant,
                        GrantKeySource::ProjectKey(&key),
                        &mut body_out,
                    );
                }
            }
        }
    }
});
