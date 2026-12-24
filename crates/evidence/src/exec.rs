//! Running the commands of evidence files: placeholder expansion, a process runner with a
//! timeout (no shell), and locator evaluation.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::Read;
#[cfg(unix)]
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::format::template::{self, Placeholder};
use crate::format::{Command, ExecSpec, LocatorValue, Reference, ReproduceCommand};
use crate::state::SnapshotStorage;

/// An input made available to a command: a materialized copy of the version used.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct RunInput {
    pub(crate) id: String,
    pub name: String,
    pub path: PathBuf,
    pub snapshot: String,
    /// The class of the captured snapshot, when known.
    pub storage: Option<SnapshotStorage>,
    /// The input reference as declared, including any file or range selection.
    pub reference: Reference,
    /// The reference names a fixed revision.
    pub fixed: bool,
}

/// Protects materialized inputs for the lifetime of a command, then allows scratch cleanup.
#[derive(Default)]
pub(crate) struct ReadOnlyInputs(Vec<(PathBuf, std::fs::Permissions)>);

impl ReadOnlyInputs {
    pub(crate) fn protect(&mut self, path: &Path) -> std::io::Result<()> {
        let meta = std::fs::symlink_metadata(path)?;
        if meta.is_symlink() {
            return Err(std::io::Error::other("symbolic link in command input"));
        }
        if meta.is_dir() {
            for entry in std::fs::read_dir(path)? {
                self.protect(&entry?.path())?;
            }
        }
        let mut permissions = meta.permissions();
        if !permissions.readonly() {
            permissions.set_readonly(true);
            std::fs::set_permissions(path, permissions)?;
            self.0.push((path.to_owned(), meta.permissions()));
        }
        Ok(())
    }
}

impl Drop for ReadOnlyInputs {
    fn drop(&mut self) {
        for (path, permissions) in self.0.drain(..).rev() {
            if std::fs::symlink_metadata(&path).is_ok_and(|m| !m.is_symlink()) {
                let _ = std::fs::set_permissions(path, permissions);
            }
        }
    }
}

/// Everything placeholders can refer to.
#[derive(Debug, Clone)]
pub(crate) struct RunContext {
    pub(crate) id: String,
    pub root: PathBuf,
    pub dir: PathBuf,
    /// A materialized copy of the current version of the subject (may not exist).
    pub subject: PathBuf,
    /// Where a command writes the new subject.
    pub output: PathBuf,
    /// Where a command that names `{lineage}` reports what its output rests on.
    pub(crate) lineage: PathBuf,
    pub cache: PathBuf,
    pub context_file: PathBuf,
    pub inputs: Vec<RunInput>,
    pub(crate) locators: BTreeMap<String, String>,
}

impl RunContext {
    fn single_input(&self) -> Result<&RunInput, String> {
        match self.inputs.as_slice() {
            [only] => Ok(only),
            [] => Err("`{input}` requires an input in `evidence.from`".into()),
            _ => Err("`{input}` is ambiguous with multiple inputs; use `{input.NAME}`".into()),
        }
    }

    fn input(&self, name: &str) -> Option<&RunInput> {
        self.inputs
            .iter()
            .find(|i| i.name == name)
            .or_else(|| self.inputs.iter().find(|i| i.id == name))
            .or_else(|| self.inputs.iter().find(|i| i.reference.target == name))
    }

    fn lookup(&self, p: Placeholder<'_>, allow_env: bool) -> Result<String, String> {
        let path = |p: &Path| p.to_string_lossy().into_owned();
        match p {
            Placeholder::Simple(name) => Ok(match name {
                "output" => path(&self.output),
                "lineage" => path(&self.lineage),
                "subject" => path(&self.subject),
                "root" => path(&self.root),
                "dir" => path(&self.dir),
                "id" => self.id.clone(),
                "cache" => path(&self.cache),
                "context" => path(&self.context_file),
                "input" => path(&self.single_input()?.path),
                other => return Err(format!("unknown placeholder `{{{other}}}`")),
            }),
            Placeholder::SingleInputSnapshot if self.inputs.len() > 1 => self
                .input("snapshot")
                .map(|i| path(&i.path))
                .ok_or_else(|| "no input named snapshot".to_owned()),
            Placeholder::SingleInputSnapshot => self.single_input().map(|i| i.snapshot.clone()),
            Placeholder::Input(n) => self
                .input(n)
                .map(|i| path(&i.path))
                .ok_or_else(|| format!("`{{input.{n}}}` does not name an input")),
            Placeholder::InputSnapshot(n) => self
                .input(n)
                .map(|i| i.snapshot.clone())
                .ok_or_else(|| format!("`{{input.{n}.snapshot}}` does not name an input")),
            Placeholder::Locate(key) if allow_env => self
                .locators
                .get(key)
                .cloned()
                .ok_or_else(|| format!("missing locator value `{key}`")),
            Placeholder::Locate(_) => {
                Err("`{locate.KEY}` placeholders are unavailable while evaluating `locate`".into())
            }
            Placeholder::Env(var) if allow_env => {
                std::env::var(var).map_err(|_| format!("environment variable `{var}` is not set"))
            }
            Placeholder::Env(_) => Err("`{env.NAME}` is not allowed in a locator value".into()),
        }
    }

    /// Expands placeholders in `text`.
    pub(crate) fn expand(&self, text: &str) -> Result<String, String> {
        template::expand(text, |p| self.lookup(p, true))
    }

    fn expand_locator(&self, text: &str) -> Result<String, String> {
        template::expand(text, |p| self.lookup(p, false))
    }

    /// Environment variables describing the run, for programs that prefer them over arguments.
    fn env(&self) -> Vec<(OsString, OsString)> {
        [
            ("EVIDENCE_ID", self.id.clone().into()),
            ("EVIDENCE_ROOT", self.root.clone().into_os_string()),
            ("EVIDENCE_SUBJECT", self.subject.clone().into_os_string()),
            ("EVIDENCE_OUTPUT", self.output.clone().into_os_string()),
            ("EVIDENCE_CACHE", self.cache.clone().into_os_string()),
            (
                "EVIDENCE_CONTEXT",
                self.context_file.clone().into_os_string(),
            ),
        ]
        .into_iter()
        .map(|(k, v)| (OsString::from(k), v))
        .collect()
    }
}

/// Builds the process for `run` (program + arguments) of `spec`.
fn command(
    ctx: &RunContext,
    spec: ExecSpec<'_>,
    run: &[String],
    timeout: Option<Duration>,
    allow_env: bool,
) -> Result<Process, String> {
    let expand = |text: &str| {
        if allow_env {
            ctx.expand(text)
        } else {
            ctx.expand_locator(text)
        }
    };
    let Some((program, args)) = run.split_first() else {
        return Err("`run` is empty".into());
    };
    let cwd = match spec.cwd {
        Some(cwd) => ctx.dir.join(expand(cwd)?),
        None => ctx.dir.clone(),
    };
    // A relative path with a directory part (`./tool`, `bin/tool`) is relative to the working
    // directory; a bare name is looked up on `PATH`.
    let program = PathBuf::from(expand(program)?);
    let program = if program.is_relative() && program.components().count() > 1 {
        cwd.join(program)
    } else {
        program
    };
    let mut process = Process {
        program: program.into_os_string(),
        cwd: Some(cwd),
        env: ctx.env(),
        timeout: spec.timeout.map(|t| t.0).or(timeout),
        ..Process::default()
    };
    for arg in args {
        process.args.push(expand(arg)?.into());
    }
    if allow_env {
        for (k, v) in spec.env {
            process.env.push((k.into(), ctx.expand(v)?.into()));
        }
    }
    Ok(process)
}

/// Runs the command described by `spec`. With `stdout_to`, `stdout = true` sends standard
/// output directly to that file (`{output}`).
pub(crate) fn run_spec(
    ctx: &RunContext,
    spec: ExecSpec<'_>,
    stdout_to: Option<&Path>,
    timeout: Option<Duration>,
) -> Result<(), String> {
    let mut process = command(ctx, spec, spec.run, timeout, true)?;
    if let Some(stdin) = spec.stdin {
        process.stdin_from = Some(ctx.dir.join(ctx.expand(stdin)?));
    }
    if spec.stdout
        && let Some(to) = stdout_to
    {
        process.stdout_to = Some(to.to_path_buf());
    }
    let out = process.run()?;
    if out.success() {
        Ok(())
    } else {
        Err(out.failure(&spec.run[0]))
    }
}

/// Evaluates `reproduce.locate` after a successful run.
pub(crate) fn locate(
    ctx: &RunContext,
    parent: &Command,
    reproduce: &ReproduceCommand,
    timeout: Option<Duration>,
) -> Result<BTreeMap<String, String>, String> {
    let spec = reproduce.exec_spec(parent);
    let mut out = BTreeMap::new();
    for (key, value) in &reproduce.locate {
        let value = match value {
            LocatorValue::Text(text) => template::expand(text, |p| ctx.lookup(p, false))
                .map_err(|e| format!("locator `{key}`: {e}"))?,
            LocatorValue::Command(run) => {
                let output = command(ctx, spec, run, timeout, false)
                    .and_then(|p| p.run())
                    .map_err(|e| format!("locator `{key}`: {e}"))?;
                if !output.success() {
                    return Err(format!("locator `{key}`: {}", output.failure(&run[0])));
                }
                String::from_utf8_lossy(&output.stdout).trim().to_owned()
            }
        };
        out.insert(key.clone(), value);
    }
    Ok(out)
}

/// A process to run (no shell).
#[derive(Debug, Clone, Default)]
struct Process {
    program: OsString,
    args: Vec<OsString>,
    env: Vec<(OsString, OsString)>,
    cwd: Option<PathBuf>,
    /// Feed this file to stdin (stdin is empty otherwise).
    stdin_from: Option<PathBuf>,
    /// Redirect stdout into this file instead of capturing it.
    stdout_to: Option<PathBuf>,
    timeout: Option<Duration>,
}

/// Result of a finished process.
#[derive(Debug, Clone, Default)]
struct Finished {
    /// Exit code (`None` if killed by a signal).
    code: Option<i32>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

impl Finished {
    fn success(&self) -> bool {
        self.code == Some(0)
    }

    fn failure(&self, program: &str) -> String {
        let status = self
            .code
            .map_or_else(|| "a signal".to_owned(), |c| format!("code {c}"));
        let text = String::from_utf8_lossy(&self.stderr);
        let text = text.trim();
        let mut start = text.len().saturating_sub(2000);
        while !text.is_char_boundary(start) {
            start += 1;
        }
        let tail = &text[start..];
        if tail.is_empty() {
            format!("`{program}` exited with {status}")
        } else {
            format!("`{program}` exited with {status}: {tail}")
        }
    }
}

const MAX_CAPTURED_PIPE_BYTES: u64 = 16 * 1024 * 1024;

fn spawn_reader(pipe: impl Read + Send + 'static) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut buf = Vec::new();
        let mut limited = pipe.take(MAX_CAPTURED_PIPE_BYTES);
        let _ = limited.read_to_end(&mut buf);
        // Drain any remaining bytes so the child process does not block on a full pipe.
        let _ = std::io::copy(&mut limited.into_inner(), &mut std::io::sink());
        buf
    })
}

impl Process {
    fn run(&self) -> Result<Finished, String> {
        let program = self.program.to_string_lossy().into_owned();
        let mut command = std::process::Command::new(&self.program);
        command.args(&self.args).stderr(Stdio::piped());
        match &self.stdin_from {
            Some(path) => {
                let file =
                    std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
                command.stdin(file);
            }
            None => {
                command.stdin(Stdio::null());
            }
        }
        for (k, v) in &self.env {
            command.env(k, v);
        }
        if let Some(cwd) = &self.cwd {
            command.current_dir(cwd);
        }
        match &self.stdout_to {
            Some(path) => {
                let file =
                    std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
                command.stdout(file);
            }
            None => {
                command.stdout(Stdio::piped());
            }
        }
        #[cfg(unix)]
        if self.timeout.is_some() {
            command.process_group(0);
        }
        let mut child = command
            .spawn()
            .map_err(|e| format!("cannot run `{program}`: {e}"))?;
        let stdout = child.stdout.take().map(spawn_reader);
        let stderr = child.stderr.take().map(spawn_reader);
        let output_closed = || {
            stdout.as_ref().is_none_or(thread::JoinHandle::is_finished)
                && stderr.as_ref().is_none_or(thread::JoinHandle::is_finished)
        };
        let code = wait(&mut child, self.timeout, output_closed, &program)?.code();
        Ok(Finished {
            code,
            stdout: stdout.and_then(|h| h.join().ok()).unwrap_or_default(),
            stderr: stderr.and_then(|h| h.join().ok()).unwrap_or_default(),
        })
    }
}

fn wait(
    child: &mut Child,
    timeout: Option<Duration>,
    output_closed: impl Fn() -> bool,
    program: &str,
) -> Result<ExitStatus, String> {
    let Some(timeout) = timeout else {
        return child.wait().map_err(|e| format!("`{program}`: {e}"));
    };
    let started = Instant::now();
    let mut sleep = Duration::from_millis(5);
    loop {
        // Descendants can keep the pipes open after the leader exits. Keep the leader's
        // PID reserved until the output closes or we signal its process group.
        if output_closed()
            && let Some(status) = child.try_wait().map_err(|e| format!("`{program}`: {e}"))?
        {
            return Ok(status);
        }
        let remaining = timeout.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            stop(child);
            let limit = jiff::SignedDuration::try_from(timeout)
                .map_or_else(|_| format!("{}s", timeout.as_secs()), |d| format!("{d:#}"));
            return Err(format!("`{program}` did not finish within {limit}"));
        }
        thread::sleep(sleep.min(remaining));
        sleep = (sleep * 2).min(Duration::from_millis(100));
    }
}

fn stop(child: &mut Child) {
    #[cfg(unix)]
    if let Some(group) = i32::try_from(child.id())
        .ok()
        .and_then(rustix::process::Pid::from_raw)
    {
        let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Finds `program` the way the process runner will: a path relative to `dir`, or a name
/// on `PATH`.
pub(crate) fn find_program(program: &str, dir: &Path) -> Option<PathBuf> {
    let executable = |path: &Path| {
        let Ok(meta) = std::fs::metadata(path) else {
            return false;
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            meta.is_file() && meta.permissions().mode() & 0o111 != 0
        }
        #[cfg(not(unix))]
        meta.is_file()
    };
    let candidate = Path::new(program);
    if candidate.components().count() > 1 || candidate.is_absolute() {
        let path = dir.join(candidate);
        return executable(&path).then_some(path);
    }
    let exts: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".EXE;.CMD;.BAT".into())
            .split(';')
            .map(str::to_owned)
            .chain([String::new()])
            .collect()
    } else {
        vec![String::new()]
    };
    std::env::split_paths(&std::env::var_os("PATH")?).find_map(|d| {
        exts.iter()
            .map(|ext| d.join(format!("{program}{ext}")))
            .find(|p| executable(p))
    })
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;

    fn ctx(dir: &Path) -> RunContext {
        RunContext {
            locators: BTreeMap::new(),
            id: "x".into(),
            root: dir.into(),
            dir: dir.into(),
            subject: dir.join("x.txt"),
            output: dir.join("out.txt"),
            lineage: dir.join("lineage.jsonl"),
            cache: dir.join("cache"),
            context_file: dir.join("context.json"),
            inputs: vec![RunInput {
                id: "raw".into(),
                name: "r".into(),
                path: dir.join("raw.json"),
                snapshot: "sha256:00".into(),
                storage: Some(SnapshotStorage::Plain),
                reference: Reference::to("raw"),
                fixed: false,
            }],
        }
    }

    fn cmd(run: &[&str]) -> Command {
        Command {
            run: run.iter().map(|s| (*s).to_owned()).collect(),
            stdout: false,
            stdin: None,
            env: BTreeMap::new(),
            cwd: None,
            timeout: None,
            verify: None,
            reproduce: None,
            refresh: None,
        }
    }

    #[test]
    fn captures_stdout_and_reports_failures() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx(dir.path());
        let mut c = cmd(&[
            "printf",
            "%s|%s|%s",
            "{id}",
            "{input.r.snapshot}",
            "{input.snapshot}",
        ]);
        c.stdout = true;
        run_spec(&ctx, c.exec_spec(), Some(&ctx.output), None).unwrap();
        assert_eq!(
            std::fs::read_to_string(&ctx.output).unwrap(),
            "x|sha256:00|sha256:00"
        );

        let err =
            run_spec(&ctx, cmd(&["ls", "/no/such/path"]).exec_spec(), None, None).unwrap_err();
        assert!(err.contains("`ls` exited with code"), "{err}");
        let err =
            run_spec(&ctx, cmd(&["no-such-program-xyz"]).exec_spec(), None, None).unwrap_err();
        assert!(err.contains("cannot run `no-such-program-xyz`"), "{err}");
    }

    #[test]
    fn feeds_stdin() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx(dir.path());
        std::fs::write(dir.path().join("query.sql"), "select 1").unwrap();
        let mut c = cmd(&["cat"]);
        c.stdout = true;
        c.stdin = Some("query.sql".into());
        run_spec(&ctx, c.exec_spec(), Some(&ctx.output), None).unwrap();
        assert_eq!(std::fs::read_to_string(&ctx.output).unwrap(), "select 1");
    }

    #[test]
    fn times_out() {
        let dir = tempfile::tempdir().unwrap();
        let err = run_spec(
            &ctx(dir.path()),
            cmd(&["sleep", "5"]).exec_spec(),
            None,
            Some(Duration::from_millis(100)),
        )
        .unwrap_err();
        assert!(err.contains("did not finish within"), "{err}");
    }

    #[test]
    fn evaluates_locators_without_secrets() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx(dir.path());
        let parent = cmd(&["true"]);
        let mut repro = ReproduceCommand {
            locate: BTreeMap::new(),
            run: Vec::new(),
            stdout: false,
            stdin: None,
            env: BTreeMap::new(),
            cwd: None,
            timeout: None,
        };
        repro.locate.insert(
            "remote".into(),
            LocatorValue::Text("https://example.com/{id}".into()),
        );
        repro.locate.insert(
            "commit".into(),
            LocatorValue::Command(vec!["printf".into(), "  abc123\n".into()]),
        );
        let loc = locate(&ctx, &parent, &repro, None).unwrap();
        assert_eq!(loc["remote"], "https://example.com/x");
        assert_eq!(loc["commit"], "abc123");

        repro
            .locate
            .insert("token".into(), LocatorValue::Text("{env.HOME}".into()));
        assert!(
            locate(&ctx, &parent, &repro, None)
                .unwrap_err()
                .contains("not allowed")
        );
    }

    #[test]
    fn finds_programs() {
        assert!(find_program("sh", Path::new("/")).is_some());
        assert!(find_program("no-such-program-xyz", Path::new("/")).is_none());
    }
}
