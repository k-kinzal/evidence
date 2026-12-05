//! Ledger binary, canonical JSON, chunk manifest, encrypted stream, and config parsers
//! must never panic on arbitrary input.
#![no_main]

use evidence_ledger::objects::{ChunkStore, EncryptionKey, Tree};
use libfuzzer_sys::fuzz_target;
use zeroize::Zeroizing;

fuzz_target!(|data: &[u8]| {
    // 1. Canonical tree encoding parser
    if let Ok(tree) = Tree::decode(data) {
        let reencoded = tree.encode();
        assert_eq!(Tree::decode(&reencoded).ok(), Some(tree));
    }

    // 2. Encrypted stream (EVOBJ001) authentication & header framing
    let key = EncryptionKey::new(Zeroizing::new([0x42; 32]));
    let mut out = Vec::new();
    let _ = key.decrypt_object(data, &mut out, b"blob");

    // 3. Config TOML and RFC 8785 canonical JSON
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = toml::from_str::<evidence::format::Config>(text);
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(text) {
            let _ = evidence_ledger::canonical_json(&val);
        }
    }

    // 4. ChunkStore manifest validation (in-memory temp dir only when header prefix matches)
    if data.starts_with(b"EVCHNK01") {
        if let Ok(dir) = tempfile::tempdir() {
            let store = ChunkStore::new(dir.path().join("objects"), dir.path().join("tmp"));
            let id = evidence_ledger::ObjectId::of(data);
            if store.import_part(true, &id, data).is_ok() {
                let _ = store.open(&id);
            }
        }
    }
});
