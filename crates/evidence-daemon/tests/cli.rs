#![allow(clippy::unwrap_used)]

use std::io::{BufRead, BufReader, Read};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::time::Duration;

struct Daemon(Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start_daemon(directory: &Path) -> (Daemon, SocketAddr, TcpStream) {
    let mut daemon = Daemon(
        Command::new(env!("CARGO_BIN_EXE_evidence-daemon"))
            .arg("-C")
            .arg(directory)
            .args(["--listen", "127.0.0.1:0"])
            .env("EVIDENCE_CONFIG_DIR", directory.join(".test-config"))
            .env("EVIDENCE_LOG", "evidence_ledger=info")
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let stdout = daemon.0.stdout.take().unwrap();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some((_, address)) = line.split_once("listening on ")
                && let Ok(address) = address.trim().parse::<SocketAddr>()
            {
                let _ = send.send(address);
            }
        }
    });
    let timeout = Duration::from_secs(15);
    let addr = receive.recv_timeout(timeout).unwrap();
    let stream = TcpStream::connect_timeout(&addr, timeout).unwrap();
    (daemon, addr, stream)
}

fn run(directory: &Path, listen: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_evidence-daemon"))
        .arg("-C")
        .arg(directory)
        .args(["--listen", listen])
        .env("EVIDENCE_CONFIG_DIR", directory.join(".test-config"))
        .env_remove("EVIDENCE_LOG")
        .output()
        .unwrap()
}

#[test]
fn rejects_a_missing_directory_before_opening_a_listener() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("missing");
    let output = run(&path, "127.0.0.1:0");
    assert_eq!(output.status.code(), Some(1));
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains("missing"), "{error}");
    assert!(error.contains("NotFound"), "{error}");
}

#[test]
fn reports_the_bind_error_when_the_peer_address_is_in_use() {
    let dir = tempfile::tempdir().unwrap();
    let root = evidence::distributed::initialize_bare(dir.path()).unwrap();
    assert_eq!(root, dir.path().canonicalize().unwrap());
    assert_eq!(std::fs::read(root.join(".evidence/bare")).unwrap(), b"");
    assert!(root.join(".evidence/distributed/records").is_dir());
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let output = run(dir.path(), &listener.local_addr().unwrap().to_string());
    assert_eq!(output.status.code(), Some(1));
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains("TCP peer"), "{error}");
    assert!(error.contains("AddrInUse"), "{error}");
}

#[test]
fn accepts_thirty_two_sessions_and_reports_the_limit_to_the_next_connection() {
    let relay = tempfile::tempdir().unwrap();
    evidence::distributed::initialize_bare(relay.path()).unwrap();
    let (_daemon, addr, initial) = start_daemon(relay.path());
    let timeout = Duration::from_secs(5);
    let mut sessions = vec![initial];
    for number in 1..=32 {
        if number > 1 {
            sessions.push(TcpStream::connect_timeout(&addr, timeout).unwrap());
        }
        let stream = sessions.last_mut().unwrap();
        stream.set_read_timeout(Some(timeout)).unwrap();
        let mut size = [0; 4];
        let header = stream.read_exact(&mut size);
        assert!(
            header.is_ok(),
            "session {number} did not receive a reply: {header:?}"
        );
        assert_eq!(u32::from_be_bytes(size), 7);
        let mut ready = [0; 7];
        stream.read_exact(&mut ready).unwrap();
        assert_eq!(&ready, b"\"Ready\"");
    }
    let mut extra = TcpStream::connect_timeout(&addr, timeout).unwrap();
    extra.set_read_timeout(Some(timeout)).unwrap();
    let mut size = [0; 4];
    extra.read_exact(&mut size).unwrap();
    let mut busy = vec![0; u32::from_be_bytes(size) as usize];
    extra.read_exact(&mut busy).unwrap();
    assert_eq!(
        busy,
        br#"{"Error":"peer connection limit reached; retry later"}"#
    );
}

#[test]
fn transfers_pinned_public_versions_through_the_running_daemon() {
    let relay = tempfile::tempdir().unwrap();
    evidence::distributed::initialize_bare(relay.path()).unwrap();
    std::fs::write(
        relay.path().join(".evidence/config.toml"),
        "[extensions.daemon]\nreceive = true\n[extensions.daemon.write]\nmain = [\"127.0.0.0/24\"]\n",
    )
    .unwrap();
    let (active, addr, startup) = start_daemon(relay.path());
    drop(startup);

    let author = tempfile::tempdir().unwrap();
    let reader = tempfile::tempdir().unwrap();
    for root in [author.path(), reader.path()] {
        evidence::Project::init(root).unwrap();
        std::fs::write(
            root.join(".evidence/config.toml"),
            format!("[remote.relay]\nurl = \"tcp://{addr}\"\n"),
        )
        .unwrap();
    }
    let definition = "\"$schema\" = 'https://evidence-cli.github.io/schemas/v1/evid.schema.json'\nid = 'notes'\nvisibility = 'public'\n";
    std::fs::write(author.path().join("notes.txt.evid"), definition).unwrap();

    let mut author_project = evidence::Project::open(author.path()).unwrap();
    let mut reader_project = evidence::Project::open(reader.path()).unwrap();
    for text in ["first accepted version\n", "second accepted version\n"] {
        std::fs::write(author.path().join("notes.txt"), text).unwrap();
        let pinned = author_project
            .pin(&evidence::PinOptions {
                targets: vec!["notes".into()],
                ..evidence::PinOptions::default()
            })
            .unwrap();
        assert!(pinned.recorded);
        let pushed = author_project.push(Some("relay")).unwrap();
        assert!(pushed.records >= 1 && pushed.objects >= 1, "{pushed:?}");
        assert!(pushed.unshared.is_empty());
        let update = reader_project
            .update(&evidence::UpdateOptions::default())
            .unwrap();
        assert!(update.fetched >= 1, "{update:?}");
        assert!(update.distributed.is_empty());
        assert_eq!(
            std::fs::read_to_string(reader.path().join("notes.txt")).unwrap(),
            text
        );
    }
    assert_eq!(
        std::fs::read_to_string(reader.path().join("notes.txt.evid")).unwrap(),
        definition
    );
    let author_log = author_project.version_log("notes", None, false).unwrap();
    let reader_log = reader_project.version_log("notes", None, false).unwrap();
    assert_eq!(
        reader_log
            .iter()
            .map(|item| item.version)
            .collect::<Vec<_>>(),
        author_log
            .iter()
            .map(|item| item.version)
            .collect::<Vec<_>>()
    );
    assert!(!relay.path().join("notes.txt").exists());

    let clones = tempfile::tempdir().unwrap();
    let (cloned, update) =
        evidence::distributed::clone_peer(clones.path(), &format!("tcp://{addr}"), None).unwrap();
    assert_eq!(
        cloned,
        clones.path().join("evidence").canonicalize().unwrap()
    );
    assert!(update.fetched >= 2, "{update:?}");
    assert!(update.distributed.is_empty());
    assert_eq!(
        std::fs::read_to_string(cloned.join("notes.txt")).unwrap(),
        "second accepted version\n"
    );
    let cloned_history = evidence::Project::open(&cloned)
        .unwrap()
        .version_log("notes", None, false)
        .unwrap();
    assert_eq!(
        cloned_history
            .iter()
            .map(|item| item.version)
            .collect::<Vec<_>>(),
        author_log
            .iter()
            .map(|item| item.version)
            .collect::<Vec<_>>()
    );

    author_project.change_branch("review", false).unwrap();
    author_project.switch_branch("review").unwrap();
    std::fs::write(author.path().join("notes.txt"), "review-only version\n").unwrap();
    let pinned = author_project
        .pin(&evidence::PinOptions {
            targets: vec!["notes".into()],
            ..evidence::PinOptions::default()
        })
        .unwrap();
    assert!(pinned.recorded);
    let denied = author_project.push(Some("relay")).unwrap_err().to_string();
    assert!(
        denied.contains("push to branch review from 127.0.0.1 is denied"),
        "{denied}"
    );

    let bare = evidence::Project::open(relay.path()).unwrap();
    assert!(!bare.branches().unwrap().1.contains("review"));
    let stored = bare.version_log("notes", None, true).unwrap();
    assert_eq!(
        stored.iter().map(|item| item.version).collect::<Vec<_>>(),
        author_log
            .iter()
            .map(|item| item.version)
            .collect::<Vec<_>>()
    );

    drop(active);
    std::fs::write(
        relay.path().join(".evidence/config.toml"),
        "[extensions.daemon]\nreceive = true\n[extensions.daemon.write]\nreview = [\"127.0.0.1\"]\n",
    )
    .unwrap();
    let (_active, addr, startup) = start_daemon(relay.path());
    drop(startup);
    std::fs::write(
        author.path().join(".evidence/config.toml"),
        format!("[remote.relay]\nurl = \"tcp://{addr}\"\n"),
    )
    .unwrap();
    let author_project = evidence::Project::open(author.path()).unwrap();
    let retried = author_project.push(Some("relay")).unwrap();
    assert_eq!(retried.records, 1);
    assert!(retried.objects > 0);
    assert!(retried.unshared.is_empty());
    let bare = evidence::Project::open(relay.path()).unwrap();
    assert!(bare.branches().unwrap().1.contains("review"));
    let published = bare.version_log("notes", Some("review"), false).unwrap();
    let expected = author_project
        .version_log("notes", Some("review"), false)
        .unwrap();
    assert_eq!(
        published
            .iter()
            .map(|item| item.version)
            .collect::<Vec<_>>(),
        expected.iter().map(|item| item.version).collect::<Vec<_>>()
    );
}

#[test]
fn default_daemon_is_read_only_and_enforces_read_acl_quota_and_strict_config() {
    // 1. Unknown field in [extensions.daemon] fails daemon startup with exit code 1.
    let bad = tempfile::tempdir().unwrap();
    evidence::distributed::initialize_bare(bad.path()).unwrap();
    std::fs::write(
        bad.path().join(".evidence/config.toml"),
        "[extensions.daemon]\nunknown_option = true\n",
    )
    .unwrap();
    let out = run(bad.path(), "127.0.0.1:0");
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("unknown"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    // 2. Default daemon has receive = false (read-only) and rejects push.
    let ro = tempfile::tempdir().unwrap();
    evidence::distributed::initialize_bare(ro.path()).unwrap();
    let (daemon, addr, startup) = start_daemon(ro.path());
    drop(startup);
    let author = tempfile::tempdir().unwrap();
    evidence::Project::init(author.path()).unwrap();
    std::fs::write(
        author.path().join(".evidence/config.toml"),
        format!("[remote.relay]\nurl = \"tcp://{addr}\"\n"),
    )
    .unwrap();
    std::fs::write(author.path().join("a.txt"), "hello\n").unwrap();
    std::fs::write(
        author.path().join("a.txt.evid"),
        "\"$schema\" = 'https://evidence-cli.github.io/schemas/v1/evid.schema.json'\nid = 'a'\nvisibility = 'public'\n",
    )
    .unwrap();
    let mut author_proj = evidence::Project::open(author.path()).unwrap();
    author_proj
        .pin(&evidence::PinOptions {
            targets: vec!["a".into()],
            ..evidence::PinOptions::default()
        })
        .unwrap();
    let err = author_proj.push(Some("relay")).unwrap_err().to_string();
    assert!(err.contains("read-only"), "{err}");
    drop(daemon);

    // 3. Read ACL excludes 127.0.0.1 and rejects fetch.
    std::fs::write(
        ro.path().join(".evidence/config.toml"),
        "[extensions.daemon]\nread = [\"127.0.0.2/32\"]\n",
    )
    .unwrap();
    let (daemon, addr, startup) = start_daemon(ro.path());
    drop(startup);
    let reader = tempfile::tempdir().unwrap();
    evidence::Project::init(reader.path()).unwrap();
    std::fs::write(
        reader.path().join(".evidence/config.toml"),
        format!("[remote.relay]\nurl = \"tcp://{addr}\"\n"),
    )
    .unwrap();
    let err = evidence::Project::open(reader.path())
        .unwrap()
        .update(&evidence::UpdateOptions::default())
        .unwrap_err()
        .to_string();
    assert!(err.contains("denied") || err.contains("read"), "{err}");
    drop(daemon);

    // 4. push_bytes quota rejects oversized push.
    std::fs::write(
        ro.path().join(".evidence/config.toml"),
        "[extensions.daemon]\nreceive = true\npush_bytes = 32\n[extensions.daemon.write]\nmain = [\"127.0.0.1\"]\n",
    )
    .unwrap();
    let (_daemon, addr, startup) = start_daemon(ro.path());
    drop(startup);
    std::fs::write(
        author.path().join(".evidence/config.toml"),
        format!("[remote.relay]\nurl = \"tcp://{addr}\"\n"),
    )
    .unwrap();
    let err = evidence::Project::open(author.path())
        .unwrap()
        .push(Some("relay"))
        .unwrap_err()
        .to_string();
    assert!(err.contains("limit"), "{err}");
}

#[test]
fn daemon_rejects_partial_tls_env_configuration() {
    let relay = tempfile::tempdir().unwrap();
    evidence::distributed::initialize_bare(relay.path()).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_evidence-daemon"))
        .arg("-C")
        .arg(relay.path())
        .args(["--listen", "127.0.0.1:0"])
        .env("EVIDENCE_CONFIG_DIR", relay.path().join(".test-config"))
        .env("EVIDENCE_TLS_CA", "/nonexistent/ca.pem")
        .env_remove("EVIDENCE_TLS_CERT")
        .env_remove("EVIDENCE_TLS_KEY")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("EVIDENCE_TLS_CA, EVIDENCE_TLS_CERT and EVIDENCE_TLS_KEY"),
        "{stderr}"
    );
}
