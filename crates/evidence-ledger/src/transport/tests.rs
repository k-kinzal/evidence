#![allow(clippy::unwrap_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io;
use std::net::TcpListener;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::*;
use crate::Visibility;
use crate::test_record::TestRecord;

#[derive(Default)]
struct DaemonConfig {
    receive: bool,
    read: Vec<String>,
    write: BTreeMap<String, Vec<String>>,
    push_bytes: Option<u64>,
    peer_bytes: Option<u64>,
}

fn policy_for(config: DaemonConfig) -> Result<Policy> {
    let policy = Policy::new(
        config.receive,
        config.write,
        config.push_bytes,
        config.peer_bytes,
    )?;
    if config.read.is_empty() {
        Ok(policy)
    } else {
        policy.with_read_allow(&config.read)
    }
}

fn policy() -> Policy {
    policy_for(DaemonConfig {
        receive: true,
        write: BTreeMap::from([("main".into(), vec!["127.0.0.0/8".into()])]),
        ..DaemonConfig::default()
    })
    .unwrap()
}

fn server(root: &Path, policy: Policy) -> Server<TestRecord> {
    Server {
        store: Ledger::at(root),
        policy,
        usage: Mutex::new(HashMap::new()),
        inventory: Mutex::new(None),
    }
}

fn exchange<T>(server: &Server<TestRecord>, client: impl FnOnce(&str) -> T) -> T {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = listener.local_addr().unwrap().to_string();
    std::thread::scope(|scope| {
        let serving = scope.spawn(|| {
            let deadline = Instant::now() + Duration::from_secs(5);
            let (mut stream, origin) = loop {
                match listener.accept() {
                    Ok(conn) => break conn,
                    Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                        assert!(Instant::now() < deadline, "client never connected");
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    Err(err) => panic!("accept failed: {err}"),
                }
            };
            stream.set_nonblocking(false).unwrap();
            let peer = PeerIdentity {
                ip: origin.ip(),
                cert: None,
            };
            if let Err(error) = server.handle(&mut stream, &peer) {
                send(&mut stream, &Reply::Error(error.to_string())).unwrap();
            }
        });
        let result = client(&url);
        serving.join().unwrap();
        result
    })
}

fn notes() -> TestRecord {
    TestRecord::new("notes", "wiki/notes.md.test")
}

#[test]
fn in_memory_peer_synchronizes_records_without_disk_io() {
    let origin = Ledger::<TestRecord>::in_memory();
    let remote = Ledger::<TestRecord>::in_memory();
    let record = notes();
    let id = origin.save(&record).unwrap();

    let mut peer = Peer::memory(remote.clone());
    let report = peer.offer(id, &origin).unwrap();
    assert!(report.added);
    assert!(report.complete);
    let fetched = peer.fetch("main", None, &History::new()).unwrap();
    assert_eq!(*fetched, BTreeMap::from([(id, record.clone())]));
    assert_eq!(remote.record(id).unwrap(), Some(record));
}

#[test]
fn in_memory_peer_synchronizes_records_and_objects() {
    let src_dir = tempfile::tempdir().unwrap();
    let dst_dir = tempfile::tempdir().unwrap();
    let origin = Ledger::<TestRecord>::in_memory()
        .with_objects(crate::SharedObjects::at(src_dir.path().join("objects")));
    let remote = Ledger::<TestRecord>::in_memory()
        .with_objects(crate::SharedObjects::at(dst_dir.path().join("objects")));
    let contents = b"In-memory peer object payload.\n";
    let object = origin
        .object_store()
        .put(Visibility::Public, &contents[..])
        .unwrap();
    let mut record = notes();
    record.object = Some(object);
    let id = origin.save(&record).unwrap();
    let chunk = Part {
        visibility: Visibility::Public,
        manifest: false,
        id: ObjectId::of(contents),
    };

    let mut peer = Peer::memory(remote.clone());
    assert!(peer.get(chunk).unwrap().is_none());
    let report = peer.offer(id, &origin).unwrap();
    assert!(report.added);
    assert!(report.complete);
    assert_eq!(report.objects, 2);
    assert_eq!(
        peer.get(chunk).unwrap().as_deref(),
        Some(contents.as_slice())
    );
    let mut restored = Vec::new();
    std::io::Read::read_to_end(
        &mut remote
            .object_store()
            .open(Visibility::Public, &object)
            .unwrap(),
        &mut restored,
    )
    .unwrap();
    assert_eq!(restored, contents);
}

#[test]
fn tcp_push_transfers_records_and_objects_once_and_fetch_recovers_them() {
    let source = tempfile::tempdir().unwrap();
    let destination = tempfile::tempdir().unwrap();
    let origin = Ledger::at(source.path());
    let server = server(destination.path(), policy());
    let contents = b"Evidence sent over the wire.\n";
    let origin_objects = origin.object_store();
    let object = origin_objects
        .put(Visibility::Public, &contents[..])
        .unwrap();
    let mut record = notes();
    record.object = Some(object);
    let id = origin.save(&record).unwrap();
    let chunk = Part {
        visibility: Visibility::Public,
        manifest: false,
        id: ObjectId::of(contents),
    };
    exchange(&server, |url| {
        let mut peer = Peer::<TestRecord>::tcp(url).unwrap();
        assert!(peer.get(chunk).unwrap().is_none());
        assert!(
            peer.fetch("main", None, &History::new())
                .unwrap()
                .is_empty()
        );
        let report = peer.offer(id, &origin).unwrap();
        assert!(report.added);
        assert!(report.complete);
        assert_eq!(report.objects, 2);
        assert_eq!(
            peer.get(chunk).unwrap().as_deref(),
            Some(contents.as_slice())
        );
        let report = peer.offer(id, &origin).unwrap();
        assert!(!report.added);
        assert!(report.complete);
        assert_eq!(report.objects, 0);
        let fetched = peer.fetch("main", None, &History::new()).unwrap();
        assert_eq!(*fetched, BTreeMap::from([(id, record.clone())]));
        assert_eq!(peer.fetch("main", None, &fetched).unwrap(), fetched);
        let targets = BTreeSet::from(["wiki".to_owned()]);
        assert_eq!(
            peer.fetch("main", Some(&targets), &History::new()).unwrap(),
            fetched
        );
        let targets = BTreeSet::from(["other".to_owned()]);
        assert!(
            peer.fetch("main", Some(&targets), &fetched)
                .unwrap()
                .is_empty()
        );
    });
    assert_eq!(server.store.record(id).unwrap(), Some(record));
    assert_eq!(
        server.store.object_store().read(chunk).unwrap().as_deref(),
        Some(contents.as_slice())
    );
    let charged =
        std::fs::read_to_string(server.store.root().join("local").join("daemon/127.0.0.1"))
            .unwrap()
            .parse::<usize>()
            .unwrap();
    let manifest = origin_objects
        .read(Part {
            manifest: true,
            id: object,
            ..chunk
        })
        .unwrap()
        .unwrap();
    assert_eq!(
        charged,
        crate::encode_record(&origin.record(id).unwrap().unwrap())
            .unwrap()
            .len()
            + manifest.len()
            + contents.len()
    );
}

#[test]
fn tcp_fetch_descends_into_ranges_and_keeps_all_causal_predecessors() {
    let remote = tempfile::tempdir().unwrap();
    let server = server(remote.path(), policy());
    let mut record = notes();
    let mut expected = BTreeMap::new();
    for _ in 0..=64 {
        let id = server.store.save(&record).unwrap();
        expected.insert(id, record.clone());
        record.parents = vec![id];
    }
    exchange(&server, |url| {
        let mut peer = Peer::<TestRecord>::tcp(url).unwrap();
        let fetched = peer.fetch("main", None, &History::new()).unwrap();
        assert_eq!(fetched.len(), 65);
        assert_eq!(*fetched, expected);
        assert!(peer.fetch("other", None, &fetched).unwrap().is_empty());
    });
}

#[test]
fn tcp_policy_refusals_leave_no_new_record() {
    let source = tempfile::tempdir().unwrap();
    let origin = Ledger::at(source.path());
    let record = notes();
    let id = origin.save(&record).unwrap();
    for (config, message) in [
        (DaemonConfig::default(), "read-only"),
        (
            DaemonConfig {
                receive: true,
                write: BTreeMap::from([("main".into(), vec!["192.0.2.0/24".into()])]),
                ..DaemonConfig::default()
            },
            "is denied",
        ),
        (
            DaemonConfig {
                receive: true,
                write: BTreeMap::from([("*".into(), vec!["127.0.0.1".into()])]),
                push_bytes: Some(1),
                ..DaemonConfig::default()
            },
            "push size limit exceeded",
        ),
    ] {
        let remote = tempfile::tempdir().unwrap();
        let server = server(remote.path(), policy_for(config).unwrap());
        exchange(&server, |url| {
            let mut peer = Peer::<TestRecord>::tcp(url).unwrap();
            let err = peer.offer(id, &origin).unwrap_err();
            assert!(err.to_string().contains(message), "{err}");
        });
        assert!(server.store.record(id).unwrap().is_none());
    }
}

#[test]
fn principal_rules_match_cert_fingerprints_loopback_and_cidr_with_branch_precedence() {
    let cert_a = ObjectId::of(b"peer-cert-a");
    let cert_b = ObjectId::of(b"peer-cert-b");
    let policy = policy_for(DaemonConfig {
        receive: true,
        read: vec!["loopback".into(), cert_a.to_string()],
        write: BTreeMap::from([
            (
                "main".into(),
                vec![
                    cert_a.to_string(),
                    "192.0.2.128/25".into(),
                    "2001:db8::/32".into(),
                ],
            ),
            ("*".into(), vec!["0.0.0.0/0".into()]),
        ]),
        ..DaemonConfig::default()
    })
    .unwrap();

    let cert_peer = PeerIdentity {
        ip: "198.51.100.1".parse().unwrap(),
        cert: Some(cert_a),
    };
    let other_cert_peer = PeerIdentity {
        ip: "198.51.100.1".parse().unwrap(),
        cert: Some(cert_b),
    };
    let loopback_peer = PeerIdentity {
        ip: "127.0.0.1".parse().unwrap(),
        cert: None,
    };
    assert!(policy.allows_read(&cert_peer));
    assert!(policy.allows_read(&loopback_peer));
    assert!(!policy.allows_read(&other_cert_peer));
    assert!(policy.allows_write("main", &cert_peer));
    assert!(!policy.allows_write("main", &other_cert_peer));

    for (branch, ip, allowed) in [
        ("main", "192.0.2.128", true),
        ("main", "192.0.2.255", true),
        ("main", "192.0.2.127", false),
        ("main", "192.0.3.128", false),
        ("main", "2001:db8:abcd::1", true),
        ("main", "2001:db9::1", false),
        ("other", "192.0.2.127", true),
        ("other", "::1", false),
    ] {
        let peer = PeerIdentity {
            ip: ip.parse().unwrap(),
            cert: None,
        };
        assert_eq!(
            policy.allows_write(branch, &peer),
            allowed,
            "{branch}: {ip}"
        );
    }
    for (branch, ip) in [
        ("x/y", "127.0.0.1"),
        ("main", "not-an-ip"),
        ("main", "127.0.0.1/33"),
        ("main", "2001:db8::/129"),
        ("main", "127.0.0.1/no-prefix"),
        ("main", "sha256:not-hex"),
    ] {
        let err = policy_for(DaemonConfig {
            write: BTreeMap::from([(branch.into(), vec![ip.into()])]),
            ..DaemonConfig::default()
        })
        .unwrap_err();
        assert!(matches!(err, Error::Config(_)), "{err}");
    }
}

#[test]
fn frame_encoding_uses_big_endian_lengths_and_distinguishes_eof_from_truncation() {
    let mut encoded = Vec::new();
    send_bytes(&mut encoded, b"wiki").unwrap();
    assert_eq!(encoded, b"\0\0\0\x04wiki");
    let mut stream = encoded.as_slice();
    assert_eq!(frame(&mut stream, 4).unwrap(), Some(b"wiki".to_vec()));
    assert_eq!(frame(&mut stream, 4).unwrap(), None);
    assert!(matches!(
        frame(&mut encoded.as_slice(), 3),
        Err(Error::Invalid(_))
    ));
    assert_eq!(
        frame(&mut b"\0\0\0\0".as_slice(), 0).unwrap(),
        Some(Vec::new())
    );
    for mut truncated in [&encoded[..2], &encoded[..7]] {
        assert!(matches!(frame(&mut truncated, 4), Err(Error::Io { .. })));
    }
}

#[test]
fn peer_frames_accept_sixteen_mebibytes_and_reject_an_extra_byte() {
    const LIMIT: usize = 16 * 1024 * 1024;
    let mut message = "x".repeat(LIMIT - 2);
    let mut encoded = Vec::new();
    send(&mut encoded, &message).unwrap();
    assert_eq!(encoded.len(), LIMIT + 4);
    assert_eq!(&encoded[..4], &[1, 0, 0, 0]);
    let mut wire = encoded.as_slice();
    let decoded: String = receive(&mut wire).unwrap();
    assert!(wire.is_empty());
    assert!(decoded == message);

    message.push('x');
    let mut rejected = Vec::new();
    assert!(
        matches!(send(&mut rejected, &message), Err(Error::Invalid(message))
        if message == "invalid peer protocol message")
    );
    assert!(rejected.is_empty());

    let mut oversized_header = [1, 0, 0, 1].as_slice();
    assert!(
        matches!(receive::<String>(&mut oversized_header), Err(Error::Invalid(message))
        if message == "invalid peer protocol message")
    );
}

#[test]
fn daemon_usage_enforces_connection_and_persisted_per_principal_limits() {
    let dir = tempfile::tempdir().unwrap();
    let open = || {
        server(
            dir.path(),
            policy_for(DaemonConfig {
                push_bytes: Some(10),
                peer_bytes: Some(7),
                ..DaemonConfig::default()
            })
            .unwrap(),
        )
    };
    let peer_a = PeerIdentity {
        ip: "127.0.0.1".parse().unwrap(),
        cert: None,
    };
    let peer_b = PeerIdentity {
        ip: "127.0.0.2".parse().unwrap(),
        cert: None,
    };
    let live = open();
    let usage = live.store.root().join("local").join("daemon/127.0.0.1");
    let other_usage = live.store.root().join("local").join("daemon/127.0.0.2");
    let mut remaining = live.policy.push_bytes;
    live.charge(&peer_a, &mut remaining, 4).unwrap();
    assert_eq!(remaining, 6);
    assert_eq!(std::fs::read_to_string(&usage).unwrap(), "4");
    for (peer, size) in [(&peer_b, 7), (&peer_a, 4)] {
        let error = live.charge(peer, &mut remaining, size).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("daemon push size limit exceeded"),
            "{error}"
        );
        assert_eq!(remaining, 6);
        assert_eq!(std::fs::read_to_string(&usage).unwrap(), "4");
    }
    assert!(!other_usage.exists());

    let restarted = open();
    let mut remaining = restarted.policy.push_bytes;
    restarted.charge(&peer_a, &mut remaining, 3).unwrap();
    assert_eq!(remaining, 7);
    assert_eq!(std::fs::read_to_string(&usage).unwrap(), "7");
    assert!(restarted.charge(&peer_a, &mut remaining, 1).is_err());
    restarted.charge(&peer_b, &mut remaining, 7).unwrap();
    assert_eq!(remaining, 0);
    assert_eq!(std::fs::read_to_string(&other_usage).unwrap(), "7");

    std::fs::write(&usage, b"invalid total").unwrap();
    let mut new_budget = 10;
    let error = open().charge(&peer_a, &mut new_budget, 1).unwrap_err();
    assert!(error.to_string().contains("peer protocol"), "{error}");
    assert_eq!(new_budget, 10);
    assert_eq!(std::fs::read_to_string(&usage).unwrap(), "invalid total");
}

#[test]
fn repeated_file_fetch_checks_existing_receipts() {
    let source = tempfile::tempdir().unwrap();
    let destination = tempfile::tempdir().unwrap();
    let origin = Ledger::at(source.path());
    let local = Ledger::at(destination.path());
    let id = origin.save(&notes()).unwrap();
    let mut peer = Peer::local(origin);
    let mut history = local.records().unwrap();
    let fetch = |peer: &mut Peer<TestRecord>, history: &mut History<TestRecord>| {
        peer.fetch_into(
            &local,
            &crate::journal::Journal::at(local.root()),
            history,
            "origin",
            "main",
            None,
        )
    };
    assert_eq!(fetch(&mut peer, &mut history).unwrap(), 1);
    assert_eq!(fetch(&mut peer, &mut history).unwrap(), 0);
    let receipt = local
        .root()
        .join("local/receipts/origin")
        .join(&id.to_hex()[..2])
        .join(&id.to_hex()[2..]);
    std::fs::write(receipt, b"invalid").unwrap();
    assert!(fetch(&mut peer, &mut history).is_err());
}

#[test]
fn tls_identity_rejects_partial_configuration() {
    let err = tls::Identity::from_optional_paths(
        Some("ca.pem".into()),
        None,
        None,
        "set CA, CERT and KEY together",
    )
    .expect_err("partial TLS env must fail");
    assert!(
        err.to_string().contains("set CA, CERT and KEY together"),
        "{err}"
    );
    assert!(
        tls::Identity::from_optional_paths(None, None, None, "unused")
            .unwrap()
            .is_none()
    );
}

#[cfg(unix)]
#[test]
fn tls_mtls_handshake_enforces_ca_and_certificate_fingerprint_acl() {
    use rustls::pki_types::pem::PemObject as _;
    use std::process::Command;

    if Command::new("openssl").arg("version").output().is_err() {
        return;
    }
    let pki = tempfile::tempdir().unwrap();
    let run_ssl = |args: &[&str]| {
        let out = Command::new("openssl")
            .args(args)
            .current_dir(pki.path())
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "openssl {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    let ext = pki.path().join("server.ext");
    std::fs::write(&ext, "subjectAltName=IP:127.0.0.1,DNS:localhost\n").unwrap();
    run_ssl(&[
        "req",
        "-x509",
        "-newkey",
        "ec",
        "-pkeyopt",
        "ec_paramgen_curve:prime256v1",
        "-nodes",
        "-keyout",
        "ca.key",
        "-out",
        "ca.crt",
        "-days",
        "1",
        "-subj",
        "/CN=TestCA",
    ]);
    run_ssl(&[
        "req",
        "-newkey",
        "ec",
        "-pkeyopt",
        "ec_paramgen_curve:prime256v1",
        "-nodes",
        "-keyout",
        "server.key",
        "-out",
        "server.csr",
        "-subj",
        "/CN=localhost",
    ]);
    run_ssl(&[
        "x509",
        "-req",
        "-in",
        "server.csr",
        "-CA",
        "ca.crt",
        "-CAkey",
        "ca.key",
        "-CAcreateserial",
        "-out",
        "server.crt",
        "-days",
        "1",
        "-extfile",
        "server.ext",
    ]);
    for name in ["client-ok", "client-denied"] {
        run_ssl(&[
            "req",
            "-newkey",
            "ec",
            "-pkeyopt",
            "ec_paramgen_curve:prime256v1",
            "-nodes",
            "-keyout",
            &format!("{name}.key"),
            "-out",
            &format!("{name}.csr"),
            "-subj",
            &format!("/CN={name}"),
        ]);
        run_ssl(&[
            "x509",
            "-req",
            "-in",
            &format!("{name}.csr"),
            "-CA",
            "ca.crt",
            "-CAkey",
            "ca.key",
            "-CAcreateserial",
            "-out",
            &format!("{name}.crt"),
            "-days",
            "1",
        ]);
    }
    run_ssl(&[
        "req",
        "-x509",
        "-newkey",
        "ec",
        "-pkeyopt",
        "ec_paramgen_curve:prime256v1",
        "-nodes",
        "-keyout",
        "rogue-ca.key",
        "-out",
        "rogue-ca.crt",
        "-days",
        "1",
        "-subj",
        "/CN=RogueCA",
    ]);
    run_ssl(&[
        "req",
        "-newkey",
        "ec",
        "-pkeyopt",
        "ec_paramgen_curve:prime256v1",
        "-nodes",
        "-keyout",
        "rogue.key",
        "-out",
        "rogue.csr",
        "-subj",
        "/CN=rogue",
    ]);
    run_ssl(&[
        "x509",
        "-req",
        "-in",
        "rogue.csr",
        "-CA",
        "rogue-ca.crt",
        "-CAkey",
        "rogue-ca.key",
        "-CAcreateserial",
        "-out",
        "rogue.crt",
        "-days",
        "1",
    ]);

    let ca = pki.path().join("ca.crt");
    let client_ok_der =
        rustls::pki_types::CertificateDer::from_pem_file(pki.path().join("client-ok.crt")).unwrap();
    let ok_fp = ObjectId::of(client_ok_der.as_ref());

    let srv_cfg = tls::Identity::from_paths(
        &ca,
        &pki.path().join("server.crt"),
        &pki.path().join("server.key"),
    )
    .unwrap()
    .server()
    .unwrap();
    let ok_cfg = tls::Identity::from_paths(
        &ca,
        &pki.path().join("client-ok.crt"),
        &pki.path().join("client-ok.key"),
    )
    .unwrap()
    .client()
    .unwrap();
    let denied_cfg = tls::Identity::from_paths(
        &ca,
        &pki.path().join("client-denied.crt"),
        &pki.path().join("client-denied.key"),
    )
    .unwrap()
    .client()
    .unwrap();
    let rogue_cfg = tls::Identity::from_paths(
        &ca,
        &pki.path().join("rogue.crt"),
        &pki.path().join("rogue.key"),
    )
    .unwrap()
    .client()
    .unwrap();

    let src = tempfile::tempdir().unwrap();
    let dst = tempfile::tempdir().unwrap();
    let origin = Ledger::<TestRecord>::at(src.path());
    let record = notes();
    let id = origin.save(&record).unwrap();

    let pol = policy_for(DaemonConfig {
        receive: true,
        write: BTreeMap::from([("main".into(), vec![ok_fp.to_string()])]),
        ..DaemonConfig::default()
    })
    .unwrap();
    let srv = server(dst.path(), pol);

    let run_mtls =
        |client_cfg: std::sync::Arc<rustls::ClientConfig>,
         target_id: ObjectId,
         action: fn(&mut Peer<TestRecord>, ObjectId, &Ledger<TestRecord>) -> Result<()>,
         expect_handshake_err: bool| {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let srv_cfg = srv_cfg.clone();
            std::thread::scope(|scope| {
                let h = scope.spawn(|| {
                    let (mut tcp, origin_addr) = listener.accept().unwrap();
                    let mut conn = rustls::ServerConnection::new(srv_cfg).unwrap();
                    if conn.complete_io(&mut tcp).is_err() {
                        return;
                    }
                    let peer_id = PeerIdentity {
                        ip: origin_addr.ip(),
                        cert: tls::peer_fingerprint(&conn),
                    };
                    let mut stream = rustls::Stream::new(&mut conn, &mut tcp);
                    if let Err(err) = srv.handle(&mut stream, &peer_id) {
                        let _ = send(&mut stream, &Reply::Error(err.to_string()));
                    }
                });
                let tcp = std::net::TcpStream::connect(addr).unwrap();
                let server_name = rustls::pki_types::ServerName::try_from("localhost").unwrap();
                let conn = rustls::ClientConnection::new(client_cfg, server_name).unwrap();
                let mut stream = rustls::StreamOwned::new(conn, tcp);
                let res = if expect_handshake_err {
                    let mut buf = [0u8; 4];
                    std::io::Read::read_exact(&mut stream, &mut buf).map_err(network)
                } else {
                    let mut peer = Peer(
                        Connection::Tcp(Client {
                            stream: Box::new(stream),
                        }),
                        None,
                    );
                    let ready: Reply = receive(match &mut peer.0 {
                        Connection::Tcp(c) => &mut c.stream,
                        _ => unreachable!(),
                    })
                    .unwrap();
                    assert!(matches!(ready, Reply::Ready));
                    action(&mut peer, target_id, &origin)
                };
                h.join().unwrap();
                res
            })
        };

    run_mtls(
        ok_cfg,
        id,
        |peer, id, origin| {
            let report = peer.offer(id, origin)?;
            assert!(report.added && report.complete);
            let fetched = peer.fetch("main", None, &History::new())?;
            assert!(fetched.contains_key(&id));
            Ok(())
        },
        false,
    )
    .unwrap();

    let record2 = TestRecord::new("other", "other.md.test");
    let id2 = origin.save(&record2).unwrap();
    let denied_err = run_mtls(
        denied_cfg,
        id2,
        |peer, target_id, origin| {
            peer.offer(target_id, origin)?;
            Ok(())
        },
        false,
    )
    .unwrap_err();
    assert!(
        denied_err.to_string().contains("push to branch main"),
        "{denied_err}"
    );

    assert!(run_mtls(rogue_cfg, id, |_, _, _| Ok(()), true).is_err());
}
