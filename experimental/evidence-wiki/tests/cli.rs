#![allow(clippy::unwrap_used)]

use std::io::Write as _;
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::Value;

fn command(root: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_evidence-wiki"));
    command
        .current_dir(root)
        .arg("-C")
        .arg(root)
        .env("EVIDENCE_CONFIG_DIR", root.join(".test-config"));
    command
}

fn run(root: &Path, args: &[&str], code: i32) -> Output {
    let output = command(root).args(args).output().unwrap();
    assert_eq!(
        output.status.code(),
        Some(code),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn stdout(output: Output) -> String {
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn creates_and_reads_pages_through_cli() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let initial = stdout(run(root, &["init", "--pages", "notes", "--no-skills"], 0));
    assert!(initial.contains("wrote notes/home.md"), "{initial}");
    assert!(!root.join(".claude/skills").exists());
    let again = stdout(run(root, &["init", "--pages", "notes", "--no-skills"], 0));
    assert!(again.contains("kept  notes/home.md"), "{again}");

    let created: Value = serde_json::from_str(&stdout(run(
        root,
        &[
            "new",
            "notes/terms/citrus.md",
            "--title",
            "Citrus",
            "--id",
            "citrus",
            "--kind",
            "term",
            "--alias",
            "Citron",
            "--category",
            "Fruit",
            "--tag",
            "botany",
            "--description",
            "A genus of trees",
            "--author",
            "human",
            "--json",
        ],
        0,
    )))
    .unwrap();
    assert_eq!(created["page"], "notes/terms/citrus.md");
    assert_eq!(created["id"], "citrus");
    assert_eq!(created["existed"], false);
    let page = root.join(created["page"].as_str().unwrap());
    assert!(std::fs::read_to_string(&page).unwrap().contains("# Citrus"));
    std::fs::write(
        &page,
        "# Citrus\n\n## Fruit\n\nSweet oranges\n\n## Trees\n\nGlossy leaves\n",
    )
    .unwrap();

    let hits: Value = serde_json::from_str(&stdout(run(
        root,
        &[
            "search",
            "Citron",
            "--category",
            "Fruit",
            "--tag",
            "botany",
            "--under",
            "notes/terms",
            "--limit",
            "1",
            "--json",
        ],
        0,
    )))
    .unwrap();
    assert_eq!(hits["query"], "Citron");
    assert_eq!(hits["hits"].as_array().unwrap().len(), 1);
    assert_eq!(hits["hits"][0]["id"], "citrus");
    assert_eq!(hits["hits"][0]["title"], "Citrus");
    let text = stdout(run(root, &["search", "Sweet", "oranges"], 0));
    assert!(text.contains("Citrus  (notes/terms/citrus.md)"), "{text}");
    assert!(text.contains("Sweet oranges"), "{text}");

    let lines: Value = serde_json::from_str(&stdout(run(
        root,
        &[
            "grep",
            "^Sweet .+$",
            "--regex",
            "--under",
            "notes/terms",
            "--limit",
            "1",
            "--json",
        ],
        0,
    )))
    .unwrap();
    assert_eq!(lines["lines"][0]["line"], 5);
    assert_eq!(lines["lines"][0]["text"], "Sweet oranges");
    assert_eq!(
        stdout(run(root, &["grep", "Glossy leaves"], 0)),
        "notes/terms/citrus.md:9: Glossy leaves\n"
    );
    let section = stdout(run(root, &["show", "Citron", "--section", "Fruit"], 0));
    assert!(section.contains("Sweet oranges"), "{section}");
    assert!(!section.contains("Glossy leaves"), "{section}");
    let outline = stdout(run(root, &["show", "citrus", "--outline"], 0));
    assert!(outline.contains("Fruit"), "{outline}");
    assert!(outline.contains("Trees"), "{outline}");
    assert!(!outline.contains("Glossy leaves"), "{outline}");

    let report: Value =
        serde_json::from_str(&stdout(run(root, &["check", "--strict", "--json"], 1))).unwrap();
    assert_eq!(report["summary"]["terms"], 1);
    assert!(report["summary"]["findings"].as_u64().unwrap() > 0);
    let text = stdout(run(root, &["check"], 0));
    assert!(
        text.contains("details: evidence-wiki check --json"),
        "{text}"
    );

    std::fs::write(
        root.join(".evidence/config.toml"),
        "[store]\nencryption = false\n",
    )
    .unwrap();
    let text = stdout(run(root, &["build", "--out", "site"], 0));
    assert!(text.contains("wrote 10 pages and 0 files"), "{text}");
    let html = std::fs::read_to_string(root.join("site/p/citrus.html")).unwrap();
    assert!(html.contains("Sweet oranges"), "{html}");
    let output = run(root, &["build", "--out", root.to_str().unwrap()], 2);
    assert!(String::from_utf8_lossy(&output.stderr).contains("must not be the project root"));
    let output = run(root, &["show", "unknown"], 2);
    assert!(String::from_utf8_lossy(&output.stderr).contains("unknown"));
}

#[test]
fn new_keeps_existing_markdown_and_serve_reports_an_occupied_address() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let init = stdout(run(root, &["init", "--no-skills"], 0));
    assert!(init.contains("wrote wiki/home.md"), "{init}");
    let page = root.join("wiki/fruit.md");
    let markdown = "# Fruit\n\nAn existing page.\n";
    std::fs::write(&page, markdown).unwrap();
    let result = stdout(run(
        root,
        &[
            "new",
            "wiki/fruit.md",
            "--title",
            "Fruit",
            "--kind",
            "category",
        ],
        0,
    ));
    assert_eq!(
        result,
        "created wiki/fruit.md (kept) and wiki/fruit.md.evid\n"
    );
    assert_eq!(std::fs::read_to_string(&page).unwrap(), markdown);
    assert!(
        std::fs::read_to_string(page.with_extension("md.evid"))
            .unwrap()
            .contains("kind = \"category\"")
    );
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let output = run(root, &["serve", "--no-agents", "--addr", &addr], 2);
    assert!(String::from_utf8_lossy(&output.stderr).contains(&format!("listening on {addr}")));
}

#[cfg(unix)]
#[cfg(feature = "agent-execution")]
#[test]
fn serve_starts_the_configured_agent_and_answers_real_http_requests() {
    use std::io::Read as _;
    use std::net::{SocketAddr, TcpStream};
    use std::process::Child;
    use std::time::{Duration, Instant};

    struct Server(Child);
    impl Drop for Server {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let init = stdout(run(root, &["init", "--no-skills"], 0));
    assert!(init.contains("wrote wiki/home.md"));
    let definition = root.join("wiki/home.md.evid");
    let text = std::fs::read_to_string(&definition).unwrap();
    std::fs::write(
        &definition,
        text.replacen("\n[meta]\n", "\nvisibility = \"public\"\n\n[meta]\n", 1),
    )
    .unwrap();
    std::fs::write(root.join("wiki/home.md"), "# Home\n\nServed from disk.\n").unwrap();
    std::fs::write(
        root.join(".evidence-wiki/wiki.toml"),
        r#"home = "home"

[[agents]]
name = "publish-endpoints"
run = ["sh", "-c", "printf '%s\\n%s\\n' \"$EVIDENCE_WIKI_URL\" \"$EVIDENCE_WIKI_MCP\" > endpoints.tmp && mv endpoints.tmp endpoints"]
at_start = true
"#,
    )
    .unwrap();
    let mut server = Server(
        command(root)
            .args(["serve", "--addr", "127.0.0.1:0"])
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let wait = Duration::from_secs(20);
    let deadline = Instant::now() + wait;
    let endpoints = loop {
        if let Ok(endpoints) = std::fs::read_to_string(root.join("endpoints")) {
            break endpoints;
        }
        assert!(server.0.try_wait().unwrap().is_none(), "server stopped");
        assert!(
            Instant::now() < deadline,
            "server agent did not publish its URLs"
        );
        std::thread::sleep(Duration::from_millis(25));
    };
    let (wiki_url, mcp) = endpoints.trim_end().split_once('\n').unwrap();
    assert_eq!(mcp, format!("{wiki_url}mcp"));
    let addr: SocketAddr = wiki_url
        .strip_prefix("http://")
        .unwrap()
        .trim_end_matches('/')
        .parse()
        .unwrap();
    assert!(addr.ip().is_loopback());
    let request = |verb: &str, path: &str, payload: &str| {
        let mut stream = TcpStream::connect_timeout(&addr, wait).unwrap();
        stream.set_read_timeout(Some(wait)).unwrap();
        stream.set_write_timeout(Some(wait)).unwrap();
        write!(
            stream,
            "{verb} {path} HTTP/1.0\r\nHost: {addr}\r\nOrigin: http://{addr}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{payload}",
            payload.len()
        )
        .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        let (headers, content) = response.split_once("\r\n\r\n").unwrap();
        let code = headers.split_ascii_whitespace().nth(1).unwrap();
        assert_eq!(code, "200", "{response}");
        content.to_owned()
    };
    assert!(request("GET", "/", "").contains("Served from disk."));
    let tools: Value = serde_json::from_str(&request(
        "POST",
        "/mcp",
        r#"{"jsonrpc":"2.0","id":15,"method":"tools/list"}"#,
    ))
    .unwrap();
    assert_eq!(tools["id"], 15);
    assert!(
        tools["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["name"] == "read_page")
    );
    let agents: Value = serde_json::from_str(&request("GET", "/api/agents", "")).unwrap();
    assert_eq!(agents["agents"][0]["name"], "publish-endpoints");
    assert_eq!(agents["agents"][0]["last"]["reason"], "start");
}

#[test]
fn lists_installs_and_preserves_skills_until_forced() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let list = stdout(run(root, &["skills"], 0));
    assert!(list.lines().any(|line| line.starts_with("/evidence-wiki ")));
    assert!(
        list.lines()
            .any(|line| line.starts_with("/evidence-wiki-refresh "))
    );
    let install = stdout(run(root, &["skills", "install", "--dir", "installed"], 0));
    let skill = root.join("installed/evidence-wiki/SKILL.md");
    let original = std::fs::read_to_string(&skill).unwrap();
    assert!(install.contains("evidence-wiki/SKILL.md"), "{install}");
    assert!(original.contains("name: evidence-wiki"));
    std::fs::write(&skill, "local changes\n").unwrap();
    let kept = stdout(run(root, &["skills", "install", "--dir", "installed"], 0));
    assert!(kept.contains("use --force to replace"), "{kept}");
    assert_eq!(std::fs::read_to_string(&skill).unwrap(), "local changes\n");
    let forced = stdout(run(
        root,
        &["skills", "install", "--dir", "installed", "--force"],
        0,
    ));
    assert!(forced.contains("wrote"), "{forced}");
    assert_eq!(std::fs::read_to_string(&skill).unwrap(), original);
}

#[test]
fn mcp_stdio_emits_one_reply_per_request_and_recovers_after_bad_json() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let init = stdout(run(root, &["init", "--no-skills"], 0));
    assert!(init.contains("wrote wiki/home.md"), "{init}");
    let tools = stdout(run(root, &["tool", "--list"], 0));
    assert!(tools.lines().any(|line| line == "read_page"), "{tools}");
    let page = stdout(run(root, &["tool", "read_page", r#"{"page":"home"}"#], 0));
    assert!(page.contains("Home"), "{page}");
    let invalid = run(root, &["tool", "read_page", "{"], 2);
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("arguments must be a JSON object"));

    let mut child = command(root)
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let input = concat!(
        "\n",
        "{\n",
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"read_page","arguments":{"page":"home"}}}"#,
        "\n",
    );
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let replies: Vec<Value> = stdout(output)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(replies.len(), 3, "{replies:?}");
    assert_eq!(replies[0]["id"], Value::Null);
    assert_eq!(replies[0]["error"]["code"], -32700);
    assert_eq!(replies[1]["id"], 2);
    assert!(
        replies[1]["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["name"] == "read_page")
    );
    assert_eq!(replies[2]["id"], 3);
    assert_eq!(replies[2]["result"]["content"][0]["type"], "text");
    assert!(
        replies[2]["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Home")
    );
}

#[cfg(unix)]
#[cfg(feature = "agent-execution")]
#[test]
fn agents_report_actual_exit_status_and_persist_logs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let init = stdout(run(root, &["init", "--no-skills"], 0));
    assert!(init.contains("wrote .evidence-wiki/wiki.toml"), "{init}");
    assert!(stdout(run(root, &["agents"], 0)).contains("no agents"));
    std::fs::write(
        root.join(".evidence-wiki/wiki.toml"),
        r#"
[[agents]]
name = "visible"
run = ["/bin/sh", "-c", "printf '%s\\n' ready"]
interval = "1h"

[[agents]]
name = "failure"
run = ["/bin/sh", "-c", "printf '%s\\n' failed >&2; exit 7"]

[[agents]]
name = "missing"
run = ["/path/does/not/exist"]
"#,
    )
    .unwrap();
    let list = stdout(run(root, &["agents", "list"], 0));
    assert!(list.contains("never ran"), "{list}");
    assert!(list.contains("/bin/sh -c"), "{list}");
    assert!(stdout(run(root, &["agents", "run", "visible"], 0)).contains("ok (exit 0)"));
    assert!(stdout(run(root, &["agents", "run", "failure"], 1)).contains("failed (exit 7)"));
    assert!(stdout(run(root, &["agents", "run", "missing"], 1)).contains("no exit code"));
    let unknown = run(root, &["agents", "run", "other"], 2);
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("no agent `other`"));
    let records = evidence_wiki::agents::runs(root);
    assert_eq!(records.len(), 3);
    assert_eq!(records["visible"].reason, "manual");
    assert_eq!(records["visible"].exit, Some(0));
    assert!(records["visible"].ok);
    assert!(!records["failure"].ok);
    assert_eq!(records["failure"].exit, Some(7));
    assert!(
        std::fs::read_to_string(root.join(&records["visible"].log))
            .unwrap()
            .contains("\nready\n")
    );
    assert!(
        std::fs::read_to_string(root.join(&records["failure"].log))
            .unwrap()
            .contains("\nfailed\n")
    );
    let list = stdout(run(root, &["agents"], 0));
    assert!(list.contains("UTC (ok)"), "{list}");
    assert!(list.contains("UTC (failed)"), "{list}");
    assert!(!list.contains("never ran"), "{list}");
}
