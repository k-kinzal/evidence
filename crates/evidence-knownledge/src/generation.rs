use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Read as _, Seek as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail, ensure};
use clap::{Args, ValueEnum};
use evidence::format::{Claim, ObjectId, Output, Reference, SnapshotStorage};
use jiff::civil::Date;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use span_select::Selector;

use crate::model::{Decision, Entity, Graph, Ontology, Statement, parse_json};

const MAX_INPUT_BYTES: usize = 128 * 1024;
const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
const INSTRUCTIONS: &str = include_str!("extract.md");
const RESPONSE_SCHEMA: &str = include_str!("../schemas/extraction.schema.json");

/// CLI used for structured extraction.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Provider {
    /// Claude Code in print mode.
    Claude,
    /// Codex in non-interactive mode.
    Codex,
}

/// An Evidence subject-and-claims production that extracts a graph.
#[derive(Debug, Args)]
pub struct Generator {
    /// Core's `{context}` file describing the captured input versions and output paths.
    #[arg(long)]
    pub context: PathBuf,
    /// Which CLI to use.
    #[arg(long)]
    pub provider: Provider,
    /// Explicit model ID passed to the CLI.
    #[arg(long)]
    pub model: String,
    /// Name of the ontology input in the production.
    #[arg(long, default_value = "ontology")]
    pub ontology: String,
    /// Maximum time to wait for the provider in seconds.
    #[arg(long, default_value_t = 120, value_parser = clap::value_parser!(u64).range(1..=3600))]
    pub timeout_seconds: u64,
}

#[derive(Debug, Deserialize)]
struct Context {
    version: u32,
    writes: Vec<Output>,
    namespace: String,
    output: PathBuf,
    claims: PathBuf,
    inputs: Vec<Input>,
}

#[derive(Debug, Deserialize)]
struct Input {
    name: String,
    path: PathBuf,
    snapshot: ObjectId,
    storage: Option<SnapshotStorage>,
    reference: Reference,
}

#[derive(Debug)]
struct Source<'a> {
    input: &'a Input,
    text: String,
}

impl Source<'_> {
    fn visible(&self) -> Result<&str> {
        match self.input.reference.selector() {
            Some(selector) => Ok(selector.extract(&self.text)?),
            None => Ok(&self.text),
        }
    }

    fn reference(&self, select: Option<Selector>) -> Reference {
        let mut reference = self.input.reference.detail();
        reference.alias = None;
        reference.select = select;
        Reference::Detailed(reference)
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Extraction {
    entities: Vec<ExtractedEntity>,
    statements: Vec<ExtractedStatement>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExtractedEntity {
    id: String,
    class: String,
    label: String,
    definition: String,
    aliases: Vec<String>,
    decision: Option<Decision>,
    sources: Vec<SourceQuote>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExtractedStatement {
    id: String,
    subject: String,
    predicate: String,
    object: String,
    note: Option<String>,
    valid_from: Option<Date>,
    valid_until: Option<Date>,
    sources: Vec<SourceQuote>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceQuote {
    input: String,
    quote: String,
}

#[derive(Serialize)]
struct Claims {
    claims: Vec<Claim>,
}

/// Extract a graph using only the captured public inputs and write both staged outputs.
pub fn generate(options: &Generator) -> Result<()> {
    ensure!(!options.model.trim().is_empty(), "a model ID is required");
    ensure!(
        (1..=3600).contains(&options.timeout_seconds),
        "timeout must be between 1 and 3600 seconds"
    );
    let context: Context = serde_json::from_reader(File::open(&options.context)?)
        .context("read Evidence run context (input storage and reference metadata are required)")?;
    ensure!(
        context.version == 1,
        "unsupported Evidence run context version"
    );
    ensure!(
        context.writes.contains(&Output::Subject) && context.writes.contains(&Output::Claims),
        "generation requires a production that writes both subject and claims"
    );

    let mut sources = BTreeMap::new();
    let mut remaining = MAX_INPUT_BYTES;
    for input in &context.inputs {
        ensure!(
            input.storage == Some(SnapshotStorage::Plain),
            "input `{}` is not a public snapshot",
            input.name
        );
        let text = read_text(&input.path, remaining).with_context(|| {
            format!(
                "read captured text input `{}` (total limit {MAX_INPUT_BYTES} bytes)",
                input.name
            )
        })?;
        remaining -= text.len();
        if input.reference.path().is_none() {
            ensure!(
                ObjectId::of(text.as_bytes()) == input.snapshot,
                "captured input `{}` changed",
                input.name
            );
        }
        ensure!(
            sources
                .insert(input.name.as_str(), Source { input, text })
                .is_none(),
            "duplicate input name"
        );
    }
    let ontology_source = sources
        .remove(options.ontology.as_str())
        .context("the production must declare an ontology input")?;
    ensure!(
        ontology_source.input.reference.selector().is_none(),
        "the ontology input must select a complete JSON file"
    );
    let ontology: Ontology =
        parse_json(&ontology_source.text).context("parse captured ontology")?;
    ontology.validate()?;
    ensure!(
        !sources.is_empty(),
        "declare at least one text source input in addition to the ontology"
    );

    let documents: BTreeMap<_, _> = sources
        .iter()
        .map(|(name, source)| {
            Ok((
                *name,
                source
                    .visible()
                    .with_context(|| format!("select text from input `{name}`"))?,
            ))
        })
        .collect::<Result<_>>()?;
    let prompt = format!(
        "{INSTRUCTIONS}\n\n{}",
        json!({"ontology": ontology, "documents": documents})
    );
    let extraction = run_provider(options, &prompt)?;
    let (graph, claims) = assemble(
        extraction,
        ontology,
        &ontology_source,
        &sources,
        &context.namespace,
    )?;
    write_json(&context.output, &graph)?;
    write_json(&context.claims, &Claims { claims })?;
    Ok(())
}

fn assemble(
    extraction: Extraction,
    ontology: Ontology,
    ontology_source: &Source<'_>,
    sources: &BTreeMap<&str, Source<'_>>,
    namespace: &str,
) -> Result<(Graph, Vec<Claim>)> {
    let mut graph = Graph {
        version: 1,
        ontology,
        entities: BTreeMap::new(),
        statements: BTreeMap::new(),
    };
    let mut claims = vec![claim(
        namespace,
        "ontology",
        "/ontology".into(),
        vec![ontology_source.reference(None)],
    )];
    for entity in extraction.entities {
        let id = entity.id;
        ensure!(
            graph
                .entities
                .insert(
                    id.clone(),
                    Entity {
                        class: entity.class,
                        label: entity.label,
                        definition: entity.definition,
                        aliases: entity.aliases,
                        decision: entity.decision,
                    }
                )
                .is_none(),
            "duplicate entity `{id}`"
        );
        claims.push(claim(
            namespace,
            &format!("entities.{id}"),
            format!("/entities/{id}"),
            references(&entity.sources, sources).with_context(|| format!("entity `{id}`"))?,
        ));
    }
    for statement in extraction.statements {
        let id = statement.id;
        ensure!(
            graph
                .statements
                .insert(
                    id.clone(),
                    Statement {
                        subject: statement.subject,
                        predicate: statement.predicate,
                        object: statement.object,
                        note: statement.note,
                        valid_from: statement.valid_from,
                        valid_until: statement.valid_until,
                    }
                )
                .is_none(),
            "duplicate statement `{id}`"
        );
        claims.push(claim(
            namespace,
            &format!("statements.{id}"),
            format!("/statements/{id}"),
            references(&statement.sources, sources).with_context(|| format!("statement `{id}`"))?,
        ));
    }
    ensure!(
        !graph.entities.is_empty(),
        "the model returned no grounded entities"
    );
    graph.validate()?;
    claims.sort_by(|left, right| left.id.cmp(&right.id));
    Ok((graph, claims))
}

fn references(
    quotes: &[SourceQuote],
    sources: &BTreeMap<&str, Source<'_>>,
) -> Result<Vec<Reference>> {
    ensure!(
        !quotes.is_empty(),
        "each item needs at least one source quote"
    );
    let mut seen = BTreeSet::new();
    let mut references = Vec::new();
    for quote in quotes {
        let source = sources
            .get(quote.input.as_str())
            .context("quote names an undeclared source")?;
        ensure!(!quote.quote.trim().is_empty(), "empty source quote");
        ensure!(
            source.visible()?.contains(&quote.quote),
            "quote does not occur in supplied text"
        );
        let selector = Selector::TextFragment(format!(
            "text={}",
            utf8_percent_encode(&quote.quote, NON_ALPHANUMERIC)
        ));
        ensure!(
            selector.resolve(&source.text).is_ok(),
            "quote must occur exactly once in the captured file"
        );
        let reference = source.reference(Some(selector));
        if seen.insert(reference.key()) {
            references.push(reference);
        }
    }
    references.sort_by_key(Reference::key);
    Ok(references)
}

fn claim(namespace: &str, id: &str, pointer: String, evidence: Vec<Reference>) -> Claim {
    Claim {
        id: format!("{namespace}.{id}"),
        select: Selector::JsonPointer(pointer),
        evidence,
        note: None,
        broad: None,
    }
}

fn run_provider(options: &Generator, prompt: &str) -> Result<Extraction> {
    let dir = tempfile::tempdir()?;
    let output = dir.path().join("response.json");
    let schema = dir.path().join("schema.json");
    let mut stdin = tempfile::tempfile()?;
    stdin.write_all(prompt.as_bytes())?;
    stdin.rewind()?;
    let mut command = match options.provider {
        Provider::Claude => {
            let mut command = Command::new("claude");
            command
                .args([
                    "--print",
                    "--safe-mode",
                    "--strict-mcp-config",
                    "--tools",
                    "",
                    "--no-session-persistence",
                    "--output-format",
                    "json",
                    "--json-schema",
                    RESPONSE_SCHEMA,
                    "--model",
                    &options.model,
                ])
                .stdout(File::create(&output)?);
            command
        }
        Provider::Codex => {
            std::fs::write(&schema, RESPONSE_SCHEMA)?;
            let mut command = Command::new("codex");
            command
                .args([
                    "-a",
                    "never",
                    "exec",
                    "--ephemeral",
                    "--ignore-user-config",
                    "--ignore-rules",
                    "--skip-git-repo-check",
                    "--sandbox",
                    "read-only",
                    "--disable",
                    "shell_tool",
                    "--disable",
                    "unified_exec",
                    "--disable",
                    "apps",
                    "--disable",
                    "plugins",
                    "-c",
                    "web_search=\"disabled\"",
                    "--model",
                    &options.model,
                ])
                .arg("--output-schema")
                .arg(&schema)
                .arg("--output-last-message")
                .arg(&output)
                .arg("-")
                .stdout(Stdio::null());
            command
        }
    };
    command
        .current_dir(dir.path())
        .stdin(stdin)
        .stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    for (key, _) in
        std::env::vars_os().filter(|(key, _)| key.to_string_lossy().starts_with("EVIDENCE_"))
    {
        command.env_remove(key);
    }
    let program = command.get_program().to_string_lossy().into_owned();
    let mut child = command
        .spawn()
        .with_context(|| format!("start {program} CLI"))?;
    let deadline = Instant::now() + Duration::from_secs(options.timeout_seconds);
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(
                status.success(),
                "{program} CLI exited with {status}; verify CLI authentication and model access"
            );
            break;
        }
        if Instant::now() >= deadline {
            stop_provider(&mut child);
            bail!("{program} CLI timed out");
        }
        thread::sleep(Duration::from_millis(50));
    }
    let response =
        read_text(&output, MAX_RESPONSE_BYTES).context("read structured model response")?;
    let mut value: Value = parse_json(&response).context("parse structured model response")?;
    if matches!(options.provider, Provider::Claude) {
        ensure!(
            value["is_error"].as_bool() == Some(false),
            "Claude reported a failed extraction"
        );
        value = value
            .get_mut("structured_output")
            .context("Claude returned no structured output")?
            .take();
    }
    serde_json::from_value(value).context("decode structured extraction")
}

fn stop_provider(child: &mut std::process::Child) {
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

fn read_text(path: &Path, max: usize) -> Result<String> {
    ensure!(
        std::fs::symlink_metadata(path)?.is_file(),
        "expected a regular file"
    );
    let file = File::open(path)?;
    let mut text = String::new();
    file.take(max as u64 + 1).read_to_string(&mut text)?;
    ensure!(text.len() <= max, "text exceeds the size limit");
    Ok(text)
}

fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    let mut file = File::create(path)?;
    serde_json::to_writer_pretty(&mut file, value)?;
    writeln!(file)?;
    Ok(())
}
