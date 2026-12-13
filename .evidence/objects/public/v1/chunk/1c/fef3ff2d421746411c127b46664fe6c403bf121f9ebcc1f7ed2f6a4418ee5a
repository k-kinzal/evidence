use std::net::TcpStream;

use super::*;

struct TestSite {
    root: tempfile::TempDir,
    server: Server,
    shared: Shared,
}

impl TestSite {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        crate::scaffold::init(
            root.path(),
            &crate::scaffold::InitOptions {
                pages: "wiki".into(),
                skills: false,
            },
        )
        .unwrap();
        std::fs::write(
            root.path().join(".evidence-wiki/wiki.toml"),
            "home = \"home\"\n[[agents]]\nname = \"index\"\nrun = [\"echo\", \"indexing\"]\n",
        )
        .unwrap();
        std::fs::write(
            root.path().join("wiki/home.md"),
            "# Home\n\nA citrus orchard.\n\n[Download](download.csv)\n",
        )
        .unwrap();
        std::fs::write(root.path().join("wiki/data.csv"), "fruit,count\npear,2\n").unwrap();
        std::fs::write(
            root.path().join("wiki/data.csv.evid"),
            format!(
                "\"$schema\" = \"{}\"\nid = \"harvest\"\nvisibility = \"public\"\n\n[meta]\ntitle = \"Harvest\"\n",
                evidence::format::EVID_SCHEMA_URL
            ),
        )
        .unwrap();
        let home_evid = root.path().join("wiki/home.md.evid");
        let home = std::fs::read_to_string(&home_evid).unwrap();
        std::fs::write(
            home_evid,
            home.replacen("\n[meta]\n", "\nvisibility = \"public\"\n\n[meta]\n", 1),
        )
        .unwrap();
        std::fs::write(
            root.path().join("wiki/download.csv"),
            "fruit,count\npear,2\n",
        )
        .unwrap();
        let wiki = Wiki::publication(root.path()).unwrap();
        let server = Server::http("127.0.0.1:0").unwrap();
        let addr = server.server_addr().to_ip().unwrap();
        Self {
            root,
            server,
            shared: Shared {
                wiki: RwLock::new(wiki),
                checked: Mutex::new((Instant::now(), Instant::now())),
                report: Mutex::new(None),
                #[cfg(feature = "agent-execution")]
                scheduler: None,
                loopback: addr.ip().is_loopback(),
                port: addr.port(),
            },
        }
    }

    fn request(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &str,
        status: u16,
    ) -> HttpReply {
        let timeout = Duration::from_secs(5);
        std::thread::scope(|scope| {
            let worker = scope.spawn(|| {
                let req = self.server.recv_timeout(timeout).unwrap().unwrap();
                answer(&self.shared, req);
            });
            let addr = self.server.server_addr().to_ip().unwrap();
            let mut client = TcpStream::connect_timeout(&addr, timeout).unwrap();
            client.set_read_timeout(Some(timeout)).unwrap();
            client.set_write_timeout(Some(timeout)).unwrap();
            write!(client, "{method} {path} HTTP/1.0\r\nConnection: close\r\n").unwrap();
            if !headers
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case("Host"))
            {
                write!(client, "Host: {addr}\r\n").unwrap();
            }
            for (name, value) in headers {
                write!(client, "{name}: {value}\r\n").unwrap();
            }
            write!(client, "Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
            let mut text = String::new();
            client.read_to_string(&mut text).unwrap();
            worker.join().unwrap();
            let (head, body) = text.split_once("\r\n\r\n").unwrap();
            let (first, headers) = head.split_once("\r\n").unwrap();
            assert_eq!(
                first
                    .split_ascii_whitespace()
                    .nth(1)
                    .unwrap()
                    .parse::<u16>()
                    .unwrap(),
                status,
                "{method} {path}: {first}\n{body}"
            );
            HttpReply {
                headers: headers
                    .lines()
                    .map(|line| {
                        let (name, value) = line.split_once(':').unwrap();
                        (name.to_ascii_lowercase(), value.trim().to_owned())
                    })
                    .collect(),
                body: body.to_owned(),
            }
        })
    }

    fn get(&self, path: &str, status: u16) -> HttpReply {
        self.request("GET", path, &[], "", status)
    }

    fn post(&self, path: &str, body: &str, status: u16) -> HttpReply {
        let origin = format!("http://127.0.0.1:{}", self.shared.port);
        self.request(
            "POST",
            path,
            &[
                ("Content-Type", "application/json; charset=utf-8"),
                ("Origin", &origin),
            ],
            body,
            status,
        )
    }
}

struct HttpReply {
    headers: BTreeMap<String, String>,
    body: String,
}

impl HttpReply {
    fn json(&self) -> Value {
        assert_eq!(self.headers["content-type"], "application/json");
        serde_json::from_str(&self.body).unwrap()
    }
}

#[test]
fn serves_pages_assets_and_page_metadata_over_http() {
    let site = TestSite::new();
    let home = site.get("/", 200);
    assert_eq!(home.headers["content-type"], "text/html; charset=utf-8");
    assert_eq!(home.headers["content-security-policy"], crate::html::CSP);
    assert_eq!(home.headers["x-frame-options"], "SAMEORIGIN");
    assert_eq!(home.headers["referrer-policy"], "no-referrer");
    assert_eq!(home.headers["x-content-type-options"], "nosniff");
    assert!(home.body.contains("A citrus orchard."));
    let head = site.request("HEAD", "/index.html", &[], "", 200);
    assert_eq!(head.headers["content-type"], home.headers["content-type"]);
    assert_eq!(head.body, "");
    for (path, text) in [
        ("/all.html", "Harvest"),
        ("/categories.html", "Categories"),
        ("/tags.html", "Tags"),
        ("/search.html", "Search"),
        ("/maintenance.html", "Maintenance"),
        ("/agents.html", "Agents"),
        ("/p/home.html", "A citrus orchard."),
        ("/history/home.html", "History"),
        ("/search-index.js", "Harvest"),
    ] {
        let reply = site.get(path, 200);
        assert!(reply.body.contains(text), "{path} must include {text}");
    }
    for path in ["/p/ghost.html", "/history/ghost.html", "/ghost"] {
        assert!(site.get(path, 404).body.contains("ghost"));
    }

    let css = site.get("/assets/wiki.css", 200);
    assert_eq!(css.headers["content-type"], "text/css; charset=utf-8");
    assert_eq!(css.headers["cache-control"], "no-cache");
    assert!(
        css.body == include_str!("../../assets/wiki.css"),
        "stylesheet bytes differ"
    );
    let vendor = site.get("/assets/vendor/katex-0.16.11/katex.min.css", 200);
    assert_eq!(
        vendor.headers["cache-control"],
        "public, max-age=31536000, immutable"
    );
    assert_eq!(vendor.headers["x-content-type-options"], "nosniff");
    assert!(vendor.body.contains("KaTeX"));
    let csv = site.get("/files/wiki/download.csv", 200);
    site.get("/files/wiki/data.csv", 404);
    assert_eq!(csv.headers["content-type"], "text/csv; charset=utf-8");
    assert!(csv.headers["content-security-policy"].contains("sandbox"));
    assert_eq!(csv.body, "fruit,count\npear,2\n");
    assert_eq!(
        site.get("/files/wiki/missing.csv", 404).json()["error"],
        "no such file"
    );

    let pages = site.get("/api/pages", 200).json();
    let ids: Vec<_> = pages["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&"home"));
    let page = site.get("/api/page/%48ome", 200).json();
    assert_eq!(page["id"], "home");
    assert_eq!(
        page["text"],
        "# Home\n\nA citrus orchard.\n\n[Download](download.csv)\n"
    );
    assert_eq!(
        site.get("/api/page/no-page", 404).json()["error"],
        "no such page"
    );
    let hits = site
        .get("/api/search?q=citrus+orchard&under=wiki&limit=1", 200)
        .json();
    assert_eq!(hits["hits"].as_array().unwrap().len(), 1);
    assert_eq!(hits["hits"][0]["id"], "home");
    assert_eq!(
        site.get("/api/search?q=citrus&under=other", 200).json()["hits"],
        json!([])
    );
    let report = site.get("/api/check", 200).json();
    assert_eq!(report["summary"]["pages"], 2);
    assert_eq!(site.get("/api/check", 200).json(), report);
}

#[test]
fn publication_withholds_confidential_subjects_and_unlinked_files() {
    let site = TestSite::new();
    let root = site.root.path();
    std::fs::write(root.join(".env"), "PRIVATE_ENV_VALUE").unwrap();
    std::fs::write(root.join("wiki/secret.txt"), "PRIVATE_SUBJECT_VALUE").unwrap();
    std::fs::write(
        root.join("wiki/secret.txt.evid"),
        format!(
            "\"$schema\" = \"{}\"\nid = \"secret\"\n",
            evidence::format::EVID_SCHEMA_URL
        ),
    )
    .unwrap();
    site.shared.wiki.write().unwrap().reload().unwrap();

    let page = site.get("/p/secret.html", 200);
    assert!(page.body.contains("Confidential content is withheld."));
    assert!(!page.body.contains("PRIVATE_SUBJECT_VALUE"));
    assert!(site.get("/api/page/secret", 200).json()["text"].is_null());
    assert!(
        !site
            .get("/search-index.js", 200)
            .body
            .contains("PRIVATE_SUBJECT_VALUE")
    );
    site.get("/files/.env", 404);
    site.get("/files/wiki/secret.txt", 404);
}

#[test]
fn http_dispatch_enforces_request_contract_and_routes_mcp_and_queries() {
    let site = TestSite::new();
    let host = site.request("GET", "/", &[("Host", "example.invalid")], "", 403);
    assert_eq!(host.json()["error"], "unexpected Host header");
    let wrong_method = site.request("PUT", "/", &[], "", 405);
    assert_eq!(wrong_method.json()["error"], "method not allowed");
    let mcp = site.get("/mcp", 405);
    assert_eq!(mcp.headers["allow"], "POST");
    assert!(mcp.body.contains("JSON-RPC"));
    let bad_mime = site.request("POST", "/mcp", &[("Content-Type", "text/plain")], "{}", 403);
    assert!(
        bad_mime.json()["error"]
            .as_str()
            .unwrap()
            .contains("Content-Type")
    );
    let wrong_origin = site.request(
        "POST",
        "/mcp",
        &[
            ("Content-Type", "application/json"),
            ("Origin", "http://127.0.0.1:0"),
        ],
        "{}",
        403,
    );
    assert!(
        wrong_origin.json()["error"]
            .as_str()
            .unwrap()
            .contains("same origin")
    );
    let bad_json = site.post("/mcp", "{", 400);
    assert_eq!(bad_json.json()["error"]["code"], -32700);
    let notification = site.post(
        "/mcp",
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        202,
    );
    assert_eq!(notification.body, "");
    let response = site
        .post(
            "/mcp",
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/list"}"#,
            200,
        )
        .json();
    assert_eq!(response["id"], 4);
    assert!(
        response["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["name"] == "read_page")
    );
    let results = site
        .post(
            "/api/query",
            r#"{"pages":["harvest"],"sql":"SELECT fruit, count FROM harvest"}"#,
            200,
        )
        .json();
    assert_eq!(results["columns"], json!(["fruit", "count"]));
    assert_eq!(results["rows"], json!([["pear", 2]]));
    assert_eq!(results["total"], 1);
    assert_eq!(results["truncated"], false);
    assert!(site.post("/api/query", "{", 400).json()["error"].is_string());
    assert!(
        site.post("/api/query", r#"{"sql":"SELECT * FROM harvest"}"#, 400)
            .json()["error"]
            .as_str()
            .unwrap()
            .contains("name at least one table page")
    );
    assert!(
        site.post(
            "/api/query",
            r#"{"pages":["harvest"],"sql":"SELECT * FROM absent"}"#,
            400
        )
        .json()["error"]
            .as_str()
            .unwrap()
            .contains("absent")
    );
    assert_eq!(
        site.post("/no-handler", "{}", 404).json()["error"],
        "not found"
    );
    assert_eq!(
        site.get("/api/agents", 200).json(),
        json!({"agents": [], "disabled": true})
    );
    #[cfg(feature = "agent-execution")]
    {
        assert_eq!(
            site.get("/api/agents/index/log", 200).json()["log"],
            Value::Null
        );
        assert!(
            site.post("/api/agents/index/run", "{}", 409).json()["error"]
                .as_str()
                .unwrap()
                .contains("disabled")
        );
    }
    #[cfg(not(feature = "agent-execution"))]
    {
        site.get("/api/agents/index/log", 404);
        site.post("/api/agents/index/run", "{}", 404);
    }
}

#[test]
fn http_post_accepts_the_body_limit_and_rejects_an_extra_byte() {
    const LIMIT: usize = 8 * 1024 * 1024;
    let site = TestSite::new();
    let mut body = String::from(r#"{"jsonrpc":"2.0","id":7,"method":"tools/list"}"#);
    body.push_str(&" ".repeat(LIMIT - body.len()));
    let response = site.post("/mcp", &body, 200).json();
    assert_eq!(response["id"], 7);
    assert!(
        response["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["name"] == "read_page")
    );

    body.push(' ');
    let response = site.post("/mcp", &body, 413).json();
    assert_eq!(response["error"], "request body too large or unreadable");
}

#[test]
#[cfg(feature = "agent-execution")]
fn reload_updates_page_version_and_configured_agents() {
    let mut site = TestSite::new();
    let root = site.root.path();
    let config = site.shared.read().config().agents.clone();
    site.shared.scheduler = Some(Scheduler::new(root, config, BTreeMap::new()));
    let status = site.get("/api/agents", 200).json();
    assert_eq!(status["agents"][0]["name"], "index");
    assert_eq!(status["agents"][0]["queued"], false);
    assert_eq!(
        site.post("/api/agents/index/run", "{}", 202).json(),
        json!({"queued": "index"})
    );
    assert_eq!(
        site.get("/api/agents", 200).json()["agents"][0]["queued"],
        true
    );
    let response = site.post("/api/agents/absent/run", "{}", 404);
    assert!(
        response.json()["error"]
            .as_str()
            .unwrap()
            .contains("absent")
    );

    let version = site.get("/api/version", 200).json()["version"].clone();
    std::fs::write(root.join("wiki/home.md"), "# Home\n\nA new paragraph.\n").unwrap();
    std::fs::create_dir_all(root.join(".evidence-wiki")).unwrap();
    std::fs::write(root.join(".evidence-wiki/wiki.toml"), "home = \"home\"\n").unwrap();
    // Age the refresh check so the request observes both changes without a wall-clock wait.
    let past = Instant::now().checked_sub(Duration::from_secs(61)).unwrap();
    *site.shared.checked.lock().unwrap() = (past, past);
    assert_ne!(site.get("/api/version", 200).json()["version"], version);
    assert!(site.get("/", 200).body.contains("A new paragraph."));
    assert_eq!(site.get("/api/agents", 200).json()["agents"], json!([]));
}

#[test]
fn parses_hosts_and_queries() {
    assert_eq!(host_of("localhost:4000"), "localhost");
    assert_eq!(host_of("http://127.0.0.1:4000"), "127.0.0.1");
    assert_eq!(host_of("[::1]:4000"), "::1");
    assert_eq!(host_of("http://evil.example"), "evil.example");
    let q = query_params("q=supply+chain&limit=5&x=%E8%84%86");
    assert_eq!(q["q"], "supply chain");
    assert_eq!(q["x"], "脆");
    assert_eq!(query_params("x=a%3Db&&empty")["x"], "a=b");
    assert_eq!(query_params("empty")["empty"], "");
    assert!(query_params("").is_empty());
    assert_eq!(mime("a/b.SVG"), "image/svg+xml");
    assert_eq!(mime("x.html"), "text/plain; charset=utf-8");
    for (file, kind) in [
        ("a.png", "image/png"),
        ("a.jpg", "image/jpeg"),
        ("a.jpeg", "image/jpeg"),
        ("a.gif", "image/gif"),
        ("a.webp", "image/webp"),
        ("a.avif", "image/avif"),
        ("a.ico", "image/x-icon"),
        ("a.bmp", "image/bmp"),
        ("a.pdf", "application/pdf"),
        ("a.json", "application/json"),
        ("a.csv", "text/csv; charset=utf-8"),
        ("a", "application/octet-stream"),
    ] {
        assert_eq!(mime(file), kind, "{file}");
    }
}

#[test]
fn invalid_response_header_discards_the_body() {
    let reply = bytes(200, "non-ascii 🗃", b"contents".to_vec());
    assert_eq!(reply.status_code().0, 500);
    assert_eq!(reply.data_length(), Some(0));
}
