# Interfaces

This chapter defines the surfaces through which the model of the earlier chapters is written
down and operated. A definition can be written in an evidence file or rendered by a template. How one participant runs evidence
is written in configuration. Rust programs use `evidence-client` to operate on a project. The
`evidence` command uses the same client and provides a terminal interface.

```mermaid
flowchart LR
    author(("author"))
    evid["evidence files<br/><i>definitions, shared</i>"]
    config["configuration<br/><i>per participant</i>"]
    cli["evidence"]
    app["Rust application"]
    client["evidence-client"]
    ext["evidence-NAME<br/><i>Extension on PATH</i>"]
    core["Core"]
    author -- writes --> evid
    author -- writes --> config
    author -- runs --> cli
    app --> client
    cli --> client
    client --> core
    client -. through the CLI process adapter .-> ext
    ext --> core
    core -- reads --> evid
    core -- reads --> config
```

The two kinds of file are kept apart for the reason the model keeps definitions apart from what
has been recorded. A definition is shared, recorded, and identified by its content, so it has to
mean the same thing on every participant's system. Configuration is local, since AGENTS.md lets
each participant record and work independently. Anything that could make one definition behave
differently from one participant to another therefore belongs in the definition, or nowhere.

Explicit evidence IDs contain at most 128 ASCII bytes. JSON Pointer selection checks the
entire JSON document before extracting a range. It rejects duplicate object keys, invalid
number syntax, trailing content, and nesting deeper than 256 levels.

## The Evidence File

An evidence file is a TOML document holding the definition of exactly one piece of knowledge. It is normally
named after its subject with `.evid` appended and sits beside it. Every evidence file begins by
declaring `"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"`. It
contains only what its author declares. Adopted versions, pins, and runs are kept in
`.evidence/`, and unknown top-level keys (including `state`) are rejected. The file therefore
never has to be rewritten to record what happened, and every change to it is a change of the
definition.

An evidence file may omit `id`; the Ledger issues an opaque `ev_<32hex>` identifier when the
knowledge is first adopted, and move tracking preserves that Ledger ID if the file is later moved.
An omitted `visibility` inherits confidentiality from dependencies and the project's
`store.encryption` default (enabled by default). Setting `visibility = "public"` requires all
dependencies to be public; `visibility = "confidential"` stores encrypted snapshots using a
dual-wrapped DEK (unlocked by either the project key or exact confidential dependency
possession); `visibility = "local"` keeps accepted snapshots on the originating worktree without
transferring content bytes. A definition can live under a mirrored path such as
`evidence/docs/page.md.evid` and name its subject as `../../docs/page.md`. Ledger records
resolve this relative to the definition and verify that the result stays inside the project.

The running example of [The Currency of Knowledge](freshness.md) is written in two such files:

```toml
# summary.md.evid
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "summary"                    # optional alias; omitted -> Ledger issues ev_<32hex>

[[evidence]]                      # a part of the subject and what it rests on
id = "total"
at = "heading:## Total"           # the claimed part (omitted = whole subject)
from = "./total.txt"              # shorthand reference to the whole of total.txt
note = "The section states the generated total."

[[evidence]]
id = "alice"
at = "heading:## Alice"
from = "./scores.csv#lines:3"
note = "Alice's score is the third line of the table."

[meta]                            # opaque to Core; interpreted by Extensions
title = "Score summary"
description = "A short report on the scores."
tags = ["report"]
author = "Ada Lovelace"
```

```toml
# total.txt.evid
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "total"

[evidence]
from = "./scores.csv"
by = "sum"

[commands.sum]
run = ["awk", "-F,", "NR > 1 {{ s += $2 }} END {{ print s }}", "{input}"]
stdout = true
timeout = "1m"

[commands.sum.verify]             # every candidate version must pass before it is adopted
run = ["grep", "-Eq", "^[0-9]+$", "{output}"]
```

### One Subject per File

The subject of an evidence file is its own path without `.evid`, unless `subject` names another
path, relative to the evidence file's directory or absolute (`subject` must be non-empty and
must not end with `.evid`). A subject outside the project is allowed but draws a warning
(`subject-outside-project`), because a copy of the project alone does not contain it. Three
uniqueness rules follow from the model, and each prevents a piece of knowledge from having two answers to a
question that must have one:

| Rule | Question with a single answer |
|---|---|
| a Ledger ID or explicit `id` alias identifies one piece of knowledge or template | which history a record belongs to, since history is held per identifier |
| a subject is described by one effective definition | what the definition of this knowledge is |
| at most one evidence entry declares `by` | what the present version of generated knowledge is: the version *its* command last produced |

An automated evidence entry (`by`) always produces the whole subject and cannot set `at`. It
may not read the subject's current version in `from` (`self-input`), since its result would
then be an input to itself. It may read the version it last produced through the `{subject}`
placeholder, or read a fixed revision of itself.

### Keys by Concept

The keys of the top level and of each table are fixed (`deny_unknown_fields`). A key that is
not listed is an error, so a misspelt key cannot silently stop meaning anything.

| Concept | Key | Meaning |
|---|---|---|
| schema | `"$schema"` | required; must be `"https://evidence-cli.github.io/schemas/v1/evid.schema.json"` |
| identity | `id` | optional explicit alias: lowercase letters, digits, `.`, `_`, `-`, starting with a letter or digit, at most 128 bytes; when omitted, Ledger issues `ev_<32hex>` |
| | `subject` | optional subject path (relative to `.evid` directory or absolute) when not using the sidecar path |
| | `format` | optional: `json`, `jsonl`, `toml`, `yaml`, `xml`, `html`, `csv`, `tsv`, `markdown`, `text`, `directory`, or `binary`; inferred from the subject path when omitted |
| contract | `schema` | optional structural JSON Schema contract: a file path string, an inline JSON Schema object table, or a boolean (`true` or `false`) |
| confidentiality | `visibility` | optional: `"public"`, `"confidential"`, or `"local"`; omitted inherits from dependencies and `store.encryption` |
| evidence | `evidence` | optional single `[evidence]` table or `[[evidence]]` array of tables (`id?`, `at?`, `from?`, `by?`, `note?`, `unreliable?`) |
| template | `each` | optional `[each]` table (`from`, `key` or `by`, `id?`): the document becomes a template that renders the other keys once per keyed item of `from`, substituting `${/pointer}` placeholders |
| generation | `commands` | optional `[commands.<name>]` command lifecycle definitions referenced by `evidence[].by` |
| metadata | `meta` | optional generic `[meta]` table opaque to Evidence Core; ignored by the freshness of its own knowledge and by fingerprints; a query can compare its values |

#### Subject Schema Validation

When `schema` is declared, Core validates subjects whose format is `json`, `jsonl`, `toml`,
`yaml`, `csv`, `tsv`, or `markdown` (declaring `schema` on other formats fails schema
preparation):

- **File path**: `./` and `../` paths resolve relative to the `.evid` directory; bare relative
  paths resolve against the `.evid` directory if the file exists there, otherwise against the
  project root. Local `$ref` URIs inside the schema resolve as local files and their digests are
  included in the command fingerprint. Validation uses the captured schema and its captured
  references. A different fingerprint at the adoption check fails the attempt.
- **Inline object**: a JSON Schema written directly as a TOML table under `[schema]`.
- **Boolean**: `true` accepts every parsed value; `false` rejects every value.
- **Format decoding**: `json`, `toml`, and `yaml` validate as a single JSON value; `jsonl`
  validates each nonblank line independently; `csv` and `tsv` validate as
  `{ "columns": [...], "rows": [{ "<col>": "<field>", ... }] }` (requiring non-empty unique
  headers and equal row width); `markdown` validates the document's heading outline.
- **Enforcement**: automated commands validate candidate outputs before `[commands.<name>.verify]`
  and adoption, failing the run on violation and keeping the previous adopted version. Manual
  (editable) subjects are checked during `status` and validation, reporting `subject-schema`
  diagnostics (capped at 20 violations per validation) and marking the knowledge `broken`.

### Productions

An automated evidence entry sets `by = "<name>"`, naming a `[commands.<name>]` table that
declares the command lifecycle, and optionally sets `from` to declare its inputs. Every command
table declared under `[commands.<name>]` should be referenced by an entry's `by` (unreferenced
commands draw a `command-unused` warning).

| Key | Meaning |
|---|---|
| `run` | required non-empty array of program and arguments; executed directly without a shell |
| `stdout` | optional boolean (default `false`); captures standard output directly to `{output}` |
| `stdin` | optional file fed to standard input (relative to the `.evid` directory) |
| `env` | optional map of extra environment variables |
| `cwd` | optional working directory relative to the `.evid` directory (defaults to the `.evid` directory) |
| `timeout` | optional duration after which the command is killed; defaults to `execution.timeout` |
| `[commands.<name>.verify]` | optional procedural check (`run`, `stdin?`, `env?`, `cwd?`, `timeout?`) run on every candidate subject at `{output}` before adoption |
| `[commands.<name>.reproduce]` | optional reproduction lifecycle (`locate`, `run?`, `stdout?`, `stdin?`, `env?`, `cwd?`, `timeout?`) |
| `[commands.<name>.refresh]` | optional refresh policy (`interval`) |

`timeout` (on the command, `verify`, and `reproduce`) and `refresh.interval` control when and
for how long a command runs, not what it yields, so they are excluded from the command
fingerprint and changing them makes nothing stale.

An automated entry's `from` accepts a single reference, an array of references, or a named map
`{ alias = <reference>, ... }`. Each input's placeholder name is its explicit map key when
using the named map form; otherwise, the target string itself when it contains neither `/` nor
`.`, or else the file stem (the substring before the first `.` of the target's file name). If
two inputs would derive the same name, the definition is rejected (`duplicate`) and must use a
named map.

### Acquisitions

A command that fetches data from outside the project declares `[commands.<name>.reproduce]` to
record version locators (`locate`) and optionally reacquire recorded versions (`run`):

```toml
# rates.json.evid
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "rates"

[evidence]
by = "fetch"

[commands.fetch]
run = ["curl", "-sSfo", "{output}", "-H", "Authorization: Bearer {env.RATES_TOKEN}", "https://example.org/rates.json"]

[commands.fetch.reproduce]
locate = { url = "https://example.org/rates.json", fetched_by = ["curl", "--version"] }
run = ["curl", "-sSfo", "{output}", "{locate.url}"]

[commands.fetch.refresh]
interval = "6h"
```

Each entry in `reproduce.locate` is either a fixed string (placeholders expanded except
`{env.NAME}`) or a command array (executed without a shell; trimmed standard output is
recorded). Setting `reproduce.run` requires at least one `reproduce.locate` entry
(`reproduce-locate` error otherwise). Any `stdout`, `stdin`, `env`, `cwd`, or `timeout` omitted
from `[commands.<name>.reproduce]` inherits from `[commands.<name>]`.

### Placeholders

A method is written once and run many times, on many systems, against versions that differ from
run to run. Placeholders are the interface between definition and execution: the definition
names what it needs, and each run supplies the concrete value. A command receives copies of the
exact captured input versions rather than reading mutable working files directly.

| Placeholder | Value in a run |
|---|---|
| `{output}` | the path the command writes the new subject to; in `verify`, the candidate |
| `{lineage}` | in `[commands.<name>].run` only: the path the command writes the [lineage](#lineage) of its output to |
| `{subject}` | a read-only copy of the subject's present version |
| `{input}` | a read-only copy of the single declared `from` input (requires exactly 1 input) |
| `{input.snapshot}` | the snapshot ID of the single declared `from` input (requires exactly 1 input) |
| `{input.NAME}` | a read-only copy of input `NAME` at the captured version |
| `{input.NAME.snapshot}` | the snapshot ID of input `NAME` |
| `{root}`, `{dir}`, `{id}` | the project root, the evidence file's directory, the Ledger evidence ID |
| `{cache}` | a persistent cache directory for this piece of knowledge |
| `{context}` | a JSON file describing the run and the versions used |
| `{env.NAME}` | the environment variable `NAME`; a run fails if it is unset |
| `{locate.KEY}` | in `reproduce.run` only: the recorded locator value `KEY` |
| `{{`, `}}` | a literal `{` or `}` |

The `{context}` JSON file contains `version` (`2`), `id`, `run`, `command`, `content`
(`"editable"` or `"produced"`), `title` (from `meta.title` when it is a string), `subject`,
`subject_snapshot` (when available), `evidence_file`, `output`, `inputs`, and `previous`
(`snapshot` and `locator` when available). Each element of `inputs` carries `id`, `name`,
`path`, `snapshot`, `storage` (nullable), `reference`, and `fixed`. A program name with a
relative directory component resolves from `cwd`; a bare name resolves using `PATH`.

Placeholders are expanded in `run`, `env`, `cwd`, `stdin`, and `reproduce.locate`. An unknown,
malformed, or out-of-context placeholder is an error (`placeholder` or `reproduce-placeholder`):
`{input}` or `{input.snapshot}` when the command does not have exactly one input, an unknown
`{input.NAME}`, `{lineage}` outside the `run` of the command that produces the subject,
`{locate.KEY}` outside `reproduce.run` or naming an undeclared locator key. A
command that reads `{subject}` depends on its own previous result, so its confidential replay
payload uses project-key wrapping only. `{cache}` is for incremental speedups and is not
recorded.

`{env.NAME}` is allowed in commands and rejected in `reproduce.locate` values. Command
arguments are expanded at run time and not recorded, whereas locator values are recorded after
the run and published with the knowledge. Environment variables often hold credentials, and AGENTS.md
requires that confidential data not leak through derived records.

### Lineage

A command that names `{lineage}` in `run` writes a JSON Lines file to that path. Unlike the
subject, whose form the command chooses and may constrain with `schema`, this file has one form,
published as `lineage.schema.json`. The schema describes each line. Keys it does not list are
errors, and blank lines are ignored.

```jsonl
{"version":1,"complete":["orders"]}
{"at":"csv:row=1","from":[]}
{"at":"csv:row=2","from":["orders#csv:row=5"]}
{"at":"csv:row=3","from":["orders#csv:row=2","orders#csv:row=7"]}
{"from":["orders#csv:cell=2,2"]}
```

The first line is the header:

| Key | Meaning |
|---|---|
| `version` | required; `1` |
| `complete` | optional names of inputs whose every influence on the output is listed; a part of such an input that no entry names has none |

Every further line is an entry:

| Key | Meaning |
|---|---|
| `at` | optional [selector](#selectors) of a part of the output; omitted means the whole output |
| `from` | required list of `<input>` or `<input>#<selector>`, where `<input>` is the name used in `{input.NAME}`; an empty list describes a part that rests on no input, such as a fixed header |

An input without a selector means the part of it that the entry's `from` in the evidence file
selects. A run fails when the file is missing, does not follow the format, is larger than 1 MiB, or
names an unknown input, a part that does not exist, or a part of an input that `from` does not
select. A directory or binary output has no parts, so its entries omit `at`.
[The Model](model.md#lineage) defines what the entries mean for unreliable evidence.

### Claims and Citations

An `[evidence]` or `[[evidence]]` entry with `by` names the method for generating the
subject. Each entry without `by` declares one **claim**, even on a generated subject. Its
`from` can contain direct citations, queries, or both. Each direct citation selects content.
Each query watches a set of knowledge for additions. A claim can therefore have zero, one,
or many direct citations. Pinning confirms one claim at a time, including its query selections.

| Key | Meaning |
|---|---|
| `id` | optional entry identifier: letters, digits, `.`, `_`, `-`, starting with a letter or digit, at most 128 bytes |
| `at` | optional selector narrowing the claimed part of the subject; omitted means the whole subject |
| `from` | required for manual entries: one reference or a list of references and queries (named maps are only for commands with `by`) |
| `note` | optional explanation of why the grounds support the subject; part of the entry's fingerprint |

Every claim in a definition has a stable key given by its explicit `id` if given, else its normalized
`at` selector string, else `"whole"`. Manual entry keys must be unique within the file
(`duplicate`).

A reference in `from` is written either as a shorthand string or as a full table:

- **Shorthand string**: `<target>[:<path>][@sha256:<64hex>][#<selector>]`
  For example: `"./scores.csv#lines:3"`, `"src/docs:guide/install.md@sha256:...#heading:## Setup"`, `"total"`.
- **Full object**:

| Key | Meaning |
|---|---|
| `ref` | target path or identifier |
| `path` | optional file path inside a directory subject |
| `revision` | optional snapshot ID (`sha256:` + 64 lowercase hex chars); fixes the reference to that content |
| `at` | optional selector narrowing the referenced subject |

Target resolution follows a fixed order:
1. If `target` starts with `./` or `../`, it is normalized relative to the declaring `.evid`
   file's directory and matched against workspace subject paths or `.evid` paths.
2. Otherwise, it is matched in order against: Ledger ID, explicit `id` alias, project-relative
   subject path, or project-relative `.evid` path.

A reference to an unknown target is an error (`unknown-ref`), unless it is fixed to a
`revision`. A fixed revision names content rather than live knowledge, and stays meaningful after
the knowledge is removed.

A **query** is a table `{ query = "..." }` in the list form of `from`. It is written in GQL and
asked of the knowledge graph without its `SELECTS` and `INHERITS_UNRELIABLE` edges. Every value it
returns must be an `Evidence` node (a piece of knowledge) or a `Claim` node (a manual entry), so `RETURN`
decides whether a new file or a new entry counts as an addition. `LIMIT` is rejected, because it
would choose a part of the space for reasons unrelated to its meaning. A query that cannot be
evaluated makes its entry broken (`query-invalid`). One that selects nothing draws a warning
(`query-empty`), because a misspelt property also matches nothing.

| Space | Query |
|---|---|
| every entry that cites `req` | `MATCH (c:Claim)-[:CITES]->(:Evidence {id: 'req'}) RETURN c` |
| all knowledge whose subject is under `docs/adr` | `MATCH (e:Evidence) WHERE 'docs/adr' IN e.dirs RETURN e` |
| every entry marked unreliable | `MATCH (c:Claim) WHERE c.unreliable IS NOT NULL RETURN c` |
| all knowledge its author marked | `MATCH (e:Evidence) WHERE 'auth' IN e.meta.tags RETURN e` |

Core gives no meaning to `[meta]`. A query compares the values it names, as a `json` selector
picks a value out of a document Core does not understand. An entry with `by` cannot use a query.

### Durations

`refresh.interval`, `timeout`, and `execution.timeout` are durations written as numbers with
fixed units: `30m`, `6h`, `1d`, `2weeks`, `1h 30m`. A day counts as 24 hours and a week as 7
days. Months and years are rejected because they have no fixed length, so a schedule written
with them would not mean the same span everywhere. Zero and negative durations are rejected.

## Selectors

A selector names a part of a document; omitting `at` selects the whole subject. A selector is
written either as a shorthand `<kind>:<value>` string or as a single-key table `{ <kind> = <value> }`.
Resolving a selector against a version yields exactly one part or fails, and it fails whenever
more than one part could be meant.

| Shorthand | Object form | Selects | Fails when |
|---|---|---|---|
| `"lines:12"`, `"lines:40-58"` | `{ lines = 12 }`, `{ lines = "40-58" }` | a 1-based, inclusive range of lines | the range reaches past the end; zero or reversed ranges are invalid |
| `"heading:## Impact"` | `{ heading = "## Impact" }` | a Markdown section: the heading line up to the next heading of the same or higher level | no heading matches; more than one matches |
| `"json:/findings/3"` | `{ json = "/findings/3" }` | the JSON value at an RFC 6901 pointer, with its source text | the document is not JSON; the pointer is malformed or names nothing |
| `"jsonl:/3/severity"` | `{ jsonl = "/3/severity" }` | a value in a JSON Lines stream treated as an array | the stream or pointer is invalid, or the pointer names nothing |
| `"yaml:/findings/3"` | `{ yaml = "/findings/3" }` | a value in a JSON-compatible YAML document | the document or pointer is invalid, or the pointer names nothing |
| `"toml:/server/port"` | `{ toml = "/server/port" }` | a value or table in a TOML document | the document or pointer is invalid, or the value lacks a contiguous source range |
| `"xpath://item[@id='3']"` | `{ xpath = "//item[@id='3']" }` | one XML node selected by XPath 1.0 | the document or expression is invalid, the result is not a unique node, or the node lacks source text |
| `"css:main > #summary"` | `{ css = "main > #summary" }` | one HTML element selected by CSS | the selector is unsupported, absent, ambiguous, or lacks explicit source bounds |
| `"csv:row=2-4"`, `"tsv:cell=2,3"` | `{ csv = "row=2-4" }`, `{ tsv = "cell=2,3" }` | consecutive records or one field in CSV or TSV | the table or coordinates are invalid, or the range does not exist |
| `"text:#:~:text=start,end"` | `{ text = "#:~:text=start,end" }` | one exact excerpt from a UTF-8 subject | the directive is invalid or there is no unique matching range |
| `"marker:intro"` | `{ marker = "intro" }` | the lines strictly between a line containing `span:intro` and a line containing `/span:intro` | either marker is missing or occurs twice; the markers enclose no line |

A heading is matched by its text as Markdown renders it, with surrounding whitespace ignored:
inline code counts by its content without the backticks, and escapes count as the characters
they stand for, so ``## What `update` Does`` is selected as `## What update Does`.
Leading `#`s followed by a space restrict the match to that level, and without them a heading of
any level matches. Headings inside code blocks are not headings. A marker name is matched as a
whole word, so `span:intro` does not match `span:intro-2`, and the comment syntax around a marker
does not matter. That is what lets markers be placed in any kind of text.

### Structured Data Pointers

The four pointer selectors (`json`, `jsonl`, `yaml`, `toml`) use
[RFC 6901](https://datatracker.ietf.org/doc/html/rfc6901) tokens, with `~0` for `~`, `~1` for
`/`, and zero-based array indices. The empty pointer addresses the root. The selector kind
supplies the parser, including for a cited file in a directory, a fixed revision, or a file
with an unconventional extension.

- JSON Lines counts nonblank records from zero. Each nonblank line must be one valid JSON value.
  A pointer to the root covers the stream and compares it as an array.
- YAML uses the YAML 1.2 core scalar types restricted to JSON-compatible data. A single
  document with unique string keys, 64-bit signed or unsigned integers, and finite
  double-precision floats is required. Anchors, aliases, and explicit tags fail.
  An implicit null has an empty source span.
- TOML uses table keys and array indices, including arrays of tables. Root, scalar, array,
  and inline table values can be selected. A table with an explicit header has a source
  range when its entries fit in that block. An array of tables can be selected when its
  blocks are contiguous, allowing comments and blank lines between them. Select a narrower
  value if the enclosing table is implicit or its declarations are split. The empty pointer
  covers the entire TOML document.

### XML and HTML

XML accepts [XPath 1.0](https://www.w3.org/TR/1999/REC-xpath-19991116/) with the document as
the context. The `xml` prefix and prefix declarations on the document element are available
in the expression. Use `local-name()` and `namespace-uri()` for default namespaces and
prefixes declared deeper in the source. Elements include their tags. Attribute, text, comment,
processing instruction, and document nodes also have source ranges. Namespace nodes and
computed scalar results cannot be cited as source spans. DTD entity expansion is disabled.

HTML uses the [CSS selector subset supported by the streaming HTML parser](https://docs.rs/lol_html/3.0.3/lol_html/struct.Selector.html),
including type, ID, class, attribute, child and descendant selectors and positional tests
such as `:nth-child()`. A non-void element needs explicit start and end tags. A void element
is the start tag. Selectors operate on the static document; selectors requiring unsupported
combinators, browser state, or an element implied by parsing cannot supply a source span.

### Delimited Records

CSV and TSV have separate selector kinds (`csv`, `tsv`) and use comma and tab delimiters
respectively. They use the one-based coordinates of
[RFC 7111](https://datatracker.ietf.org/doc/html/rfc7111): `row=N`, `row=FIRST-LAST`, or
`cell=ROW,COLUMN`. A leading `#` is optional. The first record counts even when it is a header.
Empty lines between records do not count. Fields can be quoted with double quotes and can
contain delimiters, line breaks, and doubled double quotes. Records must have equal width. The
last record terminator is outside a row selection. Columns across rows, cell rectangles, and
unions lack a single supported source range.

### Text Fragments

A text fragment uses the `text=START` or `text=START,END` syntax of a
[URL text directive](https://wicg.github.io/scroll-to-text-fragment/), optionally preceded by
`:~:` or `#:~:`. Terms are percent-decoded as UTF-8. Encode literal commas as `%2C`,
number signs as `%23`, and ampersands as `%26`. The selector searches the original UTF-8
source with case and whitespace significant. With two terms, the range includes both and
everything between them. Prefix and suffix context and browser-rendered text matching are
outside this syntax. A repeated excerpt or more than one possible pair of endpoints is
ambiguous.

## Validation

Every evidence file is validated in three layers, each asking a question the previous one
cannot.

```mermaid
flowchart LR
    text["evidence file"] --> schema{"schema<br/><i>well formed?</i>"}
    schema -- errors --> out["not part of the project"]
    schema -- ok --> file{"file rules<br/><i>meaningful on its own?</i>"}
    file -- errors --> out
    file -- ok --> project{"project rules<br/><i>fits the project?</i>"}
    project -- errors --> broken["part of the project,<br/>reported as broken"]
    project -- ok --> knowledge["part of the project"]
```

| Layer | Checks | Examples of codes |
|---|---|---|
| schema | TOML syntax; the published JSON Schema (`evid.schema.json`): required `"$schema"` and unknown keys, types, shorthand and object forms of selectors and references, line ranges, durations, snapshot IDs | `toml`, `schema` |
| file rules | rules within one file that a schema cannot express: supported `$schema` URL, valid IDs, `subject` not ending in `.evid`, single automated subject producer, `at` forbidden with `by`, `from` required for manual entries, named `from` only with `by`, queries only without `by`, unique entry keys and input names, known `by` commands, `reproduce.locate` required for `reproduce.run`, valid placeholders, a valid `[each]` and a template that renders a valid definition for any item | `version`, `id`, `subject`, `evidence`, `command`, `command-unused`, `duplicate`, `subject-writers`, `reproduce-locate`, `reproduce-placeholder`, `placeholder`, `reference`, `run`, `template` |
| project rules | rules involving other files and present content: unique IDs/aliases and subjects, known references, no self-input, acyclic command inputs, valid subject schemas, resolvable claims, programs on `PATH`, templates whose input yields valid items and definitions | `duplicate-id`, `duplicate-subject`, `unknown-ref`, `self-input`, `cycle`, `schema-file`, `schema-definition`, `subject-schema`, `claim-broken`, `program-not-found`, `missing-subject`, `input-not-ready`, `query-empty`, `template` |

The JSON Schemas in `schemas/` are generated from the types Core reads, so an editor that
validates against them and Evidence agree on what is well formed.

A file that fails the first two layers cannot be read as a definition at all. It is left out of
the project, and its ID is unknown to the files that cite it. A later layer is not reported until
the earlier one passes, since its findings about a misread file would be noise. A file that
passes both layers but does not fit the project is still part of the graph. Its problems are
reported where they occur, as a broken claim or piece of knowledge in [the state of knowledge](freshness.md), so
that one bad citation does not hide the rest of the definition. A cycle among inputs is the
exception that stops work: no order of generation exists, so `update` refuses to run.

Each problem is a **diagnostic** with a severity, a stable code, and a message, and, where they
can be determined, the file, the line, and a JSON Pointer to the offending value:

```text
error[placeholder] a.txt.evid:12 /commands/fetch/reproduce/locate/url: `{env.NAME}` is not allowed in a `locate` value: …
error[unknown-ref] c.md.evid: references unknown evidence `a`
warning[program-not-found] b.md.evid /commands/build: program `make-report` was not found on PATH
```

An **error** means the definition cannot be used as written. A **warning** draws attention to
something while the definition is still used, and it never causes a command to fail. A program
missing from `PATH` is a warning because it may exist only on the machine that runs updates. A
hand-written subject that does not exist yet is a warning (`missing-subject`) because it may
not have been written yet.

Moved-text matching retains an anchor up to 4,096 bytes when pinning a range. Larger
ranges still have a pin and its normal comparison semantics. Subject schema validation
reports at most 20 violations per validation. Diagnostic counts are bounded so large
invalid inputs can be reported without producing unbounded output.

## Configuration

### Layers and Precedence

Configuration is read in layers. Each layer overrides the keys of those before it, and tables
are merged key by key.

```mermaid
flowchart LR
    d["built-in defaults"] --> g["global<br/><i>$EVIDENCE_CONFIG_DIR/config.toml, or<br/>$XDG_CONFIG_HOME/evidence/config.toml, or<br/>~/.config/evidence/config.toml</i>"]
    g --> p["project<br/><i>.evidence/config.toml<br/>shared with the project</i>"]
    p --> l["local<br/><i>.evidence/config.local.toml<br/>never shared</i>"]
    l --> e["environment<br/><i>EVIDENCE_SECTION__KEY</i>"]
```

An environment variable is part of configuration only when its first segment names a section,
as in `EVIDENCE_EXECUTION__JOBS=8`, so variables such as `EVIDENCE_LOG` and `EVIDENCE_CONFIG_DIR`
are not mistaken for configuration. `evidence config list --show-origin` shows the layer every
effective value comes from.

### What Belongs in Configuration

Configuration decides how one participant works: where objects are kept, how much runs in
parallel, which peers exist, who is recorded as the author. It never decides what a piece of knowledge is. The
method, the inputs, the manual citations, the structural schema, and the visibility a subject
requires are written in the evidence file, where they are shared and recorded. A value that
varies by machine appears in a definition only as a placeholder resolved at run time.
Configuration therefore changes no method's identity and no run's result.

| Section | Keys | Concern |
|---|---|---|
| `[user]` | `name` | who is recorded as the author of pins and records |
| `[execution]` | `jobs`, `timeout` | pieces of knowledge run in parallel (default: the number of CPUs; `--jobs` overrides) and the default time limit of a command (default: none) |
| `[store]` | `path`, `encryption` | the object store directory (default `.evidence/objects`) and whether new snapshots are encrypted (default `true`) |
| `[discovery]` | `ignore` | additional gitignore-style patterns of paths that are not part of the project |
| `[remote.NAME]` | `url` | a peer: a path, a `tls://HOST[:PORT]` URL, or a loopback `tcp://` URL |
| `[branch.NAME]` | `remote` | the only peer whose records a branch adopts |
| `[extensions.NAME]` | supplied by the Extension | opaque values with standard layer precedence |
| `[gc]` | `auto` | whether updates also periodically verify and collect objects |

The paths the project ignores are the hidden paths, the patterns of every `.evidenceignore` file
(gitignore syntax), and `discovery.ignore`. Version control ignore files are not consulted.
Whether a file is committed is a property of one transport, and AGENTS.md makes transports
replaceable.

### Strict Validation

Each layer must conform to the configuration schema. An unknown key, wrong type, or invalid
duration stops commands that require effective configuration with exit status 2. `status`
reports the problem. `config path` locates the layers, and `config set` can repair a value when
its layer can be parsed as TOML:

```console
$ evidence update
error: configuration: unknown field: found `jobz`, expected ``jobs` or `timeout`` for key "default.execution.jobz" in .evidence/config.toml TOML file
```

Guessing is worse than stopping here. A mistyped `store.encryption` read as its default could
store content in plaintext that was meant to be encrypted, and a misread `store.path` would
direct every command to a different object store. `status` still runs, with built-in defaults, so that the problem
can be seen next to everything else. It reports the configuration error as a diagnostic.

### Writing Configuration

`evidence config set KEY VALUE` writes to the project layer, or to the local or global layer
with `--local` or `--global`. The value is read as TOML when it parses as TOML (`4`, `true`,
`["drafts/"]`) and as a string otherwise. The file keeps its formatting and comments. The result
is validated before anything is written, so `config set` never leaves an invalid layer behind.

Canonical TOML can omit empty Extension settings and the default `[gc]` section. Their absence
has the same semantics as the default values.

## The Rust Client

`evidence_client::Client` supplies its chosen directory to Core operations and registered
Extensions. `snapshot()` lists the discovered knowledge and template documents separately,
including templates with no members. `checked_statuses()` reports every subject, diagnostics,
and distributed findings together under one read guard. When recovery is pending, the count of
interrupted adoptions is positive and the subjects remain uninspected. `status()` filters out
healthy subjects. Separate reads can observe different project states.

`register` returns a typed handle. `register_named` adds a name for the same implementation
and also returns its handle. A handle identifies a registration on the issuing client, even
when another client uses the same directory and implementation type. `call` rejects a foreign
handle. `call_named` distinguishes an absent name from a registered name with different
request, response, or error types. Both operations report an implementation failure separately.
Names must be nonempty, unique within the client, and free of `/` and `\`.

Each call passes the directory explicitly and leaves the process working directory in place.
The Extension opens its own project when needed. See [Boundary of the Core](extensions.md#boundary-of-the-core)
for metadata and configuration.

See the [client README](../crates/evidence-client/README.md) for integration examples.

## The Command Line

### Commands

The built-in commands follow the division of AGENTS.md. Commands of the knowledge graph act on
definitions, versions, and judgments through the Core. Commands of the Ledger act on records and
their history, and are defined in [The Ledger](ledger.md).

| Command | Does |
|---|---|
| `init [PATH]` | creates `.evidence/`, making a directory a project; `--bare` creates a peer that holds records without a working copy |
| `update [TARGET…]` | brings the targets, or the whole project, up to date in dependency order ([Updating](updating.md)); `--force`, `--isolated`, `--offline`, `--branch`, `--dry-run`, `--jobs` |
| `update --pin TARGET…` | pins the targets instead of running anything: their manual evidence entries, or the present content of a subject without manual entries |
| `reproduce [TARGET…]` | re-executes recorded commands in an isolated scratch workspace against recorded inputs and verifies content identity ([Reproduction](reproduction.md)) |
| `status` | all knowledge whose state is not `ok` with its reasons, then the diagnostics, Ledger notices, entries that are marked unreliable or rest on one that is, and interrupted adoptions |
| `config list\|get\|set\|path` | the effective configuration, one value, a change to one layer, the files of the layers |
| `log ID` | the history of a piece of knowledge |
| `diff ID[@VERSION] [OTHER]` | the difference between two versions, or a version and the working copy |
| `revert ID[@VERSION]` | restores an earlier version by recording a new one |
| `branch`, `switch`, `merge`, `resolve` | lists, creates, and deletes branches, changes branch, integrates another branch, settles a conflict |
| `push [REMOTE]`, `clone REMOTE` | sends records to a peer; creates a working copy from one |
| `gc` | verifies the object store and removes objects nothing references |

Commands that only inspect, such as `status`, `reproduce`, and `update --dry-run`, write
nothing into `.evidence/`.

### Targets

A target names pieces of knowledge. It is tried first as a Ledger ID, explicit `id` alias, project-relative
subject path, or project-relative `.evid` path. Otherwise it is resolved as a path relative to
the working directory: the path of a subject or of an evidence file selects that knowledge, and a
directory selects all knowledge whose subject or evidence file lies beneath it. A template, named
by its evidence ID, alias, or document path, selects all knowledge it renders. A target that
selects nothing is an error. The whole target takes precedence even when a path contains `#`.
With `--pin`, `TARGET#ENTRY` selects a claim by its explicit `id` or derived key.
The key can itself contain `#`. A split must identify a claim on every selected subject.
If two splits are valid the request is ambiguous and fails without pinning.
The commands of the Ledger name knowledge by evidence ID only,
optionally with `@VERSION`. History is kept per identifier, and a path says only where a
subject is now.

### Global Options

| Option | Effect |
|---|---|
| `-C DIR` | run as if started in `DIR`: the project is found from there, and relative targets are read from there |
| `--json` | machine-readable output |
| `--color auto\|always\|never` | colors; `auto` uses them only on a terminal and never when `NO_COLOR` is set |
| `-v` | more logging, repeatable; `EVIDENCE_LOG` sets the filter directly |

The project is the nearest directory, starting from the working directory and moving upward,
that contains `.evidence/`. Outside a project every command except `init`, `clone`, and
`config` fails.

### Output

Results go to standard output, while logging, warnings, and errors go to standard error, so the
output of a command can be read by a program even when it logs. Human-readable output gives one
line per result, introduced by a fixed-width status word such as `stale` or `changed`, with its
reasons indented beneath. With `--json`, a command writes at most one JSON document, an envelope
holding the version of the output shapes and one payload under a key named after what it holds:

```json
{ "version": 1, "status": { "knowledge": [], "diagnostics": [], "pending_adoptions": 0, "distributed": [] } }
```

An empty update reports that no commands ran (or would run in a dry run). A separate `status`
inspection can still find claims awaiting review. Text status groups reasons by claim. The normal
diff includes changes in how a definition was derived, as does `diff --definition`.

A command that fails with `--json` writes `{"version": 1, "error": {"message": "…"}}` to
standard error. The envelope's version is the version of the output shapes, and it is
independent of the version of the evidence file format.

### Exit Status

| Status | Meaning | For example |
|---|---|---|
| 0 | the command did what it was asked | an update in which every run succeeded; `status`, whatever it found |
| 1 | the command ran, but part of what it was asked to do did not succeed | a run failed and the adopted version stayed in place; a pin was refused; a merge left conflicts; `reproduce` found a mismatch; `gc` found a corrupt object; `config get` of a key that is not set |
| 2 | the command could not do its work | invalid arguments; no project; invalid configuration; an unknown target; a cycle among inputs; the project locked by another command; an Extension that cannot be started |

`status` exits with 0 once it has completed its inspection, however many problems it reported.
Reporting problems is its purpose, so a stale claim is a successful answer and not a failure of
the command. A non-zero status is reserved for an inspection that could not take place. A check
that should fail when knowledge has fallen behind reads the JSON output, or uses an
[Extension](extensions.md) that is designed to fail.

## Extensions

A command name that is not built in names an Extension. For `evidence NAME ARGS…`, the CLI
registers and calls a process adapter through the client. The adapter runs `evidence-NAME` from
`PATH` with the remaining arguments passed on unchanged and in order. The CLI exits with that
program's exit status. A name containing `/` or `\`, or a program that cannot be started, exits
with 2.

```console
$ evidence -C p1 --json hello --json -C x "a b"
cwd=…/p1
arg=[--json]
arg=[-C]
arg=[x]
arg=[a b]
$ echo $?
3
```

Options before the name belong to `evidence`. The adapter applies `-C` as the Extension's
working directory and passes `--json`, `--color`, and verbosity as `EVIDENCE_JSON`,
`EVIDENCE_COLOR`, and `EVIDENCE_VERBOSE` when specified. Options after the name belong to the
Extension, including options also recognized by `evidence`. A built-in command always takes
precedence over an Extension of the same name.

So that tools such as shell completion can follow whatever is installed, the command describes
itself. `evidence --list-cmds` lists the built-in commands together with the executable
`evidence-*` programs on `PATH`, `--list-cmds=builtins` lists only the built-in ones, and
`evidence COMMAND… --completion-helper` lists the options of a command. Listing the subcommands
of a command works the same way: `evidence config --list-cmds` prints `get`, `list`, `path`, and
`set`.
