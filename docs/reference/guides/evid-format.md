# Evidence File Format

## Name

evid - the evidence file format, `<subject>.evid`

## Synopsis

```toml
version = 1                      # required, always 1
id = "<evidence id>"             # required
title = "…"
description = "…"
tags = ["…"]
author = "…"
subject = "<path>"               # default: this file's path without .evid
format = "json" | "jsonl" | "yaml" | "toml" | "xml" | "html" | "csv" | "tsv" | "markdown" | "text" | "directory" | "binary"

[storage]
encryption = true | false

[[productions]]                  # zero or more
name = "<name>"
writes = ["subject"] | ["claims"] | ["subject", "claims"]
namespace = "<namespace>"        # required when writes contains "claims"
run = ["<program>", "<arg>", …]
inputs = [<reference>, …]
stdout = true | false
stdin = "<path>"
env = { NAME = "<value>" }
cwd = "<path>"
timeout = "<duration>"
interval = "<duration>"
locator.<key> = "<value>" | ["<program>", "<arg>", …]
acquisition = true | false
reconstruct = ["<program>", "<arg>", …]

[verify]
run = ["<program>", "<arg>", …]  # also stdin, env, cwd, timeout

[schema]
json_schema = "<path>"

[[claims]]                       # zero or more
id = "<claim id>"
select = <selector>
evidence = [<reference>, …]
note = "…"
broad = "…"

[[primary]]
select = <selector>
note = "…"

[[requirements]]
id = "<requirement id>"
select = <selector>
note = "…"

[[scope]]
path = "<path inside a directory subject>"
select = <selector>
exclude = true | false
note = "…"

[members]
key = "<JSON Pointer>"
id = "<template using {member.FIELD}>"
subject = "<template using {member.FIELD}>"
on_removed = "keep" | "delete"
[members.template]               # any definition key except version, id, subject, members

[wiki]
kind = "article" | "category" | "term"
aliases = ["…"]
categories = ["…"]
hidden = true | false
```

```toml
# A member file, written by `evidence update` for one entry of a parent's list
version = 1
member_of = "<parent id>"
member = "<entry key>"
# any other definition key overrides the parent's template
```

## Description

An evidence file is a TOML document that defines one subject: where it lives, which
commands produce it, which other pairs its parts relate to, and how coverage counts it.
A subject and its evidence file together form a *pair*. Every key in the format is
described below, along with how Evidence uses it and the diagnostics reported when a
value is invalid.

The JSON Schema for the format is `schemas/evid.schema.json` in the Evidence repository
(`$id`: `https://evidence-cli.github.io/schemas/evid.schema.json`). It is generated from
the Rust types that `evidence` reads, so an editor that validates TOML against JSON Schema
catches most mistakes as you type. `evidence` itself checks every file against this schema,
then against rules a schema cannot express (unique names, placeholders, namespaces), and
finally against the rest of the project (unknown IDs, cycles). `evidence status` lists
every problem; see [Diagnostics](#diagnostics).

An evidence file holds only the *definition*: what you write. Everything Evidence records
about the pair (run records, adopted versions, pins, and failed attempts) is stored under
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

### Definitions and Member Files

A file that contains `member_of` is a *member file*: its definition is composed from the
`[members]` template of a parent definition and the parent's list entry (see
[Members](#members)). Every other file is a *definition* and must contain `version` and
`id`.

### Editable and Produced Subjects

A subject is *produced* when one of its productions writes the subject; its current version
is the one the last successful run adopted. Otherwise, a subject is *editable*: you edit
it directly, its current version is whatever the file holds, and `evidence update --pin`
records it. This distinction governs how almost every other key behaves: a produced
subject changed by hand is reported as `modified` and replaced by the next update, while
an editable subject with stale claims waits for you to review and pin it. See
[Recording Knowledge](../../book/basics/recording-knowledge.md).

## Top-Level Keys

### `version`

Integer, required. The format version; must be `1`. Any other value is an error:

```text
error[schema] findings/raw.json.evid:1 /version: 1 was expected
```

### `id`

String, required. The evidence ID: a stable identifier, unique within the project, made of
lowercase letters, digits, `.`, `_`, and `-`, starting with a letter or digit. Commands,
references, and history are keyed by it, so renaming an ID starts a new history. A second
file with the same ID is an error:

```text
error[duplicate-id] b/y.md.evid: id `same` is already used by a/x.md.evid
```

### `title`, `description`, `tags`, `author`

Descriptive metadata. `title` is a short title, `description` is longer Markdown text, and
`tags` is an array of free-form strings for search and grouping. `author` names who writes
the subject, such as `"Ada Lovelace"` or `"triage-team"`; it is descriptive only and does
not affect how the subject is updated or pinned. These keys are part of the definition, so
changing them is recorded as a new `define` record, but they never make a pair stale.
`evidence-wiki` uses `title`, `description`, and `tags` as the page's title, summary, and
tags.

### `subject`

String. The path to the subject, either relative to the evidence file's directory or
absolute. It defaults to the evidence file's own path without `.evid`. The value must not
be empty and must not end in `.evid`. Two evidence files cannot describe the same subject:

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

String. The subject format, which determines how selectors, schemas, and coverage read the
subject. When omitted, the format is inferred from the subject path:

| Value | Meaning | Inferred from |
|---|---|---|
| `json` | JSON document | `.json` |
| `jsonl` | JSON Lines, one JSON value per line; a `[schema]` applies to each line | `.jsonl`, `.ndjson` |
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
The selector key determines how to read the selected file. Address a file inside a directory
subject through the `path` of a [reference](#references) or a [scope entry](#scope).

### Tables

The remaining top-level keys are tables and arrays of tables, each described in its own
section: [`[storage]`](#storage) for snapshot encryption; [`[[productions]]`](#productions),
[`[verify]`](#verify), and [`[schema]`](#schema) for producing and validating the subject;
[`[[claims]]`](#claims), [`[[primary]]`](#primary), [`[[requirements]]`](#requirements),
and [`[[scope]]`](#scope) for linking ranges to evidence and counting coverage;
[`[members]`](#members) for generating pairs from a list; and [`[wiki]`](#wiki) for wiki
presentation.

Unknown keys are errors:

```text
error[schema] w.md.evid:3 /colour: Additional properties are not allowed ('colour' was unexpected)
```

## `[storage]`

`[storage]` controls whether new snapshots of the subject are stored encrypted. In
Evidence, confidentiality propagates along the dependency graph: a subject derived from
private content is private, and a subject whose origin is unknown is treated as private.

| Key | Type | Default | Meaning |
|---|---|---|---|
| `encryption` | boolean | inherited | `true` always encrypts. `false` requests plaintext and fails if any dependency is encrypted or unknown. When omitted, the policy is inherited from the dependencies. |

The dependencies of a subject are the inputs of the production that writes it, the
references of its claims (other than references to itself), and, for a member, the parent
list. Without `encryption`, a new snapshot is stored in plaintext only when the subject
has at least one dependency and every dependency is known to be plaintext; otherwise it is
encrypted. A subject with no dependencies at all, such as an acquisition or a written note
that cites nothing, is therefore encrypted unless it specifies `encryption = false`.

The following project illustrates each case. `pub.md` and `priv.md` cite nothing; only
`pub` requests plaintext.

```toml
# pub.md.evid
version = 1
id = "pub"

[storage]
encryption = false

[[primary]]
select = { whole = true }
```

```toml
# priv.md.evid
version = 1
id = "priv"

[[primary]]
select = { whole = true }
```

```toml
# fromPub.txt.evid: no [storage], one plaintext input
version = 1
id = "from-pub"

[[productions]]
name = "copy"
writes = ["subject"]
inputs = ["pub"]
run = ["cp", "{input.pub}", "{output}"]
```

`from-priv` is identical with `inputs = ["priv"]`, `forced` is `from-pub` with
`[storage] encryption = true`, and `cite.md.evid` and `cite2.md.evid` are editable reports
whose single claim cites `pub` and `priv`, respectively. After `evidence update`, the
shared lockfile `.evidence/evidence.lock` lists a plaintext object (`plain`) for exactly
the subjects whose storage resolved to plaintext:

| Pair | Dependencies | Resolved storage | Lockfile entry |
|---|---|---|---|
| `pub` | none, `encryption = false` | plaintext | `plain` |
| `priv` | none | encrypted | none |
| `from-pub` | `pub` (plaintext) | plaintext, inherited | `plain` |
| `from-priv` | `priv` (encrypted) | encrypted, inherited | `replay` |
| `forced` | `pub`, `encryption = true` | encrypted | none |
| `cite` | claim cites `pub` | plaintext, inherited | `plain`, `pins` |
| `cite2` | claim cites `priv` | encrypted, inherited | `replay`, `pins` |

An encrypted subject that can be rebuilt from its inputs receives a replay entry instead
(see [Replay](../../book/internals/replay.md)); `evidence status` marks the others
`local-only`:

```text
local-only  forced  the accepted subject has no portable snapshot
local-only  priv  the private editable subject has no replay inputs
local-only  cite2  replay needs the exact locally available bytes of priv
local-only  from-priv  replay needs the exact locally available bytes of priv
```

Requesting plaintext over a private dependency fails at run time, and nothing is adopted:

```text
failed    summary/count    never run; run `evidence update`
          `summary` requests plaintext snapshots ([storage] encryption = false), but `raw` is encrypted
```

When the dependencies of a produced plaintext subject are no longer plaintext, the pair
becomes stale (`storage-changed`) so the next update stores it encrypted. Setting
[`store.encryption = false`](config-file.md#storeencryption) in the configuration disables
encryption for the whole project, and every `[storage]` table is ignored. See
[Storage Policy](../../book/customizing/storage-policy.md) and
[Snapshot Encryption](../../book/internals/encryption.md).

## Productions

A production, declared in `[[productions]]`, is a command that writes the subject, a set of
claims, or both. Evidence has no built-in knowledge of any data source: it runs the
command, captures what it writes, and records how the result was produced (the definition,
input versions, and locator values). That record is the evidence for generated knowledge.
See [Recording Knowledge](../../book/basics/recording-knowledge.md).

| Key | Type | Default | Meaning |
|---|---|---|---|
| `name` | string | required | Stable name, unique within the file. |
| `writes` | array | required | `["subject"]`, `["claims"]`, or both. |
| `run` | array of strings | required | Program and arguments. |
| `namespace` | string | none | Claim namespace; required with `"claims"`. |
| `inputs` | array of references | `[]` | Pairs the command reads. |
| `stdout` | boolean | `false` | Send standard output to the main output. |
| `marker_input` | input name | | Annotate a captured input file using the command's range list. See [Command markers](#command_marker). |
| `stdin` | string | none | File fed to standard input. |
| `env` | table of strings | `{}` | Extra environment variables. |
| `cwd` | string | evidence file's directory | Working directory. |
| `timeout` | duration | `execution.timeout` | Terminate the program after this duration. |
| `interval` | duration | none | Minimum time between runs by a plain `evidence update`. |
| `locator` | table | `{}` | Where the content came from, recorded after each run. |
| `acquisition` | boolean | `true` for an inputless subject writer | Whether the production retrieves external data. |
| `reconstruct` | array of strings | `[]` | Command that rebuilds a published version. |

### When a Production Runs

A plain `evidence update` runs a production when any of the following conditions holds,
reporting the reason next to the result:

- It has never run (`never run`).
- Its own definition changed since the last run (`the production definition changed since
  the last run`).
- The selected content of an input changed (``input `first` changed (sha256:… -> sha256:…)``).
- Its `interval` elapsed (`interval 2s elapsed since …`).
- The produced subject on disk differs from the adopted version (`subject differs from the
  adopted version …`).
- For a member, its entry in the parent list changed (``its entry in `cves` changed``).

Naming the pair as a target (`evidence update raw`) runs it even when it is current
(`requested`), and `--force` runs every selected production (`forced`). Productions run in
dependency order, so each production runs after the productions that write its inputs. A
run whose output matches the adopted version byte for byte is reported as `unchanged` and
adopts nothing new.

A run writes to a temporary path. Its result is checked by [`[verify]`](#verify) and
[`[schema]`](#schema) and adopted only if both pass and the command exits with status `0`;
adoption of the subject, run record, generated claims, and their pins happens atomically.
A failed attempt is recorded separately and leaves the adopted version, run record, claims,
and pins unchanged; `evidence status` reports the pair as `failed` until a run succeeds.

### `name`

String, required. A stable name, unique within the file, consisting of lowercase letters,
digits, `.`, `_`, and `-`. Run records and failed attempts are stored per name, so renaming
a production makes it appear new (`never run`). A repeated name is an error
(``production name `x` is used twice``).

### `writes`

Array, required: `["subject"]`, `["claims"]`, or `["subject", "claims"]`. A value may not be
listed twice. At most one production in a file may write the subject:

```text
error[subject-writers] … 2 productions write the subject (`a`, `b`); at most one may
```

A production that writes the subject makes the subject *produced*. `{output}` is available
only when `writes` contains `"subject"`, and `{claims}` only when it contains `"claims"`.

### `run`

Array of strings, required, with at least one element. The first element is the program;
the rest are its arguments. The program runs without a shell, so pipelines, redirections,
and `$VAR` expansion require an explicit `["sh", "-c", "…", "sh", arg1, …]`. A bare program
name (`curl`) is looked up on `PATH`; a relative path with a directory component
(`./fetch-report`, `bin/tool`) is resolved against `cwd`. A program that cannot be found
produces a warning, since it may exist only on the machine that runs updates:

```text
warning[program-not-found] rel/report.txt.evid /productions/0: program `fetch-report` was not found on PATH
```

Placeholders are expanded in every element; see [Placeholders](#placeholders). In addition
to `env`, the program receives `EVIDENCE_ID`, `EVIDENCE_ROOT`, `EVIDENCE_SUBJECT`,
`EVIDENCE_OUTPUT`, `EVIDENCE_CLAIMS`, `EVIDENCE_CACHE`, and `EVIDENCE_CONTEXT`, set to the
values of `{id}`, `{root}`, `{subject}`, `{output}`, `{claims}`, `{cache}`, and
`{context}`.

### `namespace`

String. Required when `writes` contains `"claims"`, and an error otherwise. It is a
dot-separated sequence of names made of letters, digits, `_`, and `-`, such as `gen` or
`gen.summary`. The production owns every claim ID that starts with `<namespace>.`: each run
returns the complete set of those claims, replacing the set from the previous run.
Namespaces of two productions in one file must not overlap (`gen` overlaps `gen.sub` but
not `general`), and claims declared in `[[claims]]` must not use IDs inside a namespace:

```text
error[namespace] w.md.evid:10 /productions/0: production `c` writes claims and needs a `namespace`
```

Removing a claims-writing production, or changing its namespace, while its generated claims
still exist is an error (`generated-orphaned`): let it return an empty set first, then
remove it.

### `inputs`

Array of [references](#references). The pairs the command reads. Each input is materialized
as a writable copy of the version captured for this run and passed to the command through
`{input.NAME}`, where `NAME` is the input's `as` name or, without `as`, its ID. Input names
must be unique within the production.

The copy is always the whole subject; a `select` on an input does not slice the file, but
instead determines which changes count. In this example, only a change to the first finding
makes `in` stale:

```toml
version = 1
id = "in"

[[productions]]
name = "copy"
writes = ["subject"]
inputs = [{ ref = "src", select = { json_pointer = "/findings/0" }, as = "first" }]
run = ["cp", "{input.first}", "{output}"]
```

Changing the second finding of `src.json` leaves `in` current; changing the first produces:

```text
stale    in  in.txt
  copy: input `first` changed (sha256:5533670fd858 -> sha256:892ce5d67992)
```

A production that writes the subject cannot read the current version of its own subject as
an input (`error[cycle] … writes the subject and cannot read its current version as an
input`); use `{subject}` instead. An input with a fixed `revision` is allowed. Productions
whose inputs form a loop across files are an error (`error[cycle]: production cycle: p/r ->
q/r -> p/r`). An input that is produced but has not run yet triggers an `input-not-ready`
warning.

### `stdout`

Boolean, default `false`. When `true`, the program's standard output is written to the main
output: `{output}` when the production writes the subject, or `{claims}` otherwise. A
production that writes both sends standard output to `{output}` and must write `{claims}`
itself:

```toml
[[productions]]
name = "extract"
writes = ["subject", "claims"]
namespace = "auto"
inputs = [{ ref = "src", as = "scan" }]
stdout = true
run = ["sh", "-c", "cat \"$1\"; printf '{{\"claims\":[{{\"id\":\"auto.first\",\"select\":{{\"json_pointer\":\"/findings/0\"}},\"evidence\":[{{\"ref\":\"src\",\"select\":{{\"json_pointer\":\"/findings/0\"}}}}]}}]}}' > \"$2\"", "sh", "{input.scan}", "{claims}"]
```

```text
changed   both/extract  subject changed sha256:892ce5d67992, claims +1 ~0 -0 =0, pinned 1  requested
```

### `stdin`, `env`, `cwd`

`stdin` names a file fed to the program's standard input, `env` adds environment variables,
and `cwd` sets the working directory. `stdin` and `cwd` are relative to the evidence file's
directory, and `cwd` defaults to that directory. Placeholders are expanded in all three,
including in each `env` value.

### `timeout`

Duration. Limits the time for the command and its captured output. A timeout records a
failed attempt. On Unix it stops the command's process group, including child processes
in that group. Defaults to [`execution.timeout`](config-file.md#executiontimeout); if
neither is set, there is no time limit.

```text
failed    slow/wait    requested
          `python3` did not finish within 1s
```

### `interval`

Duration. The minimum time between runs by a plain `evidence update`. Once the interval has
elapsed since the last successful run, the pair's health becomes `due` and the next update
runs it:

```text
due      tick  tick.txt
  clock: interval 2s elapsed since 2026-11-28T07:00:48.876442Z
```

Without `interval`, a production runs only when something it depends on changes or when
explicitly requested. An acquisition without `interval` therefore fetches once and then
only on `evidence update <id>` or `--force`.

### `locator`

Table of locator values recording where the content came from, evaluated after each
successful run and saved with the run record. Each entry takes one of two forms:

- A string: a fixed value with placeholders expanded. `{env.NAME}` is not allowed here,
  because the value is recorded and environment variables may hold secrets.
- An array: a command, run without a shell after the main command using the production's
  execution settings, whose trimmed standard output becomes the value. It can read
  `{output}`.

Locator entries are usually written as dotted keys:

```toml
locator.source = "{input.findings.snapshot}"
locator.version = ["report-version", "{output}"]
```

`{locator.KEY}` placeholders are not allowed in `run` or `locator`; they belong to
`reconstruct`.

### `acquisition`

Boolean. Indicates whether this subject writer retrieves external data that each
[peer](glossary.md#peer) must obtain for itself using its own credentials. The default is
`true` for a production that writes the subject and has no inputs, and `false` otherwise.
Set `false` for an inputless production that generates original content, and `true` for a
production that has inputs but also fetches external data. An acquisition without
`reconstruct` is `local-only`: other peers receive its record but cannot rebuild the
content:

```text
local-only  raw  the acquisition has no reconstruction command
```

See [Acquisitions and Reconstruction](../../book/distributed/acquisitions.md).

### `reconstruct`

Array of strings. An acquisition command that rebuilds the published version rather than
the latest one. It uses the same execution settings as `run` and may use `{locator.KEY}`
for any key of the production's `locator` table. It requires an acquisition with at least
one locator entry:

```text
error[reconstruct-acquisition] w.md.evid:20 /productions/1/reconstruct: a reconstruction command needs an acquisition with public locator values
error[reconstruct-placeholder] w.md.evid:20 /productions/1/reconstruct/1: unknown locator placeholder `{locator.v}`
```

When `reconstruct` is defined, the record that peers receive publishes the locator values,
so store only public version or time-range information in them.

```toml
version = 1
id = "report"

[[productions]]
name = "fetch"
writes = ["subject"]
run = ["fetch-report", "--latest", "--output", "{output}"]
reconstruct = ["fetch-report", "--version", "{locator.version}", "--output", "{output}"]
locator.version = ["report-version", "{output}"]
```

After a run, the record carries `"acquisition": {"production": "fetch", "locator":
{"version": "3"}}`, and the pair is no longer `local-only`.

### The Claims Document

A production that writes claims writes a JSON document to `{claims}`, or to standard
output with `stdout = true` when it does not also write the subject. The document has one
key, `claims`, holding the complete set of the namespace's claims, each with the fields of
a [`[[claims]]`](#claims) entry. An empty set is `{"claims": []}`; a run that writes nothing
fails.

```json
{
  "claims": [
    {
      "id": "gen.count",
      "select": { "json_pointer": "/count" },
      "evidence": ["raw"]
    }
  ]
}
```

The run is rejected, and nothing is adopted, if a returned claim has an ID outside the
namespace, repeats an ID, collides with another claim in the file, has no evidence, or
references anything other than the subject itself, a non-fixed input of the production, or
a fixed revision:

```text
failed    badc/gen    requested
          claims contract violated (nothing adopted): `other` is outside the namespace `g`; `other` references `src`, which is neither the subject, an input of `gen`, nor a fixed revision (input-contract)
```

Claims returned by a run are pinned automatically against the versions the run used.

## `[verify]`

A command run on every new version of a produced subject before adoption; a non-zero exit
rejects the version and records a failed attempt. `{output}` names the candidate.

| Key | Type | Default | Meaning |
|---|---|---|---|
| `run` | array of strings | required | Program and arguments. |
| `stdin` | string | none | File fed to standard input, relative to the evidence file. |
| `env` | table of strings | `{}` | Extra environment variables. |
| `cwd` | string | evidence file's directory | Working directory. |
| `timeout` | duration | `execution.timeout` | Terminate the program after this duration. |

`stdout`, `locator`, and `{claims}` are not allowed in `[verify]`. Without a production that
writes the subject, `[verify]` has nothing to check and produces a `verify-unused` warning.

```toml
[verify]
run = ["grep", "-q", "good", "{output}"]
```

```text
failed    b/w    never run; run `evidence update`
          verification failed: `grep` exited with code 1
```

## `[schema]`

A subject schema describes the shape and constraints of acquired, derived, or hand-written
knowledge. Its JSON Schema can name and describe the dataset or document, as well as set
validation rules.

| Key | Type | Meaning |
|---|---|---|
| `json_schema` | string, table, or boolean | Required. A path to a JSON Schema file, relative to the evidence file, or an inline JSON Schema in TOML. |
| `column_types` | table | Optional for CSV and TSV. Maps column names to `integer`, `number`, or `boolean`. |

```toml
[schema.json_schema]
title = "Inventory item"
type = "object"
required = ["sku", "count"]
additionalProperties = false

[schema.json_schema.properties.sku]
type = "string"
minLength = 1

[schema.json_schema.properties.count]
type = "integer"
minimum = 0
```

For a separate file, use `[schema]` with `json_schema = "inventory.schema.json"`. JSON
Schema references can use fragments within the schema or local files. Relative references
resolve against the schema file, or against the evidence file for an inline schema. A
production fingerprint includes the schema, referenced file contents, subject format, and
column decoding rules. An inline schema is available in the evidence definition's history.

| Subject format | Instance checked |
|---|---|
| JSON, TOML, [JSON-compatible YAML](#structured-data-pointers) | The document value. |
| JSON Lines | Each nonblank record, with its source line in the diagnostic. |
| CSV, TSV | An object with `columns` (header names in order) and `rows` (an array of objects keyed by header name). |
| Markdown | An array of rendered headings in document order, each prefixed with one to six `#` characters and a space. |

### CSV and TSV schema

The first record supplies nonempty, unique column names. Each data row must have the same
number of fields. Quoted separators and multiline cells follow the rules used by the CSV
and TSV selectors. Cells are strings by default, preserving values such as `001`. A
column listed in `column_types` must exist in the header and its cells must parse as the
specified JSON scalar. An empty typed cell is a validation error.

```toml
[schema.column_types]
count = "integer"

[schema.json_schema.properties.columns]
const = ["sku", "count"]

[schema.json_schema.properties.rows]
minItems = 1

[schema.json_schema.properties.rows.items.properties.count]
minimum = 0
```

Here a negative count in the first data row is reported at `/rows/0/count`. The
`columns` rule also applies to a file containing only its header.

### Markdown document structure

Use a heading outline to require sections at specific levels and in a specific order.
Headings in fenced code blocks are ignored. Inline formatting in a heading is interpreted
the same way as for the `heading` selector.

```toml
[schema.json_schema]
const = ["# Incident report", "## Summary", "## Timeline", "### Follow-up"]
```

### When the schema is checked

`evidence status` checks the working subject and its schema. `evidence update` checks
candidate results before adoption and reports schema errors still present in the working
tree. A failed candidate leaves the last adopted version and its pins in place. A
hand-written subject must match its schema to be pinned or used as a current production
input. An ordinary update reports any mismatch and leaves the hand-written file available
for editing. `evidence reconcile status` shows these findings by evidence ID.

Correct the evidence definition if it declares the wrong contract. Correct the hand-written
subject or the production when the contract is right and the content violates it. Subject
schema checks apply when the evidence file declares `[schema]`.

## Claims

A claim, declared in `[[claims]]`, states that a range of the subject relates to the
evidence it lists. For written knowledge, the claims are the evidence: they cite the parts
of other subjects on which the text is based. See
[Citing Knowledge](../../book/basics/citing-knowledge.md).

| Key | Type | Default | Meaning |
|---|---|---|---|
| `id` | string | required | Identifier, unique within the file. |
| `select` | selector | required | The range of the subject this claim covers. |
| `evidence` | array of references | required | What the range relates to; at least one. |
| `note` | string | none | Free-form note (reasoning, caveats). Part of the definition. |
| `broad` | string | none | Why this claim's range, or a range it references, is intentionally broad. |

Claim IDs consist of letters of either case, digits, `.`, `_`, and `-`, starting with a
letter or digit. A claim with an empty `evidence` array is an error; content that requires
no evidence is declared with [`[[primary]]`](#primary).

### Pins and Staleness

A claim is *pinned* when it is confirmed against specific versions: `evidence update --pin`
records the subject version, a hash of the claimed range, and the version of every
reference. From then on, Evidence compares the current state against the pin, and the
claim becomes stale when any of the following occurs:

- It was never pinned (``not pinned yet; run `evidence update --pin` ``).
- Its definition changed (`the claim definition changed since it was pinned`).
- The text of its claimed range changed (`the claimed range changed since it was pinned`).
- The selected part of a reference changed (`` `src#json_pointer=/findings/0` changed since
  the pin ``).

Only the selected part counts. In this example, the claim `impact` cites only the first
finding, while `background` cites the whole file:

```toml
version = 1
id = "doc"

[[claims]]
id = "impact"
select = { heading = "## Impact" }
evidence = [{ ref = "src", select = { json_pointer = "/findings/0" } }]

[[claims]]
id = "background"
select = { heading = "Background" }
evidence = ["src"]
```

Changing the second finding of `src.json` makes only `background` stale:

```text
stale    doc  doc.md
  claim `background`: `src` changed since the pin
```

A claim is *broken* rather than stale when something cannot be resolved: an unknown ID, a
selector that matches nothing, or a revision that is not in the object store. Broken claims
are also reported as `claim-broken` errors.

### `broad`

A range is *broad* when it covers more than
[`coverage.broad_share`](config-file.md#coveragebroad_share) of a file's non-blank lines in
a file with at least [`coverage.broad_min_lines`](config-file.md#coveragebroad_min_lines)
non-blank lines. A reference in the string form selects the whole subject, so it is broad
whenever the file is long enough. `broad = "…"` acknowledges the claim's broad ranges and
explains why. Acknowledged ranges are still reported and still excluded from *narrow*
coverage, but `evidence assess coverage --broad` no longer fails because of them:

```text
broad: a range over 50% of the counted lines of a file of at least 5 lines
  broad (acknowledged) r#all  r#1-8  8/10 lines (80%)  — Every line rests on the source.
  broad (acknowledged) r#all  src#1-10  10/10 lines (100%)  — Every line rests on the source.
2 broad range(s), 0 not acknowledged
```

## `[[primary]]`

A range declared as primary information: content that originates in this subject and
requires no evidence. Coverage counts primary ranges as backed but reports them separately
from matched claims.

| Key | Type | Default | Meaning |
|---|---|---|---|
| `select` | selector | required | The range; `{ whole = true }` for the whole subject. |
| `note` | string | none | Free-form note. |

## `[[requirements]]`

In new definitions, write `[[extensions.assess.requirements]]`. The Assessment Extension also accepts the version 1 shorthand below. A requirement names a part of the subject. A claim elsewhere satisfies it with a reference to this
subject that names the requirement in `satisfies`; requirement coverage then reports which
requirements are matched.

| Key | Type | Default | Meaning |
|---|---|---|---|
| `id` | string | required | Stable ID, unique within the file. |
| `select` | selector | required | The range of the subject stating the requirement. |
| `note` | string | none | Free-form note. |

```toml
# defs/policy.evid
version = 1
id = "policy"
subject = "../spec/policy.md"

[[requirements]]
id = "sla-high"
select = { marker = "sla" }
note = "Patch deadline for high findings."

[[primary]]
select = { whole = true }
```

```toml
# reports/triage.md.evid
[[claims]]
id = "deadline"
select = { lines = "12" }
evidence = [{ ref = "policy", select = { marker = "sla" }, satisfies = "sla-high" }]
```

```console
$ evidence assess coverage --requirements policy
policy sha256:8eb6e718645f  100.0% of 1 requirement(s) matched
  matched        sla-high             lines 6-6      triage#deadline (matched)
```

Use `extensions = { assess = { satisfies = "sla-high" } }` in a new citation. The
Assessment Extension reports a broken requirement citation when its metadata names an
undeclared requirement or the selected text differs from the declared range.

## `[[scope]]`

Use `[[extensions.assess.scope]]` for new definitions. These entries say which parts of the subject coverage counts. Without any including entry, the whole
subject counts; entries with `exclude = true` then remove parts, such as front matter or
chapters nothing depends on. When including entries are present, only the parts they name
count.

| Key | Type | Default | Meaning |
|---|---|---|---|
| `path` | string | every file | For directory subjects: a file, or a directory (every file under it), inside the subject. |
| `select` | selector | whole files | The range of each file the entry covers. |
| `exclude` | boolean | `false` | Exclude the part instead of counting it. |
| `note` | string | none | Why the part is included or excluded. |

```toml
[[scope]]
select = { lines = "1-3" }
exclude = true
note = "Front matter."
```

```text
reports/triage.md sha256:c436b7763a37  100.0% backed (100.0% by matched claims, rest primary); without broad claims 100.0% (100.0%)
  matched 5  primary 0  stale 0  broken 0  uncovered 0  (non-blank lines)  excluded by scope 3
  excluded  lines 1-3       summary
```

For a directory subject, include one directory and exclude a line of one file in it:

```toml
[[scope]]
path = "guide"

[[scope]]
path = "guide/install.md"
select = { lines = "2" }
exclude = true
```

See [Coverage](../../book/tools/coverage.md).

## Members

`[members]` turns a subject that is a list (a JSON array or JSON Lines) into a set of
member pairs, one per entry. Each member has its own evidence file, history, and
productions, and is updated independently. Use it when every entry in a list warrants its
own page or report, such as one page per CVE in a feed.

| Key | Type | Default | Meaning |
|---|---|---|---|
| `key` | string | required | JSON Pointer to the stable key of each entry, e.g. `/id`. |
| `id` | string | required | Template for each member's ID, e.g. `cve-{member.id}`. |
| `subject` | string | required | Template for each member's subject, relative to this evidence file's directory. |
| `template` | table | `{}` | Definition shared by every member. |
| `on_removed` | `"keep"` or `"delete"` | `"keep"` | What happens to a member that is no longer listed. |

### `key`

A JSON Pointer to a field of each entry whose value is a non-empty string or a number.
Members are matched to entries by this key, so a member keeps its ID and history when
other fields of its entry change. An entry without a usable key is skipped, and when a key
is listed twice, the first entry wins; both conditions produce `member-list` warnings:

```text
warning[member-list] cves.jsonl.evid /members/key: key `101` is listed twice; the first entry wins
```

### `id` and `subject`

Templates that must contain at least one `{member.FIELD}` placeholder; without one, every
member would get the same ID or subject. The resulting ID must be a valid evidence ID. The
member's evidence file is the sidecar of its subject. A value inserted into `subject` must
not contain an empty, `.`, or `..` path segment or a backslash, so an entry cannot place a
member outside the intended directory.

### `template`

The definition every member starts from: any definition key except `version`, `id`,
`subject`, `members`, `member_of`, and `member`. `{member.FIELD}` is replaced in every
string of the template with a top-level string, number, or boolean field of the entry.
Inside the template's `productions` and `verify` tables, braces in the inserted value are
doubled, so text from the list that looks like a placeholder stays literal in commands.
`{member.FIELD}` is not a run-time placeholder: it is replaced when the member's definition
is composed, before anything runs, and using it anywhere else is an error.

### `on_removed`

`keep` (the default) retains a member whose entry disappeared and reports it as stale
(``no longer listed by `services` ``) until you delete its member file; deleting the file
removes the pair, records the removal in its history, and leaves the subject file in place.
`delete` removes the pair automatically unless other pairs depend on it, in which case it
is kept and reported.

### Example

```toml
# cves.jsonl.evid
version = 1
id = "cves"

[members]
key = "/id"
id = "cve-{member.id}"
subject = "cves/{member.id}.md"
on_removed = "delete"

[members.template]
title = "{member.title}"
description = "CVSS {member.score}"

[[members.template.productions]]
name = "page"
writes = ["subject"]
acquisition = false
run = ["sh", "-c", "printf '# %s\\n' \"$1\" > \"$2\"", "sh", "{member.title}", "{output}"]
```

With `cves.jsonl` holding

```json
{"id": 101, "title": "Parser overflow", "score": 9.8}
{"id": 102, "title": "Weak default", "score": 5.0}
```

`evidence update` creates one member per entry and runs each member's production:

```text
added   member 101 of cves  cves/101.md.evid
added   member 102 of cves  cves/102.md.evid
changed   cve-101/page  subject changed sha256:7f4f0ede07e9  never run; run `evidence update`
changed   cve-102/page  subject changed sha256:c4ada56562b1  never run; run `evidence update`
```

The composed definition of `cve-102` has the description `CVSS 5.0`. Changing the title of
entry 101 makes only `cve-101` stale, for two reasons: its composed production changed and
its entry changed.

```text
stale    cve-101  cves/101.md
  page: the production definition changed since the last run
  page: its entry in `cves` changed
```

Removing entry 102 with `on_removed = "delete"` removes its pair:

```text
removed member 102 of cves  cves/102.md.evid
```

### Member Files

`evidence update` writes a member file for every new entry:

```toml
# Member of `cves`: generated by `evidence update` from its `[members]` template.
# Fields added here override the template for this member only.
version = 1
member_of = "cves"
member = "101"
```

| Key | Type | Meaning |
|---|---|---|
| `version` | integer | Must be `1`. |
| `member_of` | string | ID of the parent whose subject is the list. |
| `member` | string | Key of this member's entry in the parent's list. |

Any other definition key added to a member file overrides the template for this member
only: tables are merged key by key, and every other value replaces the template's. Adding
`title = "Authentication"` to one member file changes that member's title while keeping the
template's `tags`. The ID, subject, and members of a member come from the parent:

```text
error[member] cves/101.md.evid:6 /id: `id` of a member comes from its parent's `[members]`
```

## `[wiki]`

Use `[extensions.wiki]` to configure how the subject appears in a wiki. The Wiki Extension reads that table and the legacy `[wiki]` shorthand.

| Key | Type | Default | Meaning |
|---|---|---|---|
| `kind` | `"article"`, `"category"`, `"term"` | `"article"` | An ordinary page; a category page listing the pages that name it in `categories`; or a term (glossary) page explaining a word used across several pages. |
| `aliases` | array of strings | `[]` | Other names the page is found and linked by; `[[alias]]` links to it. |
| `categories` | array of strings | `[]` | Categories the page belongs to, each named by a category page's title, alias, or ID, as in a `[[link]]`. A category without a page is *wanted*. |
| `hidden` | boolean | `false` | Exclude the page from navigation, listings, and search; it can still be linked. |

```toml
[wiki]
kind = "article"
aliases = ["Policy"]
categories = ["Security"]
```

See [Wikis](../../book/tools/wikis.md) and [evidence wiki](../evidence-wiki.md).

## References

A reference points from a claim's `evidence` or a production's `inputs` to another pair.
It has a string form and a detailed form.

The string form is an evidence ID. It refers to the whole subject at its current version,
so any change to that subject counts:

```toml
evidence = ["raw"]
```

The detailed form is a table:

| Key | Type | Allowed in | Meaning |
|---|---|---|---|
| `ref` | string | claims, inputs | Evidence ID. Required. |
| `select` | selector | claims, inputs | Part of the referenced subject; only changes to this part count. |
| `path` | string | claims, inputs | For a directory subject: the file inside the directory. |
| `revision` | snapshot ID | claims, inputs | A fixed version: `sha256:` followed by 64 lowercase hex digits. |
| `as` | string | inputs | Name used in `{input.<name>}`; defaults to the ID. |
| `satisfies` | string | claims | ID of a requirement declared by the referenced pair. |

`as` in a claim reference and `satisfies` in an input are errors
(`` `as` belongs in production inputs, not claim references ``,
`` `satisfies` belongs in claim references, not inputs ``). An ID that names no pair is an
error unless the reference has a fixed revision:

```text
error[unknown-ref] err.md.evid: references unknown evidence `ghost`
```

### `select`

Narrows the reference to part of the referenced subject, using a [selector](#selectors).
The selector is resolved against the referenced version, its content is hashed when the
claim is pinned or the input is captured, and only a change to that content makes the
claim or production stale (see the examples under [Pins and Staleness](#pins-and-staleness)
and [`inputs`](#inputs)). A selector that no longer resolves makes the claim broken, and
`evidence status` reports a `claim-broken` error naming the claim and the reference.

### `path`

Names one file inside a directory subject. Combine it with `select` to cite a range of that
file:

```toml
evidence = [{ ref = "docs", path = "guide/install.md", select = { lines = "1-2" } }]
```

### `revision`

Fixes the reference to one snapshot. A fixed reference never follows the subject, so later
changes to the referenced subject do not make the claim stale; use it to cite what a source
stated at a specific point in time. The snapshot ID of a file is the SHA-256 digest of its
bytes, so `shasum -a 256 src.json` prints the digest of the current file:

```toml
evidence = [{ ref = "src", revision = "sha256:5c800dc2c0f06ca9fe8936e3b390e95b2d792974d5020bfdc19721b6e8060f5d", select = { json_pointer = "/findings/0/severity" } }]
```

The revision must be in the object store; otherwise the claim is broken and reported as a
`claim-broken` error.

A malformed value is a schema error (``invalid revision … use a snapshot id `sha256:…` ``).

### `as`

The name of an input in placeholders. Without `as`, an input is named by its ID. Use it
when two inputs reference the same ID with different selections, or to give a long ID a
shorter name.

### `satisfies`

The ID of a requirement declared in the referenced pair's `[[requirements]]`. It must not
be empty, and the target must declare it. See [`[[requirements]]`](#requirements).

### Reference Keys

`evidence status` and other commands display a reference as a key: the ID, followed by
`:path`, `#selector`, and `@revision` when present, such as
`raw#json_pointer=/findings/0/severity` or `docs:guide/install.md#lines=1-2`.

## Selectors

A selector names a part of a text document without depending on exact byte offsets. It is a
table with exactly one key, used as the `select` of claims, primary ranges, requirements,
scope entries, and references.

| Selector | Selects |
|---|---|
| `{ whole = true }` | The whole document. |
| `{ lines = "40-58" }` | A 1-based inclusive line range. |
| `{ heading = "## Impact" }` | A Markdown section, including its subsections. |
| `{ json_pointer = "/findings/3" }` | One JSON value. |
| `{ jsonl_pointer = "/3/severity" }` | One value in JSON Lines. |
| `{ yaml_pointer = "/findings/3" }` | One value in JSON-compatible YAML. |
| `{ toml_pointer = "/server/port" }` | One value or contiguous table in TOML. |
| `{ xpath = "//item[@id='3']" }` | One XML node. |
| `{ css = "main > #summary" }` | One HTML element. |
| `{ csv = "row=2-4" }` | Consecutive records in CSV. |
| `{ tsv = "cell=2,3" }` | One field in TSV. |
| `{ text_fragment = "#:~:text=Release%20notes" }` | A unique exact excerpt from the source. |
| `{ marker = "intro" }` | The lines between a `span:intro` and a `/span:intro` marker. |
| `{ command_marker = "Parser::parse" }` | The named range in a subject produced with `marker_input`. |

The following Markdown document illustrates selections by heading, lines, and markers. The line numbers
match those reported by `evidence assess coverage doc --lines`.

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

| Claim `select` | Resolved lines |
|---|---|
| `{ lines = 3 }` | 3 |
| `{ heading = "## Impact" }` | 5-12: the heading up to the next heading of the same or a higher level, including `### Detail` |
| `{ heading = "Background" }` | 13-22: the last section runs to the end; `## not a heading` inside the code block is not a heading |
| `{ marker = "quote" }` | 20-21: the lines between the markers, not the markers themselves |

### `whole`

`{ whole = true }` selects the whole document. The value must be `true`. A reference in the
string form behaves like a reference with `select = { whole = true }`.

### `lines`

`N` or `START-END` as a string, or a single line as a positive integer: `lines = 12`,
`lines = "12"`, and `lines = "40-58"` are all valid. Lines are 1-based, and `START` must
not exceed `END`. `"0"` is a schema error, and a reversed range is rejected when the file
is read:

```text
error[toml] d2.txt.evid:5: invalid line range `9-3`: expected `N` or `START-END` with 1 <= START <= END
```

A range beyond the end of the document cannot be resolved:

```text
… range lines=6-40: lines 6-40 are out of range (document has 7 lines)
```

A line range does not shift when lines are inserted above it, so prefer `heading` or
`marker` for documents that are edited frequently.

### `heading`

The heading text, optionally preceded by `#`s and a space to constrain the level:
`"## Impact"` matches only a level-2 heading, while `"Impact"` matches a heading of any
level. The text must equal the heading's text after trimming, and inline code counts as
text. Headings inside code blocks are ignored. The selection runs from the heading line up
to the next heading of the same or a higher level. If no heading matches, or more than one
matches, the selector cannot be resolved:

```text
… range heading=## Nope: heading `## Nope` not found
… range heading=Dup: heading `Dup` is ambiguous (2 matches)
… range heading=### Dup: heading `### Dup` not found
```

### `json_pointer`

An [RFC 6901](https://www.rfc-editor.org/rfc/rfc6901) JSON Pointer, such as
`/findings/0/severity`. The selected range is the text of that value in the document, so a
pointer to an object covers all of its lines. A pointer that does not exist cannot be
resolved (``JSON pointer `/findings/9` not found``).

### Structured Data Pointers

The `jsonl_pointer`, `yaml_pointer`, and `toml_pointer` keys use the same RFC 6901
syntax as `json_pointer`. For example, cite a nested YAML value and the fourth nonblank
JSON Lines record:

```toml
evidence = [
  { ref = "policy", select = { yaml_pointer = "/limits/max" } },
  { ref = "events", select = { jsonl_pointer = "/3/severity" } },
]
```

YAML requires one document with unique string keys and finite numbers. Anchors, aliases,
and explicit tags are unsupported. TOML tables and arrays of tables resolve when there
is one contiguous source range for the value. For example, `/workers/0/name` selects
the value of `name` in the first `[[workers]]` entry. Pointer selections compare parsed
values, so changes to spacing or key order alone keep an existing citation current.

### XML and HTML

`xpath = "//release[@id='stable']/version"` selects an XML node using XPath 1.0.
`css = "main > article.summary"` selects an HTML element using the CSS selector subset
described in the [selector specification](../../../spec/interfaces.md#xml-and-html).
Write a query that matches exactly one node or element. For a non-void HTML element
include explicit closing markup in the source. The selected bytes include the tags for
elements, so edits to their markup can affect citations.

### CSV and TSV

Use `csv = "row=2"`, `csv = "row=2-4"`, or `csv = "cell=2,3"`. For tab-separated
records use `tsv` with the same coordinates. Row and column numbers start at one and
include any header. Quoted multiline fields occupy one logical record. A cell selection
tracks the decoded field text, so an edit to another field in the same row does not
affect the citation.

### Text Fragments

Use `text_fragment = "#:~:text=Release%20notes"` for a unique excerpt in a UTF-8 file.
`{ text_fragment = "text=START,END" }` selects from `START` through `END`, including
both. The selector searches case-sensitive source text, including Markdown syntax
when present. It rejects ambiguous matches.

For these selectors, a reference records the source evidence ID, the snapshot in which
it resolved, and the selected part's identity. A fixed citation reads that snapshot.
For a production input, the selector decides which changes trigger a run, and the
command receives the captured file as usual.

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
exactly once, and the pair must enclose at least one line:

```text
… range marker=open: marker `open`: begin or end marker missing
```

### `command_marker`

To cite a Rust method by name, give the source file and your parser script evidence IDs
(`parser-source` and `parser-tool` in this example). Define a separate produced subject
in `parser.marked.evid`:

```toml
version = 1
id = "parser-markers"
format = "text"

[[productions]]
name = "mark-methods"
writes = ["subject"]
inputs = ["parser-source", "parser-tool"]
marker_input = "parser-source"
run = ["python3", "{input.parser-tool}", "{input.parser-source}"]
stdout = true
```

Have the parser print JSON entries of the form `[name, start, end]`, for example
`[["Parser::parse", 43, 87]]`. Use zero-based UTF-8 byte offsets with an exclusive
end. Each name must be unique and each range must select text in the supplied file.
An empty list records no markers. The parser can also write the list to `{output}`
if it uses an output path.

Run `evidence update parser-markers` to produce `parser.marked`. The adopted document
contains a copy of the source and the validated marker index. Cite a method from a
claim using the ID of the produced subject:

```toml
evidence = [{ ref = "parser-markers", select = { command_marker = "Parser::parse" } }]
```

The production records the source and parser snapshots used by the command. Editing
either input schedules a refresh. A pin continues to match when the method moves and
its selected text stays the same. `evidence log parser-markers` shows the inputs and
result of each run. See [the selector specification](../../../spec/interfaces.md#command-markers)
for the full output contract.

## Placeholders

Placeholders are names in braces, expanded when a command runs. They are expanded in `run`,
each `env` value, `cwd`, `stdin`, and `locator` of productions and `[verify]`, with
`{locator.KEY}` additionally available in `reconstruct`.

| Placeholder | Value | Restrictions |
|---|---|---|
| `{output}` | Path the command writes the new subject to; in `[verify]`, the candidate version. | Only in productions that write the subject, and in `[verify]`. |
| `{claims}` | Path the command writes its claims document to. | Only in productions that write claims. |
| `{subject}` | Read-only copy of the subject version the run sees. It does not exist before the first adopted version. | |
| `{root}` | The project root. | |
| `{dir}` | Directory of the evidence file. | |
| `{id}` | The evidence ID. | |
| `{cache}` | Persistent cache directory for this pair, preserved between runs. | |
| `{context}` | JSON file describing the run (see below). | |
| `{input.NAME}` | Read-only copy of input `NAME` at the captured version. | `NAME` must name an input of this production. |
| `{input.NAME.snapshot}` | Snapshot ID of input `NAME`. | As above. |
| `{env.NAME}` | Environment variable `NAME`; an error if it is unset. | Not in string `locator` values. |
| `{locator.KEY}` | A recorded locator value. | Only in `reconstruct`. |
| `{{` and `}}` | A literal `{` and `}`. | |

A `{` always opens a placeholder, so write a literal brace as `{{` or `}}`—for example, in
JSON written by `printf` or in a shell group in `sh -c`. This production uses `{{` and `}}`
for a shell group, and also demonstrates `{subject}` and `{cache}`: the first run sees no
previous subject, and the cache directory preserves its contents between runs.

```toml
[[productions]]
name = "append"
writes = ["subject"]
acquisition = false
run = ["sh", "-c", "{{ [ -f \"$1\" ] && cat \"$1\"; echo run; }} > \"$2\"; echo x >> \"$3/count\"; wc -l < \"$3/count\" >> \"$2\"", "sh", "{subject}", "{output}", "{cache}"]
```

After `evidence update acc`, the subject contains `run` and `1`; after a second
`evidence update --force acc`, it contains `run`, `1`, `run`, `2`.

Other placeholder errors:

```text
error[placeholder] w.md.evid:13 /productions/0/run/1: `{output}`: production `c` does not write the subject
error[placeholder] … `{input.nope}` does not name an input of `x`
error[placeholder] … `{claims}` is only available to productions that write claims
```

`{member.FIELD}` is not a run-time placeholder; see [Members](#members).

### The Context File

`{context}` and `EVIDENCE_CONTEXT` name a JSON file written for each run, for programs that
prefer one structured description to many arguments.

| Field | Meaning |
|---|---|
| `version` | Context format version, `1`. |
| `id` | Evidence ID. |
| `run` | Run ID. |
| `production` | Production name. |
| `writes` | The production's `writes`. |
| `namespace` | The production's namespace, when it has one. |
| `content` | `produced` or `editable`. |
| `title` | The pair's title, when set. |
| `subject` | Same as `{subject}`. |
| `subject_snapshot` | Snapshot ID of the current subject version, when there is one. |
| `evidence_file` | Path of the evidence file. |
| `output` | Same as `{output}`. |
| `claims` | Same as `{claims}`. |
| `inputs` | One object per input: `id`, `name`, materialized `path`, `snapshot`, and `fixed`. The declared `reference` includes any file or range selection. `storage` is `plain`, `encrypted`, or `null` when unknown. |
| `previous` | From earlier runs, when available: the adopted `snapshot`, the production's last `locator` values, and its last generated `claims`. |

## Durations

`interval`, `timeout`, and `execution.timeout` take a duration: a sequence of numbers with
units, such as `30m`, `6h`, `1d`, `2weeks`, `1h 30m`, or `1 day`. Only fixed units are
accepted (seconds, minutes, hours, days, and weeks; one day equals 24 hours). Months and
years have no fixed length and are rejected, as are zero and negative durations:

```text
error[schema] d3.txt.evid:7 /productions/0/interval: invalid duration `soon`: use e.g. `30m`, `6h`, `1d`, `2weeks`, `1h 30m`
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
| `schema` | error | The file does not match the JSON Schema: a missing or unknown key, a wrong type, or an invalid ID, line range, duration, or revision. |
| `id` | error | The ID is not a valid evidence ID. |
| `subject` | error | `subject` is empty or names an evidence file. |
| `subject-writers` | error | More than one production writes the subject. |
| `duplicate` | error | A production name, input name, or claim ID is used twice. |
| `production` | error | `writes` lists an output twice or names nothing. |
| `namespace` | error | A missing, unneeded, or overlapping namespace, or a claim in `[[claims]]` inside one. |
| `reference` | error | `as` in a claim reference, `satisfies` in an input, or an empty `satisfies`. |
| `claim` | error | A claim without evidence. |
| `cycle` | error | A production reads its own current subject, or productions form a loop. |
| `run` | error | `run`, or a locator command, has no program. |
| `action-field` | error | `stdout` or `locator` in `[verify]`. |
| `placeholder` | error | An unknown, misplaced, or malformed placeholder. |
| `reconstruct-acquisition` | error | `reconstruct` without an acquisition that has locator values. |
| `reconstruct-placeholder` | error | `reconstruct` uses a locator key that does not exist. |
| `members` | error | An invalid `[members]` table or a member definition that cannot be composed. |
| `member` | error | An invalid member file, or one that sets a key reserved for the parent. |
| `member-list` | warning | An entry of the parent's list was skipped. |
| `unknown-ref` | error | A reference names no pair. |
| `duplicate-id` | error | Another evidence file already uses the ID. |
| `duplicate-subject` | error | Another evidence file already describes the subject. |
| `subject-outside-project` | warning | The subject lies outside the project. |
| `missing-subject` | warning | An editable subject does not exist yet. |
| `program-not-found` | warning | A program of `run`, a locator, or `[verify]` is not on `PATH`. |
| `input-not-ready` | warning | A produced input has not been produced yet. |
| `verify-unused` | warning | `[verify]` without a production that writes the subject. |
| `schema-file` | error | The declared JSON Schema file could not be read. |
| `schema-definition` | error | The declared subject schema could not be compiled or its settings conflict with the subject format. |
| `subject-schema` | error | The current subject does not match its `[schema]`. |
| `snapshot-missing` | warning | The adopted version is not in the object store. |
| `claim-broken` | error | A claim cannot be resolved. |
| `generated-orphaned` | error | Generated claims remain from a production that was removed, stopped writing claims, or changed its namespace. |

See [evidence status](../evidence-status.md) and
[Checking Status](../../book/basics/checking-status.md).

## See Also

[Configuration File](config-file.md), [Glossary](glossary.md),
[evidence update](../evidence-update.md), [evidence status](../evidence-status.md),
[evidence assess](../evidence-assess.md)
