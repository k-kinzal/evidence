#![allow(clippy::unwrap_used)]

use super::*;

#[test]
fn sealed_metadata_requires_the_original_context_and_secret_key() {
    let key = EncryptionKey::new(Zeroizing::new([42; 32]));
    let other = EncryptionKey::new(Zeroizing::new([43; 32]));
    let context = b"evidence-state";
    let payload = b"opaque project metadata";
    let mut sealed = key.seal(context, payload).unwrap();
    assert_eq!(sealed.len(), 24 + payload.len() + 16);
    assert_ne!(sealed, key.seal(context, payload).unwrap());
    assert_eq!(key.open(context, &sealed).unwrap().as_slice(), payload);
    for error in [
        key.open(b"other-state", &sealed).unwrap_err(),
        other.open(context, &sealed).unwrap_err(),
        key.open(context, &sealed[..23]).unwrap_err(),
    ] {
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(error.to_string(), "encrypted object authentication failed");
    }
    sealed[24] ^= 1;
    assert_eq!(
        key.open(context, &sealed).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
}

#[test]
fn encrypted_stream_uses_the_published_frame_sizes_and_authenticates_the_header() {
    assert_eq!(CHUNK, 65_536);
    let key = EncryptionKey::new(Zeroizing::new([42; 32]));
    assert_eq!(format!("{key:?}"), "EncryptionKey { .. }");
    let context = b"chunk-format-v1";
    for (size, frames) in [(0, 1), (65_535, 1), (65_536, 2), (65_537, 2)] {
        let payload = vec![0x61; size];
        let expected_size = 8 + 20 + size + 16 * frames;
        let mut encoded = vec![0; expected_size];
        let mut output = io::Cursor::new(encoded.as_mut_slice());
        let digests = key
            .encrypt_object(payload.as_slice(), &mut output, context)
            .unwrap();
        assert_eq!(output.position(), expected_size as u64);
        assert_eq!(&encoded[..8], b"EVOBJ001");
        assert_eq!(digests, (ObjectId::of(&payload), ObjectId::of(&encoded)));

        let mut decoded = Vec::new();
        assert_eq!(
            key.decrypt_object(encoded.as_slice(), &mut decoded, context)
                .unwrap(),
            digests
        );
        assert_eq!(decoded, payload);
        encoded[0] ^= 1;
        let mut rejected = Vec::new();
        let error = key
            .decrypt_object(encoded.as_slice(), &mut rejected, context)
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(error.to_string(), "encrypted object authentication failed");
        assert!(rejected.is_empty());
    }
}

#[test]
fn encrypted_stream_propagates_file_read_errors_and_uses_fresh_nonces() {
    let key = EncryptionKey::new(Zeroizing::new([42; 32]));
    let context = b"chunk-format-v1";
    let dir = tempfile::tempdir().unwrap();
    let mut write_only = std::fs::File::create(dir.path().join("write-only")).unwrap();
    write_only.write_all(b"private bytes").unwrap();
    let read_error = write_only.read(&mut [0]).unwrap_err();
    let (done, result) = std::sync::mpsc::channel();
    let thread_key = key.clone();
    let worker = std::thread::spawn(move || {
        let mut encoded = Vec::new();
        let encrypted = thread_key.encrypt_object(write_only, &mut encoded, context);
        done.send((encrypted, encoded)).unwrap();
    });
    let completed = result.recv_timeout(std::time::Duration::from_secs(5));
    assert!(
        completed.is_ok(),
        "a terminal read error must not be retried indefinitely"
    );
    let (encrypted, encoded) = completed.unwrap();
    worker.join().unwrap();
    let error = encrypted.unwrap_err();
    assert_eq!(error.raw_os_error(), read_error.raw_os_error());
    assert_eq!(encoded.len(), 28);
    let mut rejected = Vec::new();
    assert_eq!(
        key.decrypt_object(encoded.as_slice(), &mut rejected, context)
            .unwrap_err()
            .kind(),
        io::ErrorKind::InvalidData
    );
    assert!(rejected.is_empty());

    let payload = b"private bytes";
    let plaintext = ObjectId::of(payload);
    let mut first = Vec::new();
    let mut second = Vec::new();
    let first_ids = key
        .encrypt_object(payload.as_slice(), &mut first, context)
        .unwrap();
    let second_ids = key
        .encrypt_object(payload.as_slice(), &mut second, context)
        .unwrap();
    assert_ne!(first[8..28], second[8..28]);
    assert_eq!(first_ids, (plaintext, ObjectId::of(&first)));
    assert_eq!(second_ids, (plaintext, ObjectId::of(&second)));
}
