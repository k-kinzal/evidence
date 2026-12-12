//! Workloads through the public Core and Ledger entry points.
#![allow(clippy::panic)]

use std::collections::BTreeSet;
use std::error::Error;
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs;
use std::hint::black_box;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::time::Instant;

use evidence::state::RunStatus;
use evidence::{PinOptions, Project, UpdateOptions};
use evidence::{SyncOptions, clone_peer};
use evidence_ledger::journal::Journal;
use evidence_ledger::objects::{ObjectKind, Store};
use evidence_ledger::transport::Peer;
use evidence_ledger::{Ledger, MAIN, ObjectId, ObjectRoot, Record, RecordLinks, Visibility};
use serde::{Deserialize, Serialize};

type Result<T = ()> = std::result::Result<T, Box<dyn Error>>;

struct Bench {
    filter: String,
    samples: usize,
    knowledge: usize,
    versions: usize,
    project: Option<PathBuf>,
    target: Option<String>,
    output: io::BufWriter<io::Stdout>,
    cases: usize,
}

impl Bench {
    fn parse() -> Result<Option<Self>> {
        let mut bench = Self {
            filter: String::new(),
            samples: 9,
            knowledge: 256,
            versions: 64,
            project: None,
            target: None,
            output: io::BufWriter::new(io::stdout()),
            cases: 0,
        };
        let mut args = std::env::args_os().skip(1);
        while let Some(arg) = args.next() {
            let flag = arg.to_str().ok_or("expected a UTF-8 option")?;
            match flag {
                "--bench" => continue, // Passed by cargo to the custom harness.
                "--help" => {
                    writeln!(
                        bench.output,
                        "Usage: cargo bench -p evidence --bench core-ledger -- \
                         [--filter PREFIX] [--samples N] [--knowledge N] [--versions N] \
                         [--project DIR [--target ID]]"
                    )?;
                    bench.output.flush()?;
                    return Ok(None);
                }
                _ => {}
            }
            let value = args.next().ok_or_else(|| format!("{flag} needs a value"))?;
            match flag {
                "--filter" => bench.filter = value.into_string().map_err(|_| "invalid filter")?,
                "--samples" => bench.samples = positive(&value)?,
                "--knowledge" => bench.knowledge = positive(&value)?,
                "--versions" => bench.versions = positive(&value)?,
                "--project" => bench.project = Some(value.into()),
                "--target" => bench.target = Some(value.into_string().map_err(|_| "invalid ID")?),
                _ => return Err(format!("unknown option {flag}").into()),
            }
        }
        if bench.target.is_some() && bench.project.is_none() {
            return Err("--target requires --project".into());
        }
        Ok(Some(bench))
    }

    fn includes(&self, name: &str) -> bool {
        name.starts_with(&self.filter) || self.filter.starts_with(name)
    }

    fn measure<T>(
        &mut self,
        name: &str,
        units: usize,
        mut run: impl FnMut(usize) -> Result<T>,
    ) -> Result {
        self.measure_with(name, units, |_| Ok(()), |sample, ()| run(sample))
    }

    fn measure_with<S, T>(
        &mut self,
        name: &str,
        units: usize,
        mut setup: impl FnMut(usize) -> Result<S>,
        mut run: impl FnMut(usize, S) -> Result<T>,
    ) -> Result {
        if !name.starts_with(&self.filter) {
            return Ok(());
        }
        self.cases += 1;
        black_box(run(0, setup(0)?)?);
        for sample in 1..=self.samples {
            let input = setup(sample)?;
            let start = Instant::now();
            let result = run(sample, input)?;
            let nanos = start.elapsed().as_nanos();
            black_box(result);
            writeln!(self.output, "{name},{units},{sample},{nanos}")?;
            self.output.flush()?;
        }
        Ok(())
    }
}

fn positive(value: &OsStr) -> Result<usize> {
    let number = value.to_str().ok_or("expected a number")?.parse()?;
    if number == 0 {
        return Err("expected a positive number".into());
    }
    Ok(number)
}

fn main() -> Result {
    let Some(mut bench) = Bench::parse()? else {
        return Ok(());
    };
    writeln!(bench.output, "case,units,sample,nanoseconds")?;
    if let Some(path) = bench.project.clone() {
        let target = bench.target.clone();
        project_reads(&mut bench, "project", &path, target.as_deref())?;
    } else {
        let dir = tempfile::tempdir()?;
        if bench.includes("core.") {
            core(&mut bench, dir.path())?;
        }
        if bench.includes("ledger.history.") {
            history(&mut bench, dir.path())?;
        }
        if bench.includes("ledger.objects.") {
            objects(&mut bench, dir.path())?;
        }
        if bench.includes("ledger.journal.") {
            journal(&mut bench, dir.path())?;
        }
    }
    if bench.cases == 0 {
        return Err("no matching benchmark case".into());
    }
    Ok(())
}

fn core(bench: &mut Bench, root: &Path) -> Result {
    let dir = root.join("project");
    let mut project = Project::init(&dir)?;
    let config = &project.config().config;
    if !config.remote.is_empty() || config.store.path.is_some() {
        return Err("synthetic fixtures require default remotes and store path".into());
    }
    let text = source_text();
    fs::write(dir.join("source.txt"), &text)?;
    let schema_line = format!("\"$schema\" = \"{}\"\n", evidence::format::EVID_SCHEMA_URL);
    fs::write(
        dir.join("source.txt.evid"),
        format!("{schema_line}id = 'source'\nvisibility = 'public'\n"),
    )?;
    for index in 0..bench.knowledge {
        let group = dir.join(format!("notes/{}", index / 32));
        fs::create_dir_all(&group)?;
        let mut definition = format!("{schema_line}id = 'note-{index}'\n");
        for line in 1..=4 {
            writeln!(
                definition,
                "[[evidence]]\nid = 'claim-{line}'\nat = 'lines:{line}'\n\
                 from = ['source#lines:{line}-8']"
            )?;
        }
        if let Some(previous) = index.checked_sub(1) {
            writeln!(
                definition,
                "[[evidence]]\nid = 'previous'\nat = 'lines:1'\n\
                 from = ['note-{previous}']"
            )?;
        }
        fs::write(
            group.join(format!("{index}.txt")),
            "first\nsecond\nthird\nfourth\n",
        )?;
        fs::write(group.join(format!("{index}.txt.evid")), definition)?;
    }
    fs::write(
        dir.join("result.txt.evid"),
        format!(
            "{schema_line}id = 'result'\nvisibility = 'public'\n\
             [evidence]\nfrom = ['source']\nby = 'copy'\n\
             [commands.copy]\nrun = ['cp', '{{input.source}}', '{{output}}']\n"
        ),
    )?;
    let count = bench.knowledge + 2;
    project_reads(bench, "core", &dir, Some("source"))?;

    let sync = SyncOptions {
        offline: true,
        branch: None,
    };
    let update = UpdateOptions {
        jobs: Some(1),
        ..UpdateOptions::default()
    };
    let plan = UpdateOptions {
        dry_run: true,
        ..update.clone()
    };
    project.reload()?;
    if bench.includes("core.update.")
        || bench.includes("core.pin")
        || bench.includes("core.clone")
        || bench.includes("core.verify")
    {
        let initial = project.update_with_sync(&update, &sync)?;
        assert!(
            initial
                .runs
                .iter()
                .any(|run| run.id == "result" && run.status == Some(RunStatus::Changed)),
            "{initial:?}"
        );
    }
    bench.measure("core.update.plan", count, |_| {
        Ok(project.update_with_sync(&plan, &sync)?)
    })?;
    bench.measure("core.update.noop", count, |_| {
        let report = project.update_with_sync(&update, &sync)?;
        assert!(report.runs.is_empty());
        Ok(report)
    })?;
    bench.measure_with(
        "core.update.changed",
        count,
        |sample| {
            fs::write(dir.join("source.txt"), format!("{text}{sample}\n"))?;
            Ok(())
        },
        |_, ()| {
            let report = project.update_with_sync(&update, &sync)?;
            assert_eq!(report.runs.len(), 1);
            assert_eq!(
                report.runs[0].status,
                Some(RunStatus::Changed),
                "{report:?}"
            );
            Ok(report)
        },
    )?;
    let pin = PinOptions {
        targets: vec!["note-0".into()],
        ..PinOptions::default()
    };
    bench.measure("core.pin", 4, |_| {
        let report = project.pin_with_sync(&pin, true)?;
        assert!(report.recorded);
        Ok(report)
    })?;
    bench.measure("core.verify", count, |_| {
        let report = project.verify_store()?;
        assert!(report.corrupt.is_empty());
        Ok(report)
    })?;
    bench.measure_with(
        "core.clone.local",
        count,
        |_| Ok(tempfile::tempdir_in(root)?),
        |_, dest| {
            let (_, report) = clone_peer(root, &dir.to_string_lossy(), Some(dest.path()))?;
            assert!(report.fetched >= count);
            // Keep fixture removal outside the measured region.
            Ok((dest, report))
        },
    )?;
    Ok(())
}

fn source_text() -> String {
    use std::fmt::Write as _;
    let mut source = String::new();
    for row in 0..4096 {
        let _ = writeln!(
            source,
            "{row:04} The source line has facts cited by four claims per report."
        );
    }
    source
}

fn project_reads(bench: &mut Bench, prefix: &str, dir: &Path, target: Option<&str>) -> Result {
    let project = Project::open(dir)?;
    let count = project.knowledge().len();
    let target = match target {
        Some(id) => Some(project.find(id)?),
        None => project.knowledge().first(),
    };
    bench.measure(&format!("{prefix}.open"), count, |_| {
        Ok(Project::open(dir)?)
    })?;
    bench.measure(&format!("{prefix}.status"), count, |_| {
        Ok(project.statuses())
    })?;
    bench.measure(&format!("{prefix}.validate"), count, |_| {
        Ok(project.validate(&[])?)
    })?;
    bench.measure(&format!("{prefix}.claim_selections"), count, |_| {
        let inspect = project.inspect();
        Ok(project
            .knowledge()
            .iter()
            .map(|knowledge| inspect.claims(knowledge))
            .collect::<Vec<_>>())
    })?;
    if let Some(knowledge) = target {
        bench.measure(&format!("{prefix}.subject_files"), count, |_| {
            Ok(project
                .inspect()
                .subject(&knowledge.id, evidence::format::RefVersion::Current)
                .and_then(|version| version.files()))
        })?;
        bench.measure(&format!("{prefix}.downstream"), count, |_| {
            Ok(project.downstream(&knowledge.id))
        })?;
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Version {
    id: String,
    path: String,
    parents: Vec<ObjectId>,
    dependencies: BTreeSet<String>,
    revision: usize,
}

impl Record for Version {
    fn links(&self) -> RecordLinks<'_> {
        RecordLinks {
            id: &self.id,
            branch: MAIN,
            line: MAIN,
            parents: &self.parents,
            ancestor: None,
            path: &self.path,
            dependencies: &self.dependencies,
        }
    }
}

fn history(bench: &mut Bench, root: &Path) -> Result {
    let source = Ledger::at(root.join("ledger"));
    let mut loaded = source.records()?;
    let histories = bench.knowledge.div_ceil(8);
    for series in 0..histories {
        let mut parents = Vec::new();
        for revision in 0..bench.versions {
            let record = Version {
                id: format!("item-{series}"),
                path: format!("data/{series}/report.evid"),
                parents,
                dependencies: series
                    .checked_sub(1)
                    .map(|n| format!("item-{n}"))
                    .into_iter()
                    .collect(),
                revision,
            };
            parents = vec![source.author(&mut loaded, record)?];
        }
    }
    let count = loaded.len();
    bench.measure("ledger.history.load", count, |_| Ok(source.records()?))?;
    bench.measure("ledger.history.heads", count, |_| {
        Ok(loaded.heads(MAIN, |_| true))
    })?;
    let mut peer = Peer::local(source);
    bench.measure_with(
        "ledger.history.fetch",
        count,
        |_| peer_destination(root),
        |_, (dir, target, mut records)| {
            let journal = Journal::at(target.root());
            let added = peer.fetch_into(&target, &journal, &mut records, "origin", MAIN, None)?;
            assert_eq!(added, count);
            Ok((dir, records))
        },
    )?;
    if "ledger.history.refetch".starts_with(&bench.filter) {
        let (_dir, target, mut records) = peer_destination(root)?;
        let journal = Journal::at(target.root());
        peer.fetch_into(&target, &journal, &mut records, "origin", MAIN, None)?;
        bench.measure("ledger.history.refetch", count, |_| {
            let added = peer.fetch_into(&target, &journal, &mut records, "origin", MAIN, None)?;
            assert_eq!(added, 0);
            Ok(added)
        })?;
    }
    Ok(())
}

fn peer_destination(
    root: &Path,
) -> Result<(
    tempfile::TempDir,
    Ledger<Version>,
    evidence_ledger::History<Version>,
)> {
    let dir = tempfile::tempdir_in(root)?;
    let target = Ledger::at(dir.path());
    let records = target.records()?;
    Ok((dir, target, records))
}

fn objects(bench: &mut Bench, root: &Path) -> Result {
    let bytes: Vec<_> = (0_u8..=250).cycle().take(9 * 1024 * 1024).collect();
    let size = bytes.len();
    let store = Store::at(root.join("objects"));
    let id = store.put_bytes(&bytes)?;
    let key = evidence_ledger::create_key(&root.join("key"))?;
    let encrypted =
        Store::at(root.join("encrypted")).with_encryption(key, root.join("index"), true)?;
    assert_eq!(encrypted.put_bytes(&bytes)?, id);
    bench.measure("ledger.objects.read.plain", size, |_| {
        Ok(store.read_blob(&id)?)
    })?;
    bench.measure("ledger.objects.read.encrypted", size, |_| {
        Ok(encrypted.read_blob(&id)?)
    })?;
    bench.measure("ledger.objects.put.duplicate", size, |_| {
        Ok(store.put_bytes(&bytes)?)
    })?;
    let shared = evidence_ledger::SharedObjects::at(root.join("shared"));
    let manifest = shared.put(Visibility::Public, bytes.as_slice())?;
    bench.measure_with(
        "ledger.objects.copy.chunks",
        size,
        |_| Ok(tempfile::tempdir_in(root)?),
        |_, dest| {
            let target = evidence_ledger::SharedObjects::at(dest.path());
            assert!(
                target.copy_from([ObjectRoot::public(manifest, ObjectKind::Blob)], |part| {
                    shared.read(part)
                })?
            );
            Ok(dest)
        },
    )?;
    Ok(())
}

fn journal(bench: &mut Bench, root: &Path) -> Result {
    let meta = root.join("journal-meta");
    fs::create_dir(&meta)?;
    let journal = Journal::at(meta);
    let _lock = journal.lock()?;
    let paths: Vec<_> = (0..32).map(|n| root.join(format!("adopt-{n}"))).collect();
    bench.measure("ledger.journal.adopt", paths.len(), |sample| {
        let mut tx = journal.begin("bench")?;
        for path in &paths {
            tx.stage_bytes(path, &sample.to_le_bytes())?;
        }
        tx.commit()?;
        Ok(())
    })
}
