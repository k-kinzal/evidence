//! Marks that follow the lineage a command reports, and the contract of that report.
#![cfg(test)]
#![cfg(unix)]

use std::path::PathBuf;

use evidence::format::EVID_SCHEMA_URL;
use evidence::{Currency, PinOptions, Project, Reproducibility, UpdateOptions};

const HEADER: &str = "{\"version\":1,\"complete\":[\"a\"]}\n";

struct Fx {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

/// `a` has the marked risk of `acme` on line 2 and unmarked records on lines 3 to 5.
const A: &str = "name,region,price,risk\nacme,east,120,high\nbolt,east,80,low\ncore,west,50,low\ndyna,west,70,mid\n";

impl Fx {
    fn new(mark: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        Project::init(&root).unwrap();
        let fx = Self { _dir: dir, root };
        fx.write("a.csv", A);
        fx.mark(mark);
        fx
    }

    fn write(&self, path: &str, text: &str) {
        std::fs::write(self.root.join(path), text).unwrap();
    }

    fn define(&self, id: &str, extension: &str, body: &str) {
        self.write(
            &format!("{id}.{extension}.evid"),
            &format!("\"$schema\" = \"{EVID_SCHEMA_URL}\"\nid = \"{id}\"\n{body}"),
        );
    }

    fn mark(&self, at: &str) {
        self.define(
            "a",
            "csv",
            &format!("[[evidence]]\nid = \"m\"\nat = \"{at}\"\nunreliable = \"estimate\"\n"),
        );
    }

    /// `id` yields `output` and reports `lineage` for it.
    fn yields(&self, id: &str, extension: &str, from: &str, output: &str, lineage: &str) {
        self.write(&format!("{id}.output"), output);
        self.write(&format!("{id}.lineage"), lineage);
        self.define(
            id,
            extension,
            &format!(
                "[evidence]\nby = \"g\"\nfrom = \"{from}\"\n[commands.g]\nrun = [\"sh\", \"-c\", \"cp {id}.output $0 && cp {id}.lineage $1\", \"{{output}}\", \"{{lineage}}\"]\n"
            ),
        );
    }

    fn project(&self) -> Project {
        Project::open(&self.root).unwrap()
    }

    /// Runs the command of `id` and returns why it failed, if it did.
    fn run(&self, id: &str) -> Option<String> {
        let options = UpdateOptions {
            targets: vec![id.into()],
            isolated: true,
            ..UpdateOptions::default()
        };
        let mut report = self.project().update(&options).unwrap();
        assert_eq!(report.runs.len(), 1, "{report:?}");
        report.runs.remove(0).message
    }

    fn ran(&self, id: &str) {
        assert_eq!(self.run(id), None);
    }

    /// Whether a document that cites `target` rests on the mark.
    fn inherits(&self, target: &str) -> bool {
        self.write("report.md", "Text.\n");
        self.define(
            "report",
            "md",
            &format!("[[evidence]]\nid = \"c\"\nfrom = \"{target}\"\n"),
        );
        let project = self.project();
        let claims = project.status(project.get("report").unwrap()).claims;
        !claims[0].unreliable_grounds.is_empty()
    }

    /// The lines of `id` that rest on the mark: `None` without any, `""` for all of them.
    fn lines(&self, id: &str) -> Option<String> {
        let project = self.project();
        let status = project.status(project.get(id).unwrap());
        let grounds = &status.commands[0].unreliable_grounds;
        assert!(grounds.len() < 2, "{grounds:?}");
        grounds.first().map(|ground| {
            let lines: Vec<_> = ground.lines.iter().map(ToString::to_string).collect();
            lines.join(",")
        })
    }

    fn pin(&self, id: &str) {
        let report = self
            .project()
            .pin(&PinOptions {
                targets: vec![id.into()],
                by: None,
                dry_run: false,
            })
            .unwrap();
        assert!(report.recorded, "{report:?}");
    }
}

#[test]
fn only_the_records_that_rest_on_a_marked_one_inherit_the_mark() {
    let fx = Fx::new("csv:cell=2,4");
    let lineage = format!(
        "{HEADER}{}",
        "{\"at\":\"csv:row=1\",\"from\":[]}\n{\"at\":\"csv:row=2\",\"from\":[\"a#csv:row=3\"]}\n{\"at\":\"csv:row=3\",\"from\":[\"a#csv:row=2\"]}\n"
    );
    fx.yields(
        "b",
        "csv",
        "a",
        "name,risk\nbolt,low\nacme,high\n",
        &lineage,
    );
    fx.ran("b");
    assert_eq!(fx.lines("b").as_deref(), Some("3"));
    for (target, inherits) in [
        ("b", true),
        ("b#csv:row=3", true),
        ("b#csv:cell=3,1", true),
        ("b#lines:3", true),
        ("b#csv:row=2", false),
        ("b#lines:1-2", false),
    ] {
        assert_eq!(fx.inherits(target), inherits, "{target}");
    }
    let project = fx.project();
    let status = project.status(project.get("b").unwrap());
    assert_eq!(status.currency, Currency::Ok);
    assert!(
        status.notices[0]
            .message
            .ends_with("estimate (line 3, according to the command)"),
        "{:?}",
        status.notices
    );
    let rows = project
        .graph(Some(
            "MATCH (c:Command)-[i:INHERITS_UNRELIABLE]->(:Claim) RETURN c.name, i.lines",
        ))
        .unwrap()
        .result
        .unwrap()
        .rows;
    assert_eq!(rows, [[serde_json::json!("g"), serde_json::json!("3")]]);
}

#[test]
fn a_marked_part_nobody_names_is_harmless_only_when_the_input_is_complete() {
    let fx = Fx::new("csv:row=2");
    let entry = "{\"at\":\"csv:row=2\",\"from\":[\"a#csv:row=4\"]}\n";
    fx.yields("b", "csv", "a", "name\ncore\n", &format!("{HEADER}{entry}"));
    fx.ran("b");
    assert_eq!(fx.lines("b"), None);
    assert!(!fx.inherits("b"));

    fx.write("b.lineage", &format!("{{\"version\":1}}\n{entry}"));
    fx.ran("b");
    assert_eq!(fx.lines("b").as_deref(), Some(""));
    assert!(fx.inherits("b#csv:row=2"));

    // Without a lineage, everything inherits as well.
    fx.define(
        "b",
        "csv",
        "[evidence]\nby = \"g\"\nfrom = \"a\"\n[commands.g]\nrun = [\"cp\", \"b.output\", \"{output}\"]\n",
    );
    fx.ran("b");
    assert_eq!(fx.lines("b").as_deref(), Some(""));
}

#[test]
fn an_incomplete_lineage_narrows_a_mark_it_names_entirely() {
    let lineage = "{\"version\":1}\n{\"at\":\"csv:row=1\",\"from\":[\"a#csv:row=2\"]}\n{\"at\":\"csv:row=2\",\"from\":[\"a#csv:cell=3,1\",\"a#csv:row=4\"]}\n";
    for (mark, lines) in [
        ("csv:row=2", "1"),
        ("csv:cell=2,4", "1"),
        ("csv:cell=3,1", "2"),
        // Only a field of the marked record is named.
        ("csv:row=3", ""),
        ("csv:row=2-3", ""),
        ("csv:row=5", ""),
    ] {
        let fx = Fx::new(mark);
        fx.yields("b", "csv", "a", "acme\nbolt\n", lineage);
        fx.ran("b");
        assert_eq!(fx.lines("b").as_deref(), Some(lines), "{mark}");
    }
}

#[test]
fn an_aggregate_inherits_when_one_of_its_records_does() {
    let groups = "{\"at\":\"csv:row=1\",\"from\":[]}\n{\"at\":\"csv:row=2\",\"from\":[\"a#csv:cell=2,3\",\"a#csv:cell=3,3\"]}\n{\"at\":\"csv:row=3\",\"from\":[\"a#csv:cell=4,3\",\"a#csv:cell=5,3\"]}\n";
    // The region decided which records each sum covers.
    let grouping = "{\"from\":[\"a#csv:cell=2,2\",\"a#csv:cell=3,2\",\"a#csv:cell=4,2\",\"a#csv:cell=5,2\"]}\n";
    let lineage = format!("{HEADER}{groups}{grouping}");
    for (mark, lines) in [
        ("csv:cell=2,3", Some("2")),
        ("csv:cell=5,3", Some("3")),
        ("csv:cell=2,4", None),
        ("csv:cell=2,2", Some("")),
    ] {
        let fx = Fx::new(mark);
        fx.yields(
            "b",
            "csv",
            "a",
            "region,sum\neast,200\nwest,120\n",
            &lineage,
        );
        fx.ran("b");
        assert_eq!(fx.lines("b").as_deref(), lines, "{mark}");
    }
}

#[test]
fn a_line_the_command_did_not_describe_inherits_what_reaches_the_output() {
    let entry = "{\"at\":\"json:/0\",\"from\":[\"a#csv:row=2\"]}\n{\"at\":\"json:/1/name\",\"from\":[\"a#csv:row=3\"]}\n";
    let output = "[\n  {\"name\": \"acme\"},\n  {\"name\": \"bolt\"},\n  {\"name\": \"core\"}\n]\n";
    for (mark, lines) in [
        ("csv:row=2", Some("2,4")),
        ("csv:row=3", Some("3-4")),
        ("csv:row=4", None),
    ] {
        let fx = Fx::new(mark);
        fx.yields("b", "json", "a", output, &format!("{HEADER}{entry}"));
        fx.ran("b");
        assert_eq!(fx.lines("b").as_deref(), lines, "{mark}");
    }
}

#[test]
fn a_mark_passes_through_several_lineages_and_stops_where_one_ends_it() {
    let fx = Fx::new("csv:row=2");
    let first = "{\"at\":\"lines:1\",\"from\":[\"a#csv:row=2\"]}\n{\"at\":\"lines:2\",\"from\":[\"a#csv:row=3\"]}\n";
    fx.yields("b", "txt", "a", "acme\nbolt\n", &format!("{HEADER}{first}"));
    let header = "{\"version\":1,\"complete\":[\"b\"]}\n";
    let second = "{\"at\":\"lines:1\",\"from\":[\"b#lines:2\"]}\n{\"at\":\"lines:2\",\"from\":[\"b#lines:1\"]}\n";
    fx.yields(
        "c",
        "txt",
        "b",
        "BOLT\nACME\n",
        &format!("{header}{second}"),
    );
    fx.yields("clean", "txt", "b#lines:2", "BOLT\n", "{\"version\":1}\n");
    fx.define(
        "copy",
        "txt",
        "[evidence]\nby = \"g\"\nfrom = \"c#lines:1\"\n[commands.g]\nrun = [\"cat\", \"{input}\"]\nstdout = true\n",
    );
    for id in ["b", "c", "clean", "copy"] {
        fx.ran(id);
    }
    assert_eq!(fx.lines("c").as_deref(), Some("2"));
    assert_eq!(fx.lines("clean"), None);
    assert_eq!(fx.lines("copy"), None);
    assert!(fx.inherits("c#lines:2"));
    assert!(!fx.inherits("c#lines:1"));
}

#[test]
fn marks_move_without_a_run_and_a_new_input_version_needs_one() {
    let fx = Fx::new("csv:row=2");
    let lineage = format!(
        "{HEADER}{}",
        "{\"at\":\"lines:1\",\"from\":[\"a#csv:row=2\"]}\n{\"at\":\"lines:2\",\"from\":[\"a#csv:row=3\"]}\n"
    );
    fx.yields("b", "txt", "a", "acme\nbolt\n", &lineage);
    fx.ran("b");
    assert_eq!(fx.lines("b").as_deref(), Some("1"));
    fx.mark("csv:row=3");
    assert_eq!(fx.lines("b").as_deref(), Some("2"));

    // The recorded parts belong to the version the run read.
    fx.write("a.csv", &A.replace("dyna", "dynamo"));
    assert_eq!(fx.lines("b").as_deref(), Some(""));
    fx.ran("b");
    assert_eq!(fx.lines("b").as_deref(), Some("2"));
}

#[test]
fn a_run_that_breaks_the_contract_fails_and_keeps_the_adopted_version() {
    let fx = Fx::new("csv:row=2");
    fx.yields("b", "csv", "a#csv:row=2-3", "acme\nbolt\n", HEADER);
    fx.ran("b");
    for (lineage, message) in [
        ("", "it is empty"),
        ("{\"at\":\"lines:1\",\"from\":[]}\n", "line 1:"),
        ("{\"version\":2}\n", "unsupported version 2"),
        (
            "{\"version\":1,\"complete\":[\"x\"]}\n",
            "`x` is not an input",
        ),
        (
            "{\"version\":1}\n{\"from\":[\"x\"]}\n",
            "line 2: `x` is not an input",
        ),
        (
            "{\"version\":1}\n{\"at\":\"csv:row=9\",\"from\":[]}\n",
            "line 2: the output: csv:row=9",
        ),
        (
            "{\"version\":1}\n{\"from\":[\"a#csv:row=9\"]}\n",
            "line 2: input `a`: csv:row=9",
        ),
        (
            "{\"version\":1}\n{\"from\":[\"a#csv:row=4\"]}\n",
            "a part that `from` does not select",
        ),
        ("{\"version\":1}\n{\"to\":[]}\n", "unknown field `to`"),
    ] {
        fx.write("b.output", "changed\nchanged\n");
        fx.write("b.lineage", lineage);
        let error = fx.run("b").unwrap();
        assert!(error.contains(message), "{lineage:?}: {error}");
        let text = std::fs::read_to_string(fx.root.join("b.csv")).unwrap();
        assert_eq!(text, "acme\nbolt\n");
    }
    // Too large for a record to carry.
    fx.write(
        "b.lineage",
        &format!("{HEADER}{}", "{\"from\":[\"a\"]}\n".repeat(80_000)),
    );
    assert!(fx.run("b").unwrap().contains("more than the 1048576"));
    std::fs::remove_file(fx.root.join("b.lineage")).unwrap();
    std::os::unix::fs::symlink("/dev/null", fx.root.join("b.lineage")).unwrap();
    fx.define(
        "b",
        "csv",
        "[evidence]\nby = \"g\"\nfrom = \"a\"\n[commands.g]\nrun = [\"sh\", \"-c\", \"cp b.output $0\", \"{output}\", \"{lineage}\"]\n",
    );
    assert!(fx.run("b").unwrap().contains("did not write {lineage}"));
}

#[test]
fn naming_an_input_means_the_part_from_selects() {
    let fx = Fx::new("csv:row=2-3");
    fx.yields(
        "b",
        "txt",
        "a#csv:row=3",
        "bolt\nnote\n",
        "{\"version\":1}\n{\"at\":\"lines:1\",\"from\":[\"a\"]}\n{\"at\":\"lines:2\",\"from\":[]}\n",
    );
    fx.ran("b");
    assert_eq!(fx.lines("b").as_deref(), Some("1"));
}

#[test]
fn only_the_command_that_yields_the_subject_can_name_the_lineage() {
    let fx = Fx::new("csv:row=2");
    let base = "[evidence]\nby = \"g\"\nfrom = \"a\"\n[commands.g]\nrun = [\"cp\", \"{input}\", \"{output}\"]\n";
    for addition in [
        "cwd = \"{lineage}\"\n",
        "env = { X = \"{lineage}\" }\n",
        "[commands.g.verify]\nrun = [\"true\", \"{lineage}\"]\n",
        "[commands.g.reproduce]\nlocate = { x = \"y\" }\nrun = [\"cp\", \"{lineage}\", \"{output}\"]\n",
        "[commands.g.reproduce]\nlocate = { x = \"{lineage}\" }\n",
    ] {
        fx.define("b", "csv", &format!("{base}{addition}"));
        let project = fx.project();
        let problems = project.problems();
        assert!(
            problems.iter().any(|p| p.code == "placeholder"
                && p.message.contains("only available in `commands.g.run`")),
            "{addition}: {problems:?}"
        );
    }
}

#[test]
fn a_position_that_holds_something_else_than_was_pinned_covers_the_whole_subject() {
    let fx = Fx::new("csv:row=2");
    fx.pin("a");
    assert!(!fx.inherits("a#csv:row=4"));
    // `acme` moved to the third record, and the mark still names the second.
    fx.write("a.csv", &A.replace("acme", "zero,east,1,low\nacme"));
    assert!(fx.inherits("a#csv:row=3"));
    assert!(fx.inherits("a#csv:row=4"));
    fx.mark("csv:row=3");
    fx.pin("a");
    assert!(fx.inherits("a#csv:row=3"));
    assert!(!fx.inherits("a#csv:row=2"));

    // A name still finds its part after an edit.
    fx.write("doc.md", "# A\nguess\n# B\nfact\n");
    fx.define(
        "doc",
        "md",
        "[[evidence]]\nid = \"m\"\nat = \"heading:# A\"\nunreliable = \"estimate\"\n",
    );
    fx.pin("doc");
    fx.write("doc.md", "# A\nother guess\n# B\nfact\n");
    assert!(!fx.inherits("doc#heading:# B"));
}

#[test]
fn a_command_that_reports_its_lineage_can_be_reproduced() {
    let fx = Fx::new("csv:row=2");
    fx.define(
        "b",
        "csv",
        "[evidence]\nby = \"g\"\nfrom = \"a\"\n[commands.g]\nrun = [\"sh\", \"-c\", \"cp $0 $1 && echo '{{\\\"version\\\":1}}' > $2\", \"{input}\", \"{output}\", \"{lineage}\"]\n",
    );
    fx.ran("b");
    let project = fx.project();
    let report = project.reproduce(&["b".into()]).unwrap();
    assert!(
        matches!(report.results[0].status, Reproducibility::Reproduced { .. }),
        "{report:?}"
    );
}
