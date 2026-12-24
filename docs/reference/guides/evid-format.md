# Evidence File Format

## Name

evid - the evidence file format, `<subject>.evid`

## Synopsis

```toml
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"  # required
id = "<evidence id>"             # optional; Ledger issues ev_<32hex> when omitted
subject = "<path>"               # default: this file's path without .evid
format = "json" | "jsonl" | "yaml" | "toml" | "xml" | "html" | "csv" | "tsv" | "markdown" | "text" | "directory" | "binary"
schema = "<path>" | { ... } | true | false
visibility = "public" | "confidential" | "local"

[evidence]                       # single [evidence] or multiple [[evidence]]
id = "<entry id>"                # optional
at = "<selector>" | { ... }      # optional (manual citations only; omitted = whole subject)
from = "<reference>" | [<reference>, ...] | { <name> = "<reference>", ... }
by = "<command name>"            # optional; names [commands.<name>]
note = "..."
unreliable = "<reason>"          # optional; the evidence exists but cannot be relied on

[commands.<name>]
run = ["<program>", "<arg>", ...]
stdout = true | false
stdin = "<path>"
env = { NAME = "<value>" }
cwd = "<path>"
timeout = "<duration>"

[commands.<name>.verify]
run = ["<program>", "<arg>", ...]  # also stdin, env, cwd, timeout

[commands.<name>.reproduce]
locate = { <key> = "<value>" | ["<program>", "<arg>", ...] }
run = ["<program>", "<arg>", ...]  # also stdout, stdin, env, cwd, timeout

[commands.<name>.refresh]
interval = "<duration>"

[meta]
title = "..."
description = "..."
tags = ["..."]
author = "..."

[meta.wiki]
kind = "article" | "category" | "term"
aliases = ["..."]
categories = ["..."]
hidden = true | false
```

A template adds `[each]`, and its other keys may contain `${/pointer}` placeholders:

```toml
[each]
id = "<template id>"             # optional; Ledger issues ev_<32hex> when omitted
from = "<reference>"             # the knowledge whose version supplies the items
key = "<JSON Pointer>"           # each item's key; or
by = "<item reader name>"        # an item reader supplied by the application
```

## Description

An evidence file is a TOML document that binds one subject to its structural schema
contract, confidentiality boundary, evidence declarations (manual citations or automated
command lifecycles), and optional metadata. The subject and its definition together are one
piece of *knowledge*. When definitions follow mechanically from data, a single
[template](#templates-each) renders one definition per item instead. Every key in the format is
described below, along with how Evidence uses it and the diagnostics reported when a value is
invalid.

The JSON Schema for the format is `schemas/v1/evid.schema.json` in the Evidence repository
(`$id`: `https://evidence-cli.github.io/schemas/v1/evid.schema.json`). It is generated from
the Rust types that `evidence` reads, so an editor that validates TOML against JSON Schema
catches most mistakes as you type. `evidence` itself checks every file against this schema,
then against file-local rules (unique keys, placeholders, command references), and finally
against the rest of the project (unknown references, cycles, subject schemas).
`evidence status` lists every problem; see [Diagnostics](#diagnostics).

An evidence file holds only the *definition*: what you write. Everything Evidence records
about the knowledge (run records, adopted versions, pins, and failed attempts) is stored under
`.evidence/`, never in the evidence file, so the file remains hand-editable and
reviewable. A change to the definition is also recorded: `evidence update` writes a
`define` record to the evidence ID's history (see
[Viewing the History](../../book/basics/viewing-history.md)).

### Where Evidence Files Live

The usual layout is a *sidecar*: the subject's path followed by `.evid`.

| Subject | Evidence file |
|---|---|
| `reports/triage.md` | `reports/triage.md.evid` |
| `findings/raw.json` | `findings/raw.json.evid` |
| `src/docs/` (a directory) | `src/docs.evid` |

The `subject` key places the subject elsewhere.

`evidence` discovers evidence files by walking the project from its root (the directory
containing `.evidence/`). Every file whose name ends in `.evid` (and is longer than
`.evid`) is treated as an evidence file, with these exceptions:

- Hidden files and directories, and `.evidence/` itself, are skipped.
- A directory that is a subject (a directory with a sidecar `<dir>.evid`) is not entered,
  so a synchronized repository may contain `.evid` files of its own.
- Paths matching a gitignore-style pattern in a `.evidenceignore` file, or in
  [`discovery.ignore`](config-file.md#discoveryignore), are skipped. `.gitignore` files are
  not consulted.

### Editable and Produced Subjects

A subject is *produced* when an evidence entry declares `by = "<name>"`, naming a
`[commands.<name>]` definition; its current version is the one the last successful run
adopted. Otherwise, a subject is *editable*: you edit it directly, its current version is
whatever the file holds, and `evidence update --pin` records it. This distinction governs
how almost every other key behaves: a produced subject changed by hand is reported as
`modified` and replaced by the next update, while an editable subject with stale citations
waits for you to review and pin it. See
[Recording Knowledge](../../book/basics/recording-knowledge.md).

## Top-Level Keys

### `"$schema"`

String, required. Must equal `"https://evidence-cli.github.io/schemas/v1/evid.schema.json"`.
It declares the v1 format version and enables JSON Schema validation in editors. Any other
value is an error:

```text
error[version] findings/raw.json.evid:1 (/$schema): unsupported `$schema` `...` (expected `https://evidence-cli.github.io/schemas/v1/evid.schema.json`)
```

### `id`

String, optional. An explicit identifier or alias, unique within the project, made of
lowercase letters, digits, `.`, `_`, and `-`, starting with a letter or digit (at most 128
bytes).

When `id` is omitted, Ledger issues an opaque identifier of the form `ev_<32hex>` when the
file is registered, and other evidence files address the knowledge by its subject path (relative
to the referencing `.evid` directory using `./` or `../`, or relative to the project root).
When `id` is set, commands, references, and history can address the knowledge by that ID as well
as by path. Renaming an explicit `id` starts a new history. A second file with the same ID
is an error:

```text
error[duplicate-id] b/y.md.evid: id `same` is already used by a/x.md.evid
```

### `subject`

String, optional. The path to the subject, either relative to the evidence file's directory
or absolute. It defaults to the evidence file's own path without `.evid`. The value must
not be empty and must not end in `.evid`. Two evidence files cannot describe the same
subject:

```text
error[duplicate-subject] b/z.evid /subject: a/x.md is already described by a/x.md.evid
```

A subject outside the project is allowed, but a checkout of the project does not contain
it:

```text
warning[subject-outside-project] out.evid /subject: the subject /tmp/elsewhere.md is outside the project: a checkout of the project alone does not contain it
```

An editable subject that does not yet exist produces a `missing-subject` warning.

### `format`

String, optional. The subject format, which determines how selectors, schemas, and coverage
read the subject. When omitted, the format is inferred from the subject path:

| Value | Meaning | Inferred from |
|---|---|---|
| `json` | JSON document | `.json` |
| `jsonl` | JSON Lines, one JSON value per line | `.jsonl`, `.ndjson` |
| `toml` | TOML document | `.toml` |
| `yaml` | YAML document | `.yaml`, `.yml` |
| `xml` | XML document | `.xml`, `.svg`, `.xhtml`, `.rss`, `.atom` |
| `html` | HTML document | `.html`, `.htm` |
| `csv` | Comma-separated records | `.csv` |
| `tsv` | Tab-separated records | `.tsv` |
| `markdown` | Markdown text | `.md`, `.markdown` |
| `text` | Plain text | `.txt`, `.log`, `.sql`, `.rs`, `.py`, `.go`, `.js`, `.ts`, `.sh` |
| `directory` | A directory | a path that is an existing directory |
| `binary` | Opaque binary data | any other extension |

Extensions are matched case-insensitively. Text formats support selectors and coverage.
Address a file inside a directory subject through the path component of a
[reference](#references).

### `schema`

Optional structural JSON Schema contract that the subject must satisfy, checked during
inspection (`evidence status`) and before adoption (`evidence update`). For `jsonl`, the
schema applies to each line. `schema` accepts three forms:

- **File path**: a string naming a JSON Schema file (resolved relative to the `.evid`
  directory when starting with `./` or `../`, otherwise tried relative to the `.evid`
  directory and then relative to the project root). Local `$ref` files are resolved and
  included in the command fingerprint.
- **Inline JSON Schema**: a TOML table (for example, `[schema]` or an inline table)
  representing a JSON Schema object.
- **Boolean schema**: `true` (accepts every value) or `false` (rejects every value).

```toml
schema = "schemas/findings.schema.json"
```

```toml
[schema]
type = "object"
required = ["findings"]
```

### `visibility`

String, optional: `"public"`, `"confidential"`, or `"local"`. Declares the confidentiality
and distribution boundary for snapshots of this subject:

| Value | Meaning |
|---|---|
| `"public"` | Public plaintext snapshots. Permitted only when every dependency is known and public. |
| `"confidential"` | Encrypted confidential snapshots. Each snapshot is encrypted under a fresh random data encryption key (DEK) dual-wrapped for both project-key holders and holders of the exact confidential dependency snapshots. |
| `"local"` | Encrypted snapshots kept on the originating worktree; content bytes are never transferred to other peers. Other peers see the record and the reason content is unavailable (`local-only`). |

When `visibility` is omitted, storage follows the project default (`store.encryption`,
which defaults to `true`) and the subject's dependencies. Confidentiality propagates along
the dependency graph: any confidential or unknown dependency forces confidential storage,
and requesting `visibility = "public"` when a dependency is confidential or unknown fails
before adoption.

In a project with `store.encryption = false`, requesting `visibility = "confidential"` or
depending on a confidential or unknown source fails before adoption. See
[Storage Policy](../../book/customizing/storage-policy.md) and
[Snapshot Encryption](../../book/internals/encryption.md).

### Tables

The remaining top-level keys are tables and arrays of tables, each described in its own
section: [`[evidence]` / `[[evidence]]`](#evidence) for manual citations and automated
generation; [`[commands.<name>]`](#commands) for command lifecycles, verification,
reproduction, and refresh schedules; [`[meta]`](#meta) for generic metadata opaque to
Evidence Core; and [`[each]`](#templates-each), which makes the document a template.

Unknown keys are errors:

```text
error[schema] w.md.evid: unknown field `colour`
```

## Templates (`[each]`)

When definitions follow mechanically from data, such as one checkout per repository in an
inventory, write one template instead of one evidence file per item. A document with an
`[each]` table is a template. Evidence evaluates it against the current version of the
knowledge named in `each.from`. It renders one definition per item and records each definition
in the Ledger. No evidence file is written for them.

Suppose `repos.json.evid` fetches an inventory such as
`{"repositories":[{"id":42,"url":"https://example.org/team/guide.git"}]}`. The template
`checkouts.evid` declares a checkout per repository:

```toml
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
subject = "repos/${/id}"
format = "directory"

[each]
from = "./repos.json#json:/repositories"
key = "/id"

[evidence]
by = "clone"

[commands.clone]
run = ["git", "clone", "--", "${/url}", "{output}"]

[commands.clone.reproduce]
```

A project-wide `evidence update` fetches the inventory, evaluates the template, and runs the
new checkout in the same update. For ID `42`, the rendered knowledge owns the directory
`repos/42`. The inventory's own evidence file says nothing about the checkouts. The dependency is
declared by the template that relies on the inventory.

| Key | Type | Meaning |
|---|---|---|
| `each.from` | [reference](#references) | The knowledge whose version supplies the items. With `key`, an optional `json:` selector picks the array inside a JSON subject; the default is the whole subject. |
| `each.key` | JSON Pointer | Each item's key: a nonempty string or an integer (written as a decimal string). Keys must be unique. |
| `each.by` | string | The name of an item reader supplied by the application, used instead of `key`. |
| `each.id` | string | Optional alias of the template itself. |

Everything outside `[each]` describes the definition of every item. In its strings,
`${/pointer}` inserts the string, number, or boolean at that JSON Pointer in the item as text,
for example `${/remote/url}`. A placeholder can stand for any value of the definition,
including a fixed choice such as `visibility = "${/visibility}"` or `format = "${/format}"`.
Where the definition expects a boolean or a number, a string that is exactly one placeholder
takes the item's own value, as in `stdout = "${/capture}"`. Substituted command arguments stay
literal even when they contain braces. Placeholders such as `{output}` are expanded when the
command runs. The top-level `id` is each item's alias, so it needs a placeholder. A template
must declare `subject`, and relative paths in it resolve against the template's directory.

Evidence checks the template when it is discovered, with each placeholder standing for an
arbitrary value, so a mistake is reported before any item exists. A value that a placeholder
supplies is checked for each item, and an item whose value does not fit fails the evaluation.
The JSON Schema accepts a placeholder wherever a template has a value, so an editor validates
templates as well.

Each rendered definition has its own Ledger ID, derived from the template's Ledger ID and the
key, and its own history. Reordering items, renaming the subject path, or editing the template
keeps the ID. A new version of the definition is recorded only when the rendered definition
changes. A key that disappears retires its knowledge and keeps its working subject and
history. Reintroducing the key continues the same history. Deleting the template retires
everything it rendered. If the input is not valid, keys repeat, or a rendered definition is
invalid, the whole evaluation fails and nothing changes. A generated input that would fail the
evaluation is not adopted.

The rendered knowledge's `derivation` records the template and its revision, the input and the
exact snapshot its items came from, the snapshot's storage class, and the key. The graph exposes
`(knowledge:Evidence)-[:DEFINED_BY]->(template:Template)-[:READS]->(input:Evidence)`. Naming the
template in `evidence update checkouts.evid` selects everything it rendered. Rendered knowledge
from a confidential input is confidential and cannot request `visibility = "public"`. Rendered
knowledge from a local input is local. A template may read knowledge that another template
rendered.

A Rust application can read other input formats by implementing Core's `ItemReader` trait. It
returns the keyed items of the exact input bytes. The application registers the reader with
`ItemReaders::register` and opens the project with `Project::open_with_readers`. A `Client`
exposes the same registry through `item_readers_mut()`. A template selects the reader with
`each.by = "my-app/sections-v1"`. Use a new name when the reader's meaning changes. A participant
without the reader can still inspect the recorded definitions and their history.
Updating reports the missing reader and keeps the recorded knowledge.

## Evidence

Evidence declarations bind the subject (or parts of it) to its grounds. Use a single
`[evidence]` table when there is one declaration, or `[[evidence]]` when there are
multiple. Each entry is either an **automated** declaration (sets `by`) or a **manual
citation** (omits `by`).

| Key | Type | Default | Meaning |
|---|---|---|---|
| `id` | string | none | Optional identifier, unique within the file. Letters, digits, `.`, `_`, `-`, starting with a letter or digit (at most 128 bytes). |
| `at` | [selector](#selectors) | whole subject | Range of the subject this citation covers. Allowed on manual citations only; automated entries always produce the whole subject. |
| `from` | [references](#references) | none | Grounds this entry rests on: a single reference, a list of references, or (for automated entries only) a named map `{ name = "<reference>" }`. Required on manual citations without `unreliable`. |
| `by` | string | none | Name of the `[commands.<name>]` lifecycle that produces or acquires the subject. At most one entry in a file may set `by`. |
| `note` | string | none | Free-form note explaining the grounds, reasoning, or caveats. Part of the definition. |
| `unreliable` | string | none | Why this evidence cannot be relied on. Inherited by whatever rests on the covered range. See [Unreliable Evidence](#unreliable-evidence-unreliable). |

### Automated Entries (`by`)

An entry with `by = "<name>"` declares that `[commands.<name>]` produces the whole subject
from the inputs listed in `from` (if any). At most one entry in an evidence file may set
`by`, and it cannot set `at`.

```toml
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"

[evidence]
from = "findings/raw.json"
by = "summarize"

[commands.summarize]
run = ["summarize", "{input}", "{output}"]
```

When a command reads multiple inputs, pass a list or a named map in `from`:

```toml
[evidence]
from = { raw = "findings/raw.json#json:/findings/0", policy = "../policy.md" }
by = "triage"

[commands.triage]
run = ["triage", "{input.raw}", "{input.policy}", "{output}"]
```

For positional inputs (a single reference or a list), each input's placeholder name is its
target ID if it has no `/` or `.`, or its file stem otherwise (for example,
`findings/raw.json` becomes `{input.raw}`). When a single input is declared, `{input}` and
`{input.snapshot}` also work directly. If two positional inputs would share the same name,
use a named map (`from = { first = "...", second = "..." }`).

An automated entry cannot read the current version of its own subject as an input
(`error[self-input]`); use `{subject}` or a fixed revision instead. Automated entries whose
inputs form a loop across files are rejected (`error[cycle]`). An input that is produced
but has not run yet triggers an `input-not-ready` warning.

### Manual Citations (`from`)

An entry without `by` is a manual citation (also called a *claim*): it states that the
range selected by `at` (or the whole subject when `at` is omitted) rests on the grounds in
`from`. `from` is required, unless the entry is
[marked `unreliable`](#unreliable-evidence-unreliable), and accepts a single reference or a list of references and
[queries](#queries-query) (named maps are reserved for automated commands).

Each manual citation has a stable key within its file: its explicit `id` if given, or its
normalized `at` selector string (or `"whole"` when `at` is omitted). Two manual citations
cannot share the same key; combine their `from` references or give each entry a distinct
`id`.

```toml
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "doc"

[[evidence]]
id = "impact"
at = "heading:## Impact"
from = "src.json#json:/findings/0"

[[evidence]]
id = "background"
at = "heading:Background"
from = ["src.json"]
```

### Queries (`query`)

A list in `from` can contain `{ query = "..." }`: a GQL query that names a space of knowledge
instead of one target. Evidence reports when something is added to the space.

```toml
[[evidence]]
id = "auth"
at = "heading:## Authentication"
from = [
  "requirements",
  { query = "MATCH (c:Claim)-[:CITES]->(:Evidence {id: 'requirements'}) RETURN c" },
]
```

The query runs on the graph of [`evidence graph`](../evidence-graph.md), without `SELECTS`
and `INHERITS_UNRELIABLE` edges, so you can try it there first. It must `RETURN` nodes: `Evidence` nodes to be told about
new files, `Claim` nodes to be told about new manual entries. `LIMIT` is not allowed, and the
entry's own file is never part of the space.

`evidence update --pin` records what the query selects. When it later selects anything else, the
citation becomes *suspect*:

```text
suspect  design  design.md
  evidence `auth`: `adr/sso.md#scope` is newly selected since the pin
```

Edits to what was selected, and removals, change nothing; cite a target directly when its
content matters. A query that selects nothing draws a `query-empty` warning, since a misspelt
property also matches nothing.

### Unreliable Evidence (`unreliable`)

When you turn a document into data, some values have a source and some are your own judgment.
Mark the latter with the reason, instead of leaving them without an entry or citing something
that does not support them:

```toml
# vendors.json.evid
[[evidence]]
id = "acme-price"
at = "json:/0/price"
from = "./quote.txt"

[[evidence]]
id = "acme-risk"
at = "json:/0/risk"
unreliable = "Placeholder until the audit report arrives."
```

The reason is required and is free text, so it can say whether the value is an estimate, a
placeholder, or taken from a doubtful source. A marked claim may omit `from`. An entry with `by`
can be marked too, for example when a model extracted the data; the mark then covers everything
the command produces.

Every claim that cites a marked range, and every command that reads one, inherits the mark, and so
does whatever rests on those. The selected ranges decide: citing `vendors.json#json:/0/price` does
not inherit the mark on `/0/risk`, even when both are on one line, but citing `#json:/0` or the
whole file does. In CSV and TSV, mark a field with `csv:cell=ROW,COLUMN`. Select narrowly, or one
marked value makes every citation of the file unreliable.

The mark does not affect freshness. Adding, changing, or removing it changes the definition of a
claim, which then needs a new pin; citing claims stay as they are, and a command is not run again.
To clear an inherited mark, replace the marked entry's evidence and remove its `unreliable` key, or
cite a better source.

[`evidence status`](../evidence-status.md) lists the entries that are marked or inherit a mark,
[`evidence graph`](../evidence-graph.md) can query them, and
[`allow_unreliable`](../evidence-assess.md#configuration) makes `evidence assess verify` reject them.

#### Narrowing a Mark Through a Command (`{lineage}`)

A command that reads a marked record makes its whole output unreliable, because Evidence does not
know what the command does. Let the command say which part of the output comes from where by adding
`{lineage}` to `run`:

```toml
# west.csv.evid
[evidence]
from = "./orders.csv"
by = "extract"

[commands.extract]
run = ["python3", "extract.py", "{input}", "{output}", "{lineage}"]
```

`{lineage}` becomes the path of a file that does not exist yet, like `{output}`. The command writes
one JSON value per line to it:

```jsonl
{"version":1,"complete":["orders"]}
{"at":"csv:row=1","from":[]}
{"at":"csv:row=2","from":["orders#csv:row=5"]}
{"at":"csv:row=3","from":["orders#csv:row=2","orders#csv:row=7"]}
{"from":["orders#csv:cell=2,2"]}
```

- `at` selects a part of the output, and `from` lists the parts of the inputs it rests on. An
  aggregate lists every record it covers.
- Leave out `at` when a value affects the whole output, for example because it decided which
  records were selected, how they were grouped, or how they were ranked.
- `complete` names inputs whose every influence is listed. Only then is a marked part that no line
  names harmless. Without it, such a mark reaches the whole output.
- Describe every line of the output. A line you leave out inherits every mark that reaches the
  output. Use `"from": []` for a line that rests on no input, such as a header.

`schemas/lineage.schema.json` defines each line. If the file is missing or invalid, or names a part
that does not exist, the run fails and the adopted version stays. Evidence cannot check that the
report is true, so messages about such a mark end with `according to the command`. The report can be
up to 1 MiB, roughly 20,000 lines like the ones above.

### Pins and Staleness

A manual citation is *pinned* when it is confirmed against specific versions:
`evidence update --pin` records the subject version, a hash of the covered range, and the
version and selected part of every reference in `from`. From then on, Evidence compares the
current state against the pin, and the citation becomes stale when any of the following
occurs:

- It was never pinned (``not pinned yet; run `evidence update --pin` ``).
- Its definition changed (`the claim definition changed since it was pinned`).
- The text of its covered range changed (`the claimed range changed since it was pinned`).
- The selected part of a reference changed (`` `src.json#json:/findings/0` changed since the pin ``).

Only the selected part counts. In the example above, changing the second finding of
`src.json` makes only `background` stale:

```text
stale    doc  doc.md
  claim `background`: `src.json` changed since the pin
```

A citation is *broken* rather than stale when something cannot be resolved: an unknown
target, a selector that matches nothing, an invalid query, or a revision that is not in the
object store.
Broken citations are also reported as `claim-broken` errors.

## Commands

Command lifecycles live under `[commands.<name>]` and are bound to the subject by an
evidence entry with `by = "<name>"`. Evidence has no built-in knowledge of any data source:
it runs the command, verifies and captures what it writes, and records how the result was
produced (the definition, input versions, and locator values). That record is the evidence
for generated knowledge. See
[Recording Knowledge](../../book/basics/recording-knowledge.md).

Command names consist of lowercase letters, digits, `.`, `_`, and `-`, starting with a
letter or digit. A `[commands.<name>]` table not referenced by any `evidence.by` produces a
`command-unused` warning.

| Key | Type | Default | Meaning |
|---|---|---|---|
| `run` | array of strings | required | Program and arguments (executed without a shell). |
| `stdout` | boolean | `false` | Capture standard output directly to `{output}`. |
| `stdin` | string | none | File fed to standard input, relative to the `.evid` directory. |
| `env` | table of strings | `{}` | Extra environment variables for the program. |
| `cwd` | string | evidence file's directory | Working directory, relative to the `.evid` directory. |
| `timeout` | [duration](#durations) | `execution.timeout` | Terminate the program after this duration. |
| `verify` | table | none | Optional `[commands.<name>.verify]` check run before adoption. |
| `reproduce` | table | none | Optional `[commands.<name>.reproduce]` lifecycle for recording version locators and reacquiring specific versions. |
| `refresh` | table | none | Optional `[commands.<name>.refresh]` schedule. |

### When a Command Runs

A plain `evidence update` runs a command when any of the following conditions holds,
reporting the reason next to the result:

- It has never run (`never run`).
- Its own definition, visibility policy, format, or subject `schema` changed since the last
  run.
- The selected content of an input changed (``input `first` changed (sha256:... -> sha256:...)``).
- Its `refresh.interval` elapsed (`interval 2s elapsed since ...`).
- The produced subject on disk differs from the adopted version (`subject differs from the adopted version ...`).

Naming the knowledge as a target (`evidence update raw`) runs it even when it is current
(`requested`), and `--force` runs every selected command (`forced`). Commands run in
dependency order, so each command runs after the commands that write its inputs. A run
whose output matches the adopted version byte for byte is reported as `unchanged` and
adopts nothing new.

A run writes to a temporary path. Its result is checked against `schema` (when declared)
and `[commands.<name>.verify]` (when declared) and adopted only if all checks pass and the
command exits with status `0`; adoption of the subject and run record happens atomically.
A failed attempt is recorded separately and leaves the adopted version and run record
unchanged; `evidence status` reports the knowledge as `failed` until a run succeeds.

### `run`, `stdout`, `stdin`, `env`, `cwd`, `timeout`

`run` is a non-empty array of strings: the first element is the program and the rest are
its arguments. The program runs without a shell, so pipelines, redirections, and `$VAR`
expansion require an explicit `["sh", "-c", "...", "sh", arg1, ...]`. A bare program name
(`curl`) is looked up on `PATH`; a relative path with a directory component
(`./fetch-report`, `bin/tool`) is resolved against `cwd`. A program that cannot be found
produces a `program-not-found` warning, since it may exist only on the machine that runs
updates.

Placeholders are expanded in every element of `run`, every `env` value, `cwd`, and `stdin`;
see [Placeholders](#placeholders). In addition to `env`, the program receives
`EVIDENCE_ID`, `EVIDENCE_ROOT`, `EVIDENCE_SUBJECT`, `EVIDENCE_OUTPUT`, `EVIDENCE_CACHE`,
and `EVIDENCE_CONTEXT`, set to the values of `{id}`, `{root}`, `{subject}`, `{output}`,
`{cache}`, and `{context}`.

When `stdout = true`, standard output is written directly to `{output}`.

`timeout` limits the execution time for the command and its captured output. On Unix it
stops the command's process group, including child processes. It defaults to
[`execution.timeout`](config-file.md#executiontimeout); if neither is set, there is no
time limit. Timeouts and `refresh` schedules are excluded from the command fingerprint.

### `[commands.<name>.verify]`

An optional procedural check run on every candidate subject before adoption; a non-zero
exit rejects the version and records a failed attempt. `{output}` names the candidate.

| Key | Type | Default | Meaning |
|---|---|---|---|
| `run` | array of strings | required | Program and arguments. |
| `stdin` | string | none | File fed to standard input, relative to the `.evid` directory. |
| `env` | table of strings | `{}` | Extra environment variables. |
| `cwd` | string | evidence file's directory | Working directory. |
| `timeout` | [duration](#durations) | `execution.timeout` | Terminate the program after this duration. |

```toml
[commands.build.verify]
run = ["grep", "-q", "good", "{output}"]
```

### `[commands.<name>.reproduce]`

An optional reproduction lifecycle for commands that acquire external data that each
[peer](glossary.md#peer) obtains for itself (for example, using its own credentials) rather
than copying snapshot bytes from another peer. See
[Acquisitions and Reconstruction](../../book/distributed/acquisitions.md).

| Key | Type | Default | Meaning |
|---|---|---|---|
| `locate` | table | `{}` | Version locators evaluated after each successful `run` and saved with the run record. Each entry is a string (placeholders expanded; `{env.NAME}` is forbidden because locators are recorded) or an array of strings (a command run without a shell whose trimmed standard output becomes the value; it may read `{output}`). |
| `run` | array of strings | `[]` | Command that reacquires a previously recorded version using `{locate.KEY}` placeholders. Requires at least one entry in `locate`. |
| `stdout` | boolean | parent `stdout` | Capture standard output to `{output}` during reacquisition. |
| `stdin` | string | parent `stdin` | File fed to standard input during reacquisition. |
| `env` | table of strings | parent `env` | Extra environment variables during reacquisition. |
| `cwd` | string | parent `cwd` | Working directory during reacquisition. |
| `timeout` | [duration](#durations) | parent `timeout` | Timeout for reacquisition. |

When `[commands.<name>.reproduce]` is declared without `reproduce.run` (or without
`locate`), the acquired subject is `local-only`: other peers receive its record but cannot
reacquire the content. When both `locate` and `run` are declared, adoption records the
observed locator values (sealed with the project key for confidential definitions, or
publicly visible for public definitions) so peers can reacquire the exact recorded version
and verify its content hash.

```toml
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "report"

[evidence]
by = "fetch"

[commands.fetch]
run = ["fetch-report", "--latest", "--output", "{output}"]

[commands.fetch.reproduce]
locate.version = ["report-version", "{output}"]
run = ["fetch-report", "--version", "{locate.version}", "--output", "{output}"]
```

### `[commands.<name>.refresh]`

An optional refresh schedule. `interval` is a [duration](#durations) setting the minimum
time between runs by a plain `evidence update`. Once the interval has elapsed since the
last successful run, the knowledge's health becomes `due` and the next update runs it.

```toml
[commands.fetch.refresh]
interval = "6h"
```

Without `[commands.<name>.refresh]`, a command runs only when something it depends on
changes or when explicitly requested (`evidence update <target>` or `--force`). Refresh
schedules are excluded from the command fingerprint.

## `[meta]`

Generic metadata opaque to Evidence Core. Changing values under `[meta]` is recorded as a
new `define` record, but never affects dependencies, command fingerprints, or the staleness of
the subject. [Queries](#queries-query) of other files can compare its values.

Common keys used by tooling and `evidence add`:

| Key | Type | Meaning |
|---|---|---|
| `title` | string | Short display title. |
| `description` | string | Longer Markdown description. |
| `tags` | array of strings | Free-form tags for search and grouping. |
| `author` | string | Descriptive author name (does not affect updates or pins). |

### `[meta.wiki]`

Configures how the subject appears in [`evidence wiki`](../evidence-wiki.md). The Wiki
Extension reads `title`, `description`, `tags`, and `author` from `[meta]`, and wiki-specific
fields from `[meta.wiki]`:

| Key | Type | Default | Meaning |
|---|---|---|---|
| `kind` | `"article"`, `"category"`, `"term"` | `"article"` | An ordinary page; a category page listing the pages that name it in `categories`; or a term (glossary) page explaining a word used across several pages. |
| `aliases` | array of strings | `[]` | Other names the page is found and linked by; `[[alias]]` links to it. |
| `categories` | array of strings | `[]` | Categories the page belongs to, each named by a category page's title, alias, or ID, as in a `[[link]]`. A category without a page is *wanted*. |
| `hidden` | boolean | `false` | Exclude the page from navigation, listings, and search; it can still be linked. |

```toml
[meta]
title = "Security Policy"
description = "Patch deadlines and disclosure rules."
tags = ["security"]

[meta.wiki]
kind = "article"
aliases = ["Policy"]
categories = ["Security"]
```

See [Wikis](../../book/tools/wikis.md) and [evidence wiki](../evidence-wiki.md).

## References

A reference points from an evidence entry's `from` to other knowledge (whether for a manual
citation or an automated command input). It has a shorthand string form and an object form.

### Shorthand String Form

```text
<target>[:<path>][@sha256:<64hex>][#<selector>]
```

- `<target>` is a path relative to the `.evid` directory (starting with `./` or `../`), a
  project-relative subject or `.evid` path, an explicit `id` alias, or a Ledger-issued ID.
- `:<path>` (optional) names a file inside a directory subject.
- `@sha256:<64hex>` (optional) fixes the reference to a specific snapshot revision; without
  it, the reference follows the target's current version.
- `#<selector>` (optional) narrows the reference to part of the referenced subject using
  shorthand [selector](#selectors) syntax; without it, the reference covers the whole
  subject.

Examples:

```toml
from = "findings/raw.json"
from = "../policy.md#heading:## SLA"
from = "src/docs:guide/install.md#lines:1-2"
from = "src/raw.json@sha256:5c800dc2c0f06ca9fe8936e3b390e95b2d792974d5020bfdc19721b6e8060f5d#json:/findings/0/severity"
```

### Object Form

When a target or inner path contains `:`, `@`, or `#`, or when you prefer explicit keys,
write a reference as a table:

| Key | Type | Meaning |
|---|---|---|
| `ref` | string | Target path or ID. Required. |
| `path` | string | For a directory subject: path of the file inside the directory. |
| `revision` | snapshot ID | Fixed version: `sha256:` followed by 64 lowercase hex digits. |
| `at` | [selector](#selectors) | Part of the referenced subject; only changes to this part count. |

```toml
from = [
  { ref = "docs", path = "guide/install.md", at = { lines = "1-2" } },
  { ref = "src", revision = "sha256:5c800dc2c0f06ca9fe8936e3b390e95b2d792974d5020bfdc19721b6e8060f5d", at = "json:/findings/0/severity" },
]
```

A target that names no knowledge is an error (`unknown-ref`) unless the reference fixes a
`revision` that exists in the object store.

### Selectors on References

When a reference carries a selector (`#selector` or `at`), the selector is resolved against
the referenced version and its content is hashed when the citation is pinned or the input
is captured. Only a change to that selected content makes the citation or command stale.
For automated commands, `{input}` / `{input.NAME}` still materializes the whole subject
file; the selector governs staleness detection.

### Fixed Revisions

A reference with `@sha256:...` or `revision = "sha256:..."` never follows the subject, so
later changes to the referenced subject do not make the citation or command stale. The
snapshot ID of a file is the SHA-256 digest of its bytes (`shasum -a 256 src.json`). The
revision must exist in the object store; otherwise the citation is broken (`claim-broken`).

### Reference Keys

`evidence status` and other commands display a reference in canonical shorthand form:
`<target>[:<path>][@<revision>][#<selector>]`, such as
`raw#json:/findings/0/severity` or `docs:guide/install.md#lines:1-2`.

## Selectors

A selector names a part of a text document without depending on exact byte offsets. It is
used in `at` on manual evidence entries and in `#<selector>` / `at` on references. Every
selector accepts either a shorthand `<kind>:<value>` string or a single-key table
`{ <kind> = <value> }`. Omitting `at` selects the whole document.

| Shorthand | Object form | Selects |
|---|---|---|
| `"lines:40-58"` | `{ lines = "40-58" }` | 1-based inclusive line range (`"12"` or `12` for one line). |
| `"heading:## Impact"` | `{ heading = "## Impact" }` | A Markdown section, including its subsections. |
| `"json:/findings/3"` | `{ json = "/findings/3" }` | One JSON value (RFC 6901 pointer). |
| `"jsonl:/3/severity"` | `{ jsonl = "/3/severity" }` | One value in JSON Lines (RFC 6901 pointer). |
| `"yaml:/findings/3"` | `{ yaml = "/findings/3" }` | One value in JSON-compatible YAML (RFC 6901 pointer). |
| `"toml:/server/port"` | `{ toml = "/server/port" }` | One value or contiguous table in TOML (RFC 6901 pointer). |
| `"xpath://item[@id='3']"` | `{ xpath = "//item[@id='3']" }` | One XML node (XPath 1.0). |
| `"css:main > #summary"` | `{ css = "main > #summary" }` | One HTML element (CSS selector). |
| `"csv:row=2-4"` | `{ csv = "row=2-4" }` | A record, consecutive records, or a field (`cell=2,3`) in CSV. |
| `"tsv:cell=2,3"` | `{ tsv = "cell=2,3" }` | A record, consecutive records, or a field in TSV. |
| `"text:Release%20notes"` | `{ text = "Release%20notes" }` | A uniquely matching percent-encoded excerpt of source text. |
| `"marker:intro"` | `{ marker = "intro" }` | The lines between a `span:intro` and a `/span:intro` marker. |

The following Markdown document illustrates selections by heading, lines, and markers. The
line numbers match those reported by `evidence assess coverage doc --lines`.

````markdown
# Report

Intro line.

## Impact

High.

### Detail

More detail.

## Background

```
## not a heading
```

<!-- span:quote -->
Quoted line one.
Quoted line two.
<!-- /span:quote -->
````

| Citation `at` | Resolved lines |
|---|---|
| `"lines:3"` | 3 |
| `"heading:## Impact"` | 5-12: the heading up to the next heading of the same or a higher level, including `### Detail` |
| `"heading:Background"` | 13-22: the last section runs to the end; `## not a heading` inside the code block is not a heading |
| `"marker:quote"` | 20-21: the lines between the markers, not the markers themselves |

### `lines`

`N` or `START-END` (`"lines:12"`, `"lines:40-58"`), or in object form `{ lines = 12 }`,
`{ lines = "12" }`, or `{ lines = "40-58" }`. Lines are 1-based, and `START` must not
exceed `END`. A line range does not shift when lines are inserted above it, so prefer
`heading` or `marker` for documents that are edited frequently.

### `heading`

The heading text, optionally preceded by `#`s and a space to constrain the level:
`"heading:## Impact"` matches only a level-2 heading, while `"heading:Impact"` matches a
heading of any level. The text must equal the rendered heading text after trimming, and
headings inside code blocks are ignored. The selection runs from the heading line up to
the next heading of the same or a higher level. Ambiguous or missing headings fail to
resolve.

### `json`, `jsonl`, `yaml`, `toml`

[RFC 6901](https://www.rfc-editor.org/rfc/rfc6901) pointers into structured documents:

```toml
from = [
  "policy.yaml#yaml:/limits/max",
  "events.jsonl#jsonl:/3/severity",
  "Cargo.toml#toml:/package/version",
]
```

YAML requires one document with unique string keys and finite numbers; anchors, aliases,
and explicit tags are unsupported. TOML tables and arrays of tables resolve when there is
one contiguous source range for the value. Pointer selections compare parsed values, so
changes to whitespace or key order alone keep an existing citation current.

### `xpath` and `css`

`xpath://release[@id='stable']/version` selects one XML node using XPath 1.0.
`css:main > article.summary` selects one source-backed HTML element. Write a query that
matches exactly one node or element. For a non-void HTML element, include explicit closing
markup in the source. Selected bytes include the tags for elements.

### `csv` and `tsv`

Use `csv:row=2`, `csv:row=2-4`, or `csv:cell=2,3` (and `tsv:` with the same coordinates
for tab-separated records). Row and column numbers start at 1 and include any header.
Quoted multiline fields occupy one logical record. A cell selection tracks the decoded
field text, so editing another field in the same row keeps the citation current.

### `text`

Use `text:Release%20notes` (or `text:START,END` to select from `START` through `END`,
inclusive) for a unique excerpt in a UTF-8 file. The selector searches case-sensitive source
text, including Markdown syntax when present, and rejects ambiguous matches.

### `marker`

Selects the lines strictly between a line containing `span:NAME` and a line containing
`/span:NAME`. The markers can appear in any comment syntax, so the same selector works in
Markdown, source code, and configuration files:

```python
# span:parser
def parse(text): ...
# /span:parser
```

Names do not prefix-match: `span:x` does not match `span:xy`. Each marker must appear
exactly once, and the pair must enclose at least one line.

## Placeholders

Placeholders are names in braces, expanded when a command runs. They are expanded in `run`,
each `env` value, `cwd`, `stdin`, and `reproduce.locate` of commands and `verify`, with
`{locate.KEY}` additionally available in `reproduce.run`.

| Placeholder | Value | Restrictions |
|---|---|---|
| `{output}` | Path the command writes the new subject to; in `verify`, the candidate version. | |
| `{lineage}` | Path the command writes the [lineage](#narrowing-a-mark-through-a-command-lineage) of its output to. | Only in the command's own `run`. |
| `{subject}` | Read-only copy of the subject version the run sees. It does not exist before the first adopted version. | |
| `{root}` | The project root. | |
| `{dir}` | Directory of the evidence file. | |
| `{id}` | The evidence ID. | |
| `{cache}` | Persistent cache directory for this piece of knowledge, preserved between runs. | |
| `{context}` | JSON file describing the run (see below). | |
| `{input}` | Read-only copy of the single declared input. | Requires exactly one `from` input. |
| `{input.snapshot}` | Snapshot ID of the single declared input. | Requires exactly one `from` input. |
| `{input.NAME}` | Read-only copy of input `NAME` at the captured version. | `NAME` must name an input of this command. |
| `{input.NAME.snapshot}` | Snapshot ID of input `NAME`. | As above. |
| `{env.NAME}` | Environment variable `NAME`; an error if it is unset. | Not in `reproduce.locate` values. |
| `{locate.KEY}` | A recorded locator value. | Only in `reproduce.run`. |
| `{{` and `}}` | A literal `{` and `}`. | |

A `{` always opens a placeholder, so write a literal brace as `{{` or `}}`—for example, in
JSON written by `printf` or in a shell group in `sh -c`:

```toml
[evidence]
by = "append"

[commands.append]
run = ["sh", "-c", "{{ [ -f \"$1\" ] && cat \"$1\"; echo run; }} > \"$2\"; echo x >> \"$3/count\"; wc -l < \"$3/count\" >> \"$2\"", "sh", "{subject}", "{output}", "{cache}"]
```

### The Context File

`{context}` and `EVIDENCE_CONTEXT` name a JSON file written for each run, for programs that
prefer one structured description to many arguments.

| Field | Meaning |
|---|---|
| `version` | Context format version (`2`). |
| `id` | Evidence ID. |
| `run` | Run ID. |
| `command` | Command name (`<name>` from `[commands.<name>]`). |
| `content` | `produced` or `editable`. |
| `title` | `[meta].title`, when set as a string. |
| `subject` | Same as `{subject}`. |
| `subject_snapshot` | Snapshot ID of the current subject version, when there is one. |
| `evidence_file` | Path of the evidence file, or of a copy of the rendered definition when a template rendered it. |
| `output` | Same as `{output}`. |
| `inputs` | One object per input: `id`, `name`, materialized `path`, `snapshot`, `storage` (`plain`, `encrypted`, or `null`), declared `reference`, and `fixed`. |
| `previous` | From earlier runs, when available: the adopted `snapshot` and the command's last `locator` values. |

## Durations

`timeout`, `refresh.interval`, and `execution.timeout` take a duration: a sequence of
numbers with units, such as `30m`, `6h`, `1d`, `2weeks`, `1h 30m`, or `1 day`. Only fixed
units are accepted (seconds, minutes, hours, days, and weeks; one day equals 24 hours).
Months and years have no fixed length and are rejected, as are zero and negative durations:

```text
error[toml] d1.txt.evid:7: invalid interval `1 month`: use fixed units (s, m, h, d, w), not months or years
```

## Diagnostics

`evidence status` reports problems in evidence files with a severity, a code, the file and
line, and a JSON Pointer to the value when one applies. An error means the file cannot be
used as written and must be fixed. A warning points out something worth checking; the file
is still used.

| Code | Severity | Meaning |
|---|---|---|
| `toml` | error | The file is not valid TOML. |
| `io` | error | The evidence file could not be read. |
| `config` | error | The configuration could not be applied. |
| `protected-state` | error | The worktree's protected state could not be read. |
| `version` | error | `"$schema"` does not equal the v1 schema URL. |
| `schema` | error | The file does not match the JSON Schema: a missing or unknown key, a wrong type, or an invalid selector, reference, line range, duration, or revision. |
| `schema-file` | error | A `schema` file path could not be read. |
| `schema-definition` | error | A `schema` declaration is empty or not a valid JSON Schema. |
| `subject-schema` | error | A subject violates its declared `schema`. |
| `id` | error | An evidence ID, entry ID, or command name is invalid. |
| `subject` | error | `subject` is empty or names an evidence file. |
| `evidence` | error | A manual entry is missing `from`, or an automated entry sets `at`. |
| `command` | error | `evidence.by` names an unknown command. |
| `command-unused` | warning | `[commands.<name>]` is not referenced by any `evidence.by`. |
| `subject-writers` | error | More than one evidence entry sets `by`. |
| `duplicate` | error | Two manual entries share a key, or two inputs share a name. |
| `reference` | error | Named `from = { ... }` map used on a manual citation, or a query used as a command input. |
| `template` | error | A template's `[each]` is invalid, its input cannot be read, its item reader is not registered, or an item renders an invalid definition. |
| `self-input` | error | An automated command takes the current version of its own subject as an input. |
| `cycle` | error | Automated commands form a dependency loop. |
| `run` | error | `run`, or a locator command, has no program. |
| `placeholder` | error | An unknown, misplaced, or malformed placeholder. |
| `reproduce-locate` | error | `reproduce.run` declared without any `reproduce.locate` entry. |
| `reproduce-placeholder` | error | `reproduce.run` uses a `{locate.KEY}` key that does not exist. |
| `unknown-ref` | error | A non-fixed reference names no knowledge. |
| `duplicate-id` | error | Another evidence file already uses the ID. |
| `duplicate-subject` | error | Another evidence file already describes the subject. |
| `subject-outside-project` | warning | The subject lies outside the project. |
| `missing-subject` | warning | An editable subject does not exist yet. |
| `program-not-found` | warning | A program of `run`, `verify`, `reproduce`, or a locator is not on `PATH`. |
| `input-not-ready` | warning | A produced input has not been produced yet. |
| `snapshot-missing` | warning | The adopted version is not in the object store. |
| `query-empty` | warning | A query in `from` selects nothing. |
| `claim-broken` | error | A manual citation cannot be resolved. |

See [evidence status](../evidence-status.md) and
[Checking Status](../../book/basics/checking-status.md).

## See Also

[Configuration File](config-file.md), [Glossary](glossary.md),
[evidence update](../evidence-update.md), [evidence status](../evidence-status.md),
[evidence assess](../evidence-assess.md)
