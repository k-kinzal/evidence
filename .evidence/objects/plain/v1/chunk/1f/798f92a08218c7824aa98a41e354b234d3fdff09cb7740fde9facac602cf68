use evidence::{Health, PinOptions, Project, UpdateOptions, UpdateReport};
use std::path::PathBuf;

pub(crate) struct Fixture {
    _dir: tempfile::TempDir,
    pub(crate) root: PathBuf,
}

impl Fixture {
    pub(crate) fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        Project::init(&root).unwrap();
        Self { _dir: dir, root }
    }

    pub(crate) fn write(&self, rel: &str, text: &str) -> PathBuf {
        let p = self.root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    }

    pub(crate) fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.root.join(rel)).unwrap()
    }

    /// Opens the project afresh, as a new `evidence` invocation would.
    pub(crate) fn project(&self) -> Project {
        Project::open(&self.root).unwrap()
    }

    pub(crate) fn update(&self, f: impl FnOnce(&mut UpdateOptions)) -> UpdateReport {
        let mut opts = UpdateOptions::default();
        f(&mut opts);
        self.project().update(&opts).unwrap()
    }

    #[allow(dead_code)]
    pub(crate) fn pin(&self, targets: &[&str]) {
        let report = self
            .project()
            .pin(&PinOptions {
                targets: targets.iter().map(|t| (*t).to_owned()).collect(),
                by: Some("tester".into()),
                dry_run: false,
            })
            .unwrap();
        assert!(report.recorded, "{report:?}");
    }

    #[allow(dead_code)]
    pub(crate) fn health(&self, id: &str) -> Health {
        let p = self.project();
        p.status(p.pair(id).unwrap()).health
    }

    /// upstream/vulns.json (outside evidence) -> raw (fetched with `cp`) -> high (filtered with
    /// `jq`) -> report.md (editable, with a claim on `high`).
    pub(crate) fn pipeline(&self) {
        self.write(
            "upstream/vulns.json",
            r#"[{"id":"CVE-1","severity":"high"},{"id":"CVE-2","severity":"low"}]"#,
        );
        self.write(
            "schemas/vulns.schema.json",
            r#"{"type":"array","items":{"type":"object","required":["id","severity"]}}"#,
        );
        self.write(
            "data/raw.json.evid",
            r#"version = 2
id = "raw"

[[productions]]
name = "fetch"
writes = ["subject"]
run = ["cp", "../upstream/vulns.json", "{output}"]
interval = "1h"
locator = { path = "upstream/vulns.json" }

[schema]
json_schema = "../schemas/vulns.schema.json"

[verify]
run = ["jq", "-e", "length > 0", "{output}"]
"#,
        );
        self.write(
            "data/high.json.evid",
            r#"version = 2
id = "high"

[[productions]]
name = "filter"
writes = ["subject"]
inputs = ["raw"]
run = ["jq", "[.[] | select(.severity == \"high\")]", "{input.raw}"]
stdout = true
"#,
        );
        self.write(
            "reports/triage.md",
            "# Triage\n\n## Findings\n\nCVE-1 is high severity.\n\n## Background\n\nWritten by the team.\n\nUnbacked remark.\n",
        );
        self.write(
            "reports/triage.md.evid",
            r###"version = 2
id = "triage"

[[claims]]
id = "findings"
select = { heading = "## Findings" }
evidence = [{ ref = "high", select = { json_pointer = "/0" } }]

[[primary]]
select = { lines = "9-10" }
"###,
        );
    }
}
