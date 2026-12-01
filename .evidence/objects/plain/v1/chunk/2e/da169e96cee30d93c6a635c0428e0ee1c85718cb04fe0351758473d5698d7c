# Interfaces

This chapter defines the surfaces through which the model of the earlier chapters is written
down and operated. A definition is written in an evidence file. How one participant runs evidence
is written in configuration. Rust programs use `evidence-client` to operate on a project. The
`evidence` command uses the same client and provides a terminal interface.

```mermaid
flowchart LR
    author(("person or agent"))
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

Evidence IDs contain at most 128 ASCII characters. JSON Pointer selection checks the
entire JSON document before extracting a range. It rejects duplicate object keys, invalid
number syntax, trailing content, and nesting deeper than 256 levels.

## The Evidence File

An evidence file is a TOML document holding the definition of exactly one pair. It is normally
named after its subject with `.evid` appended and sits beside it. It contains only what its
author declares. Adopted versions, pins, and runs are kept in `.evidence/`, and a file that
contains a `state` table is rejected. The file therefore never has to be rewritten to record
what happened, and every change to it is a change of the definition.

New definitions use version 2. An omitted distribution policy keeps a subject confidential
for the project key. An explicit plaintext request requires public dependencies. The optional
`[storage] grant` selects `project_key`, `high_entropy_inputs` or `local_only`. A definition can live under a mirrored path such
as `evidence/docs/page.md.evid` and name its subject as `../../docs/page.md`. Ledger records
resolve this relative to the definition and verify that the result stays inside the project.

The running example of [The Currency of Knowledge](freshness.md) is written in three such files.
The report is shown in full because it uses most of what a hand-written definition can say. Its
claim `total` also cites a requirement of a brief.

```toml
# summary.md.evid
version = 2                       # explicit distribution policy
id = "summary"                    # the evidence ID: other pairs cite this name
title = "Score summary"           # for people and Extensions; never makes the pair stale
description = "A short report on the scores."
tags = ["report"]
author = "human"                  # descriptive only

[[claims]]                        # a part of the subject and what it rests on
id = "total"
select = { heading = "## Total" } # the claimed part
evidence = [
  "total",                        # the whole of `total`, at its present version
  { ref = "brief", select = { heading = "## Report the total" }, extensions = { assess = { satisfies = "report-total" } } },
]
note = "The section states the generated total, as the brief asks."

[[claims]]
id = "alice"
select = { heading = "## Alice" }
evidence = [{ ref = "scores", select = { lines = 3 } }]
note = "Alice's score is the third line of the table."

[[primary]]                       # a part that rests on nothing else
select = { heading = "## About" }
note = "The introduction is the author's own."

[[extensions.assess.scope]]                         # what coverage counts
select = { lines = "1-3" }
exclude = true
note = "Front matter."
```

```toml
# total.txt.evid
version = 2
id = "total"

[[productions]]
name = "sum"
writes = ["subject"]
inputs = ["scores"]
stdout = true
run = ["awk", "-F,", "NR > 1 {{ s += $2 }} END {{ print s }}", "{input.scores}"]
timeout = "1m"

[verify]                          # every candidate version must pass before it is adopted
run = ["grep", "-Eq", "^[0-9]+$", "{output}"]
```

```toml
# brief.md.evid
version = 2
id = "brief"

[[primary]]
select = { whole = true }

[[extensions.assess.requirements]]
id = "report-total"
select = { heading = "## Report the total" }
```

### One Subject per File

The subject of an evidence file is its own path without `.evid`, unless `subject` names another
path, relative to the evidence file's directory or absolute. A subject outside the project is
allowed but draws a warning, because a copy of the project alone does not contain it. Three
uniqueness rules follow from the model, and each prevents a pair from having two answers to a
question that must have one:

| Rule | Question with a single answer |
|---|---|
| an evidence ID is used by one evidence file | which history a record belongs to, since history is held per identifier |
| a subject is described by one evidence file | what the definition of this knowledge is |
| at most one production writes the subject | what the present version of generated knowledge is: the version *its* method last produced |

A production that writes the subject may not read the subject's present version as an input,
since its result would then be an input to itself. It may read the version it last produced
through the `{subject}` placeholder.

### Keys by Concept

The keys of the top level and of each table are fixed. A key that is not listed is an error,
so a misspelt key cannot silently stop meaning anything.

| Concept | Key | Meaning |
|---|---|---|
| identity | `version` | format version must be `2` |
| | `id` | evidence ID: lowercase letters, digits, `.`, `_`, `-`, starting with a letter or digit |
| | `subject` | the subject's path, when it is not the sidecar's |
| | `format` | `json`, `jsonl`, `yaml`, `toml`, `xml`, `html`, `csv`, `tsv`, `markdown`, `text`, `directory`, or `binary`; inferred from the path when omitted |
| description | `title`, `description`, `tags`, `author` | text for people and Extensions; part of the definition, so a change is recorded, but never a reason for staleness |
| generation | `[[productions]]` | methods that write the subject, claims, or both |
| | `[verify]` | a command every candidate version of the subject must pass |
| | `[schema]` | `json_schema` names a JSON Schema file or contains an inline schema. `column_types` optionally decodes CSV and TSV columns. |
| judgment | `[[claims]]` | claimed parts and their citations |
| | `[[primary]]` | parts that rest on nothing else: `select`, `note` |
| lists | `[members]` | the subject is a list whose entries are pairs of their own |
| storage | `[storage]` | `encryption`: `true` or `false` for new snapshots of the subject; version 2 defaults to project-key confidentiality when omitted ([The Ledger](ledger.md)) |
| extensions | `extensions.NAME` | Opaque metadata, including metadata on a claim or a detailed reference. The Extension named by `NAME` defines its shape. |

The same envelope is used in configuration. See the [Core boundary](extensions.md#boundary-of-the-core)
and [Verification](verification.md) for the ownership and interpretation of these values.

### Productions

A production is a method, and its keys say everything that determines what a run yields, along
with when it runs.

| Key | Meaning |
|---|---|
| `name` | unique within the file; records are kept per name |
| `writes` | `["subject"]`, `["claims"]`, or both |
| `namespace` | required exactly when `writes` contains `claims` |
| `run` | the program and its arguments; no shell is involved |
| `inputs` | citations of the pairs the method reads; `as` renames one for its placeholder |
| `stdout` | standard output becomes the main output: `{output}` if the production writes the subject, else `{claims}` |
| `marker_input` | name or alias of the input file to annotate with command-produced markers |
| `stdin`, `env`, `cwd` | standard input file, extra environment, working directory; paths relative to the evidence file |
| `timeout` | the run is killed after this long; defaults to `execution.timeout` |
| `interval` | the production is due again after this long, even if nothing changed |
| `locator` | where acquired content came from: fixed text, or a command whose trimmed output is the value; recorded after each successful run |
| `acquisition` | whether the production fetches external data; defaults to false |
| `reconstruct` | a command that fetches a published version again from its recorded locator values |

`interval` and `timeout` say when a method runs and for how long, not what it yields, so they
are not part of the method, and changing them makes nothing stale. `[verify]` takes the
command keys `run`, `stdin`, `env`, `cwd`, and `timeout`. `stdout` and `locator` are not allowed
in it, because a check reads the candidate and produces nothing. `[verify]` is
meaningless where no production writes the subject and is reported as unused there.

### Subject Schemas

A pair can declare `[schema]` whether its subject is produced or editable. The value of
`json_schema` is a relative file path, an inline JSON Schema object, or a Boolean schema.
An inline object uses TOML tables and values. A schema can use local file references and
fragment references. Relative references start at the schema file or, for an inline schema,
at the evidence file.

Core applies the schema to the whole value for JSON, TOML and JSON-compatible YAML, and to
each nonblank record for JSON Lines. CSV and TSV are represented as an object with
`columns` (ordered header names) and `rows` (an ordered array of objects keyed by
column name). Header names must be unique and nonempty, and each row must match the
header's width. Cells are strings unless `[schema.column_types]` declares a column as
`integer`, `number`, or `boolean`. The typed value must be a JSON scalar of the
declared type. Markdown is represented as an array of rendered headings in document
order, with a heading's level expressed as its ATX prefix.

The schema is a condition on the subject declared in its evidence definition. Inline
schemas travel with that definition. Checked productions fingerprint the schema, any
referenced local schema bytes, and the projection used. Claims and their citations still
identify the evidence for what the subject states.

See [Conditions for Adoption](updating.md#conditions-for-adoption) for when Core applies
the checks.

### Acquisitions

Version 2 uses the explicit `acquisition = true` production field. An inputless production
without this field can generate and share a normal subject.

An acquisition records where its content came from, so that anyone can fetch it again:

```toml
# rates.json.evid
version = 2
id = "rates"

[[productions]]
name = "fetch"
acquisition = true
writes = ["subject"]
run = ["curl", "-sSfo", "{output}", "-H", "Authorization: Bearer {env.RATES_TOKEN}", "https://example.org/rates.json"]
interval = "6h"
locator = { url = "https://example.org/rates.json", fetched_by = ["curl", "--version"] }
reconstruct = ["curl", "-sSfo", "{output}", "{locator.url}"]
```

A reconstruction command is valid only for an acquisition that has locator values, because the
locator values are its only input.

### Placeholders

A method is written once and run many times, on many systems, against versions that differ from
run to run. Placeholders are the only interface between the two. The definition names what it
needs, and each run supplies the concrete value. The definition therefore never contains a path
of one particular machine, and a method has the same identity wherever it is written down. A
command also cannot read an input from where it happens to lie in the working copy. It receives
a copy of exactly the version the run captured and records. Writing to the copy changes neither
the knowledge nor anything else the run does not own.

| Placeholder | Value in a run |
|---|---|
| `{output}` | the path the command writes the new subject to; in `[verify]`, the candidate |
| `{claims}` | the path the command writes its claims to |
| `{subject}` | a copy of the subject's present version |
| `{input.NAME}` | a copy of input `NAME` at the captured version |
| `{input.NAME.snapshot}` | the snapshot ID of that version |
| `{root}`, `{dir}`, `{id}` | the project root, the evidence file's directory, the evidence ID |
| `{cache}` | a directory that persists between runs of this pair |
| `{context}` | a JSON file describing the run and the versions used |
| `{env.NAME}` | the environment variable `NAME`; a run fails if it is unset |
| `{locator.KEY}` | in `reconstruct` only: the recorded locator value `KEY` |
| `{{`, `}}` | a literal brace |

The context contains `version` (currently 1), `id`, `run`, `production`, `writes`,
`content` (editable or produced), `subject`, `evidence_file`, `output`, `claims`, and
`inputs`. It includes `namespace`, `title`, and `subject_snapshot` when available.
`inputs` includes each input's name, materialized path, evidence ID, snapshot ID, whether
it is fixed, its declared reference, and the captured version's storage class. The storage
class is null if Core could not determine it.
`previous` holds the prior snapshot, locator, and generated claims when available.
A program name with a relative path resolves from `cwd`. A bare name resolves using `PATH`.

Placeholders are expanded in `run`, `env`, `cwd`, `stdin`, and `locator`. A placeholder that is
unknown, malformed, or unavailable where it is used is an error: `{output}` in a production that
does not write the subject, `{claims}` in one that writes no claims or in `[verify]`, an input
name the production does not declare. A production that reads `{subject}` depends on its own
previous result, so its result cannot be produced again from its inputs alone. `{cache}` is for
work that only makes a run faster, such as an incremental clone. What a run yields must not
depend on the cache, because nothing in it is recorded.

`{env.NAME}` is allowed in commands and rejected in a fixed locator value. A command's
arguments are expanded at run time and are not recorded, but a locator value is recorded after
the run and published with the structure of the pair. Environment variables often hold
credentials, and AGENTS.md requires that content not leak through the records derived from it.
The token in the example above stays on the machine that runs the method.

### Namespaces of Generated Claims

A production that writes claims writes the complete set of claims of its **namespace**: every
run replaces that set. A namespace is a dot-separated name, and the production owns every claim
ID that begins with the namespace followed by a dot. The claims document is JSON of the form
`{"claims": [...]}`, whose entries have the shape of `[[claims]]`. A run is adopted only when
every claim it returns lies inside the namespace, is unique, and cites only the subject, an
input of the production, or a fixed revision. A generated claim is pinned by the run that
produced it, against what that run read, so it may cite nothing the run did not read.

Three rules keep ownership unambiguous. Namespaces in one file may not overlap. A hand-written
claim may not use an ID inside a namespace, so a run never replaces a claim a person wrote. A
namespace may not be removed while claims generated in it remain, since they would have no
owner to replace them.

### Claims and Citations

| Key | Meaning |
|---|---|
| `id` | unique within the file: letters, digits, `.`, `_`, `-`, starting with a letter or digit |
| `select` | the claimed part |
| `evidence` | at least one citation |
| `note` | why the citations support the claim; part of the claim's definition |
| `broad` | why a broad claimed or cited part is broad on purpose; the part is still reported |

A part that needs no citation is declared in `[[primary]]`, never as a claim without evidence.
A citation is written either as a bare evidence ID, meaning the whole subject at its present
version, or as a table:

| Key | Meaning | Allowed in |
|---|---|---|
| `ref` | the evidence ID | claims and inputs |
| `select` | narrows the citation to a part | claims and inputs |
| `path` | a file inside a directory subject | claims and inputs |
| `revision` | a snapshot ID `sha256:…`; fixes the citation to that content | claims and inputs |
| `as` | the name the input is known by in placeholders | inputs only |
| `extensions` | Opaque metadata keyed by Extension name | claims and inputs |

A citation of an unknown evidence ID is an error, unless it is fixed to a revision. A fixed
revision names content, not a pair, and stays meaningful after the pair is gone.

### Members

A pair whose subject is a JSON array or JSON Lines can declare that each entry is a member pair:

```toml
# players.json.evid
version = 2
id = "players"

[members]
key = "/id"                         # JSON Pointer to each entry's stable key
id = "player-{member.id}"
subject = "players/{member.id}.md"  # relative to this file's directory
on_removed = "keep"                 # or "delete"

[members.template]                  # the definition every member starts from
title = "{member.name}"

[[members.template.productions]]
name = "page"
writes = ["subject"]
inputs = ["players"]
stdout = true
run = ["printf", "# %s\n", "{member.name}"]
```

Members are matched to entries by their key, so a member keeps its history when the entry's
other fields change. `id` and `subject` must each use a `{member.FIELD}` placeholder, which takes
a top-level text, number, or boolean field of the entry, or every member would be the same pair.
`{member.FIELD}` is replaced when a member's definition is composed and is valid nowhere else.
List entries are data, possibly fetched from outside, so what they contribute is never
interpreted as structure. Inserted into a command, a value's braces stay literal and cannot form
placeholders. Inserted into a subject path, a value may not contain an empty, `.`, or `..`
segment or a backslash, so it cannot place a member outside its directory. A member's own
evidence file holds `version`, `member_of`, and `member`. It may override any part of the
template except `id`, `subject`, and `members`. `on_removed` decides whether a member whose entry
disappears is kept and reported, or deleted. A member that other knowledge depends on is kept
and reported even when deletion is requested. A member key can be a nonempty string
or a number. A repeated key keeps the first entry and produces a warning. The template
reserves `member_of` and `member`, and a member subject must be outside `.evidence/`.

### Durations

`interval`, `timeout`, and `execution.timeout` are durations written as numbers with fixed
units: `30m`, `6h`, `1d`, `2weeks`, `1h 30m`. A day counts as 24 hours and a week as 7 days.
Months and years are rejected because they have no fixed length, so a schedule written with
them would not mean the same span everywhere. Zero and negative durations are rejected.

## Selectors

A selector is written as a table with exactly one key. Resolving it against a version yields
exactly one part or fails, and it fails whenever more than one part could be meant.

| Selector | Selects | Fails when |
|---|---|---|
| `{ whole = true }` | the whole document | never, for a text document |
| `{ lines = 12 }`, `{ lines = "40-58" }` | a 1-based, inclusive range of lines | the range reaches past the end; a zero or reversed range is invalid as written |
| `{ heading = "## Impact" }` | a Markdown section: the heading line up to the next heading of the same or a higher level | no heading has this text; more than one has |
| `{ json_pointer = "/findings/3" }` | the JSON value at an RFC 6901 pointer, with its source text | the document is not JSON; the pointer is malformed or names nothing |
| `{ jsonl_pointer = "/3/severity" }` | a value in a JSON Lines stream treated as an array | the stream or pointer is invalid, or the pointer names nothing |
| `{ yaml_pointer = "/findings/3" }` | a value in a JSON-compatible YAML document | the document or pointer is invalid, or the pointer names nothing |
| `{ toml_pointer = "/server/port" }` | a value or table in a TOML document | the document or pointer is invalid, or the value lacks a contiguous source range |
| `{ xpath = "//item[@id='3']" }` | one XML node selected by XPath 1.0 | the document or expression is invalid, the result is not a unique node, or the node lacks source text |
| `{ css = "main > #summary" }` | one HTML element selected by CSS | the selector is unsupported, the match is absent or ambiguous, or the element lacks explicit source bounds |
| `{ csv = "row=2-4" }`, `{ tsv = "cell=2,3" }` | consecutive records or one field in CSV or TSV | the table or coordinates are invalid, or the requested range does not exist |
| `{ text_fragment = "#:~:text=start,end" }` | one exact excerpt from a UTF-8 subject | the directive is invalid or there is no unique matching range |
| `{ marker = "intro" }` | the lines strictly between a line containing `span:intro` and a line containing `/span:intro` | either marker is missing or occurs twice; the markers enclose no line |
| `{ command_marker = "Parser::parse" }` | the named byte range in a document produced with `marker_input` | the index is missing or invalid, or it has no such name |

A heading is matched by its text as Markdown renders it, with surrounding whitespace ignored:
inline code counts by its content without the backticks, and escapes count as the characters
they stand for, so ``## What `update` Does`` is selected as `## What update Does`.
Leading `#`s followed by a space restrict the match to that level, and without them a heading of
any level matches. Headings inside code blocks are not headings. A marker name is matched as a
whole word, so `span:intro` does not match `span:intro-2`, and the comment syntax around a marker
does not matter. That is what lets markers be placed in any kind of text.

### Structured Data Pointers

The four pointer selectors use [RFC 6901](https://datatracker.ietf.org/doc/html/rfc6901)
tokens, with `~0` for `~`, `~1` for `/`, and zero-based array indices. The empty pointer
addresses the root. The selector key supplies the parser, including for a cited file in
a directory, a fixed revision, or a file with an unconventional extension.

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

CSV and TSV have separate selector keys and use comma and tab delimiters respectively. They
use the one-based coordinates of [RFC 7111](https://datatracker.ietf.org/doc/html/rfc7111):
`row=N`, `row=FIRST-LAST`, or `cell=ROW,COLUMN`. A leading `#` is optional. The first
record counts even when it is a header. Empty lines between records do not count. Fields
can be quoted with double quotes and can contain delimiters, line breaks, and doubled double
quotes. Records must have equal width. The last record terminator is outside a row selection.
Columns across rows, cell rectangles, and unions lack a single supported source range.

### Text Fragments

A text fragment uses the `text=START` or `text=START,END` syntax of a
[URL text directive](https://wicg.github.io/scroll-to-text-fragment/), optionally preceded by
`:~:` or `#:~:`. Terms are percent-decoded as UTF-8. Encode literal commas as `%2C`,
number signs as `%23`, and ampersands as `%26`. The selector searches the original UTF-8
source with case and whitespace significant. With two terms, the range includes both and
everything between them. Prefix and suffix context and browser-rendered text matching are
outside this syntax. A repeated excerpt or more than one possible pair of endpoints is
ambiguous.

### Command Markers

A subject-writing derivation can set `marker_input` to the name or alias of a UTF-8 input
file. It can name a file inside a directory input via that reference's `path`. The reference
must address the entire file. The command receives the captured file through the usual
`{input.NAME}` placeholder and writes a JSON list of ranges to `{output}` (or to standard
output with `stdout = true`).

```json
[["Parser::parse", 43, 87], ["Parser::parse_body", 65, 87]]
```

Each entry is `[name, start, end]`. Offsets count UTF-8 bytes from zero, with an inclusive
start and an exclusive end. Names must be unique, contain non-whitespace, and contain no
control characters. Ranges must be nonempty and start and end at UTF-8 character
boundaries within the input. Ranges may overlap and an empty list is valid.

The adopted text consists of the exact input bytes, an LF, and an index line starting
with `# evidence-command-markers-v1 ` and ending in LF. The JSON on that line is compact
and sorted by marker name. Byte offsets and line numbers in the ranges are those of the
original input. A `command_marker` selector reads the index from the version it is resolving.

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
    project -- ok --> pair["part of the project"]
```

| Layer | Checks | Examples of codes |
|---|---|---|
| schema | TOML syntax; the published JSON Schema: required and unknown keys, types, the form of IDs, line ranges, durations, snapshot IDs | `toml`, `schema` |
| file rules | rules within one file that a schema cannot express: unique names, one subject writer, namespaces, placeholders, where `as` may appear, `[members]` templates | `duplicate`, `subject-writers`, `namespace`, `placeholder`, `reference`, `members` |
| project rules | rules involving other files and present content: unique IDs and subjects, known citations, inputs without cycles, resolvable claims, programs and schema files that exist | `duplicate-id`, `unknown-ref`, `cycle`, `claim-broken`, `program-not-found` |

The JSON Schemas in `schemas/` are generated from the types the Core reads, so an editor that
validates against them and evidence agree on what is well formed.

A file that fails the first two layers cannot be read as a definition at all. It is left out of
the project, and its ID is unknown to the files that cite it. A later layer is not reported until
the earlier one passes, since its findings about a misread file would be noise. A file that
passes both layers but does not fit the project is still part of the graph. Its problems are
reported where they occur, as a broken claim or pair in [the state of a pair](freshness.md), so
that one bad citation does not hide the rest of the definition. A cycle among inputs is the
exception that stops work: no order of generation exists, so `update` refuses to run.

Each problem is a **diagnostic** with a severity, a stable code, and a message, and, where they
can be determined, the file, the line, and a JSON Pointer to the offending value:

```text
error[placeholder] a.txt.evid:8 /productions/0/locator/url: `{env.NAME}` is not allowed in a locator value: …
error[unknown-ref] c.md.evid: references unknown evidence `a`
warning[program-not-found] b.md.evid /productions/0: program `make-claims` was not found on PATH
```

An **error** means the definition cannot be used as written. A **warning** draws attention to
something while the definition is still used, and it never causes a command to fail. A program
missing from `PATH` is a warning because it may exist only on the machine that runs updates. A
hand-written subject that does not exist yet is a warning because it may not have been written
yet.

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
parallel, which peers exist, who is recorded as the author. It never decides what a pair is. The
method, the inputs, the claims, and the confidentiality a subject requires are written in the
evidence file, where they are shared and recorded. A value that varies by machine appears in a
definition only as a placeholder resolved at run time. Configuration therefore changes no
method's identity and no run's result.

| Section | Keys | Concern |
|---|---|---|
| `[user]` | `name` | who is recorded as the author of pins and records |
| `[execution]` | `jobs`, `timeout` | parallel pairs (default: the number of CPUs; `--jobs` overrides) and the default time limit of a command (default: none) |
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

`evidence_client::Client` takes a directory from which the Core discovers the nearest project.
`project()` opens a Core `Project`, which exposes typed operations for reading and changing
evidence. The client uses the same directory for initialization, cloning, status, and graph
inspection. Status returns structured findings. Graph inspection returns nodes and edges, an
optional GQL result table, and any compiler warnings. Graph properties describe the Core
model. Extensions read their annotations from the portable definition, as described in
[Boundary of the Core](extensions.md#boundary-of-the-core).

The client registers implementations of Core's `Extension` trait by name. Each implementation
declares its request, response, and error types. A call selects the registration by name and
checks the implementation type before passing the typed request and the client's directory to it.
Registrations belong to one client instance. An empty name or a name containing `/` or `\` is
invalid. Reusing a registered name returns an error and keeps the original implementation.
Calls distinguish a missing registration, a type mismatch, and an error from the implementation.
The client passes the directory explicitly and leaves the application's working directory in place.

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
| `update --pin TARGET…` | pins the targets instead of running anything: their claims, or the present content of a subject without claims |
| `status` | every pair whose state is not `ok` with its reasons, then the diagnostics, Ledger notices, and interrupted adoptions |
| `graph [QUERY]` | the knowledge graph as Graphviz DOT, or the result of a read-only GQL query over it |
| `config list\|get\|set\|path` | the effective configuration, one value, a change to one layer, the files of the layers |
| `log ID` | the history of a pair |
| `diff ID[@VERSION] [OTHER]` | the difference between two versions, or a version and the working copy |
| `revert ID[@VERSION]` | restores an earlier version by recording a new one |
| `branch`, `switch`, `merge`, `resolve` | lists, creates, and deletes branches, changes branch, integrates another branch, settles a conflict |
| `push [REMOTE]`, `clone REMOTE` | sends records to a peer; creates a working copy from one |
| `gc` | verifies the object store and removes objects nothing references |

Commands that only inspect, such as `status`, `graph`, and `update --dry-run`, write nothing,
not even into `.evidence/`.

### Targets

A target names pairs. It is tried first as an evidence ID. Otherwise it is a path relative to
the working directory: the path of a subject or of an evidence file selects that pair, and a
directory selects every pair whose subject or evidence file lies beneath it. A target that
selects nothing is an error. With `--pin`, `ID#CLAIM` selects one claim. The commands of the
Ledger name pairs by evidence ID only, optionally with `@VERSION`. History is kept per
identifier, and a path says only where a subject is now.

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
{ "version": 1, "status": { "pairs": [], "diagnostics": [], "pending_adoptions": 0, "distributed": [] } }
```

A command that fails with `--json` writes `{"version": 1, "error": {"message": "…"}}` to
standard error. The envelope's version is the version of the output shapes, and it is
independent of the version of the evidence file format.

### Exit Status

| Status | Meaning | For example |
|---|---|---|
| 0 | the command did what it was asked | an update in which every run succeeded; `status`, whatever it found |
| 1 | the command ran, but part of what it was asked to do did not succeed | a run failed and the adopted version stayed in place; a pin was refused; a merge left conflicts; `gc` found a corrupt object; `config get` of a key that is not set |
| 2 | the command could not do its work | invalid arguments; no project; invalid configuration; an unknown target; a cycle among inputs; the project locked by another command; an Extension that cannot be started |

`status` exits with 0 once it has completed its inspection, however many problems it reported.
Reporting problems is its purpose, so a stale claim is a successful answer and not a failure of
the command. A non-zero status is reserved for an inspection that could not take place. A check
that should fail when knowledge has fallen behind reads the JSON output, or uses the coverage
checks of [Verification](verification.md), which are designed to fail.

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
