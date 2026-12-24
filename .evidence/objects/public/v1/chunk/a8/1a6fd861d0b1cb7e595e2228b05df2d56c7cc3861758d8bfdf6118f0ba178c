# The Model

This chapter defines the concepts the rest of the specification is written in. They are
introduced in the order in which they build on each other: what a piece of knowledge is and how
it is identified, the two ways knowledge comes into being, how parts of knowledge are addressed,
how one piece of knowledge rests on another, and the graph this produces. The running example of
[The Currency of Knowledge](freshness.md) is used here as well: a hand-written table `scores`, a
total `total` generated from it, and a hand-written report `summary` that cites both.

```mermaid
classDiagram
    direction LR
    class Project
    class Knowledge {
        Ledger ID
        alias ID?
    }
    class Template {
        Ledger ID
        alias ID?
        each
    }
    class Subject {
        format
        schema?
    }
    class Definition {
        $schema
        visibility?
        meta
    }
    class Version {
        snapshot ID
    }
    class EvidenceEntry {
        id?
        at?
        by?
        note?
        unreliable?
    }
    class Command {
        run
        verify?
        reproduce?
        refresh?
    }
    class Reference {
        target
        path?
        revision?
        at?
    }
    Project "1" o-- "*" Knowledge
    Project "1" o-- "*" Template
    Knowledge "1" -- "1" Subject
    Knowledge "1" -- "1" Definition
    EvidenceFile --> Definition : declares
    Template --> Definition : renders one per item
    Template --> Knowledge : reads items from
    Subject "1" -- "*" Version : has had
    Definition "1" *-- "*" EvidenceEntry : evidence
    Definition "1" *-- "*" Command : commands
    EvidenceEntry "1" *-- "*" Reference : from
    EvidenceEntry "0..1" --> "0..1" Command : by
    Reference "*" --> "1" Knowledge : resolves to
```

## Pieces of Knowledge

A **subject** is a piece of knowledge as it exists in the project: a file, or a directory
treated as one unit. Evidence interprets a subject only as far as needed to address parts of it
and to validate an optional structural schema, and for those purposes every subject has a
**format**:

| Format | Parts can be addressed by |
|---|---|
| Markdown | headings and general text selectors |
| JSON, JSON Lines, YAML, TOML | RFC 6901 pointers and general text selectors |
| XML | XPath and general text selectors |
| HTML | CSS and general text selectors |
| CSV, TSV | row and cell coordinates and general text selectors |
| plain text | general text selectors |
| directory | the files inside it, and their parts |
| binary | the whole subject only |

The format is inferred from the subject's path unless it is stated. Every UTF-8 file can
also be addressed by a line range, a marker, or an exact text fragment, and any subject can
be addressed as a whole by omitting a selector. A subject may also declare a **schema**
contract (a JSON Schema file path, an inline JSON Schema object, or a boolean schema) when its
format is JSON, JSON Lines, TOML, YAML, CSV, TSV, or Markdown.

A piece of **knowledge** is a subject together with its **definition**, under one Ledger
ID. A definition declares the subject, its evidence entries, and any commands. Knowledge is
what the graph connects, what is updated and pinned, and what has a history.

A definition has one of two sources:

- An **evidence file** is a definition written by hand. It is the portable TOML representation,
  declares `"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"`, and
  normally sits next to its subject with `.evid` appended to the subject's name.
- A **template** renders definitions mechanically. When a definition is fully determined by
  data, writing one evidence file per item adds nothing, so a template is written once instead.

A template is an evidence document with an `[each]` table. `each.from` references the knowledge
whose version supplies the **items**, and `each.key` (a JSON Pointer) or `each.by` (an item
reader supplied by the application) gives each item a stable **key**. The rest of the document
is the definition of every item, with `${/pointer}` placeholders replaced by the item's values.
A template is not knowledge: it has no subject, and nothing cites it. It has a Ledger ID and a
history of its own definitions, which `each.id` may alias.

A definition rendered by a template is generated knowledge whose content is a definition. Its
**derivation** is its evidence: the template and its revision, the input and the exact snapshot
the items were read from, its storage class, and the key. The derivation explains why the
knowledge has its definition. Its own evidence entries explain the content of its subject. The
rendered definition is recorded in the Ledger and never written to the worktree. Paths in it are
relative to the template's directory.

The Ledger ID of rendered knowledge is derived from the template's Ledger ID and the key, so
reordering items, renaming the subject path, editing the template, or changing other items keeps
it. A new version of the definition is recorded only when the rendered definition itself changes.
A key that disappears retires its knowledge and leaves the subject on disk. Reintroducing the key
continues the same history. Removing the template retires all of its knowledge. An evaluation
that fails, because the input is invalid, keys repeat, or a rendered definition is invalid,
changes nothing. A template reads the input's last adopted version when the input is generated,
and its captured worktree version when it is editable. Rendered knowledge is confidential when
its input is, and local when its input is local. A template may read knowledge that another
template rendered. The declaration is described in the
[evidence file reference](../docs/reference/guides/evid-format.md#templates-each).

Every piece of knowledge and every template has a **Ledger ID** under which its history is kept.
When an evidence file omits `id`, the Ledger issues a fresh opaque identifier (`ev_` followed by
32 lowercase hexadecimal characters) upon first adoption. An author may optionally declare an
explicit `id` as a human-readable alias that is unique within the project. Other knowledge
references a target using relative paths (`./` or `../` from the declaring evidence file's
directory), a Ledger ID, an explicit `id` alias, or a project-relative subject or `.evid` path.
Move tracking preserves a Ledger ID when an evidence file is moved, matching active Ledger heads
by exact `.evid` path, explicit `id`, or definition digest against disappeared heads.

An evidence file contains only the **definition**, which is what its author declares, plus an
optional `[meta]` table that is opaque to Evidence Core. What is learned while working with the
knowledge, such as the versions that were adopted, the judgments that were pinned, and the runs
that failed, is recorded separately, in the project's `.evidence/` directory. A definition can
therefore be edited by hand at any time without corrupting what has been recorded, and a change
to it is itself recorded as a new version.

A **project** is a directory that contains `.evidence/`. Its knowledge comes from the evidence
files and templates discovered below it. File discovery skips hidden and ignored paths and the
contents of directory subjects.

## Versions and Identity

Every state of a subject that has been recorded is a **version**, and its content is a
**snapshot**. A snapshot's identity is its kind (file or directory) and its content digest.
The digest of a file is computed from its bytes, and the digest of a directory from the names,
kinds, and IDs of its entries. A file containing the encoding of a directory has the same
digest as that directory. Their kinds distinguish them. Neither component of this identity
depends on how or where the content is stored.

Because identity is derived from content, naming a version names exactly one content. A version
can be compared with another by its ID, and content received from anywhere can be checked
against the ID it was named by. How identities are computed and kept is defined in
[The Ledger](ledger.md).

## Two Kinds of Knowledge

Knowledge comes into a project in two ways, and the model distinguishes them because their
evidence differs.

| | Written by hand (*editable*) | Generated (*produced*) |
|---|---|---|
| How the content is updated | manually | by a command declared in the evidence file |
| Its evidence | manual evidence entries citing grounds (`from`) | an automated evidence entry (`by`, `from`) and the exact inputs a run read |
| Its present version | the content as it stands | the version the last successful run adopted |
| How a judgment is recorded | by explicitly pinning the evidence entries | the run is the judgment |
| In the example | `scores`, `summary` | `total` |

Both kinds of evidence are written in the unified `[evidence]` (single entry) or `[[evidence]]`
(multiple entries) section of the evidence file.

**Generated** knowledge is declared by an automated evidence entry that sets `by = "<name>"`,
pointing to a command lifecycle in `[commands.<name>]`. The command defines how the subject is
produced or acquired (`run` and its execution settings), an optional procedural check
(`[commands.<name>.verify]`), an optional external reproduction lifecycle
(`[commands.<name>.reproduce]`), and an optional refresh schedule (`[commands.<name>.refresh]`).
The entry's `from` field declares the knowledge the command reads as **inputs**. One execution of a
command is a **run**, and a successful run whose result passes schema and verification checks
**adopts** that result as the new version of the subject. At most one automated entry may
produce a given subject, and an automated entry always produces the whole subject (it cannot set
`at`). Knowledge is generated (*produced*) when an evidence entry declares `by`, and written by
hand (*editable*) otherwise.

A command that brings data in from outside the project declares `[commands.<name>.reproduce]`.
Its result cannot be computed again from project inputs alone, only fetched again, so its
evidence records where the data came from in `reproduce.locate` **locator** values and may
provide `reproduce.run` to reacquire a previously recorded version from those locators. A
command can also declare `[commands.<name>.refresh]` with an `interval` after which it is due
to run again even if nothing it reads has changed, which is how acquired knowledge is kept fresh.

## Parts of Knowledge

A citation of a whole document says little: it does not say which statement rests on what, and
it is affected by every change anywhere in the document. Evidence therefore addresses parts of
subjects. A **selector** names a part of a document; omitting a selector addresses the whole
subject. Structure can identify a value, node, element, or field in the source. Text can be
addressed by its line range, exact text excerpt, Markdown heading, or by the lines between a
pair of **markers**, comments containing `span:NAME` and `/span:NAME`:

```rust
// span:sum-scores
fn total(scores: &[u32]) -> u32 {
    scores.iter().sum()
}
// /span:sum-scores
```

Markers can be placed in any text, including source code, so code can be cited by what it does
rather than by where it happens to be in its file.

Resolving a selector against a particular version yields exactly one range, or fails. A selector
that matches nothing fails, and so does one that could mean more than one range, such as a
heading that occurs twice. A selector never guesses. How a selector behaves when the document is
edited depends on its kind. A row coordinate, line number, or pointer array index stays at
its position. A heading, text fragment, or query follows whatever uniquely matches it.

A selector narrows the part that a manual citation or command input depends on.
The selected range comes from the exact snapshot that supplied the text. The Ledger
ID and snapshot ID still identify the source, including when the producing command
receives the complete captured input. A fixed citation resolves in its named snapshot.
A current citation resolves in the current version. The selector and the identity of
its selected content record the narrower dependency. A narrow citation or input
inherits confidentiality from the referenced knowledge under the ordinary graph policy.

[The Currency of Knowledge](freshness.md) defines what counts as the content of a part,
and [Interfaces](interfaces.md) defines how selectors are written.

## Claims and Citations

A manual evidence entry (a **claim**) states that a part of a subject (selected by `at`, or the
whole subject when `at` is omitted) rests on parts of other knowledge given in `from`
(**citations** or **references**). Each reference names the target knowledge (by relative path, Ledger
ID, explicit `id` alias, or project-relative path), and may narrow it to a part with a selector
(`#<selector>` or `at`), to one file of a directory subject (`:<path>` or `path`), or both. An
entry can also carry an optional `id` and a `note`, which records why its author believes the
citations support it.

A reference normally follows the knowledge it names: it means whatever the present version of
that knowledge is. A reference can instead be **fixed** to a revision, a snapshot named by its
ID (`@sha256:...` or `revision`), and then it means that content permanently. Resolving a
digest alone requires a unique kind in the applicable store. If both kinds are available,
resolution fails. The current target cannot disambiguate the historical version.

```toml
# summary.md.evid
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"

[[evidence]]
id = "alice"
at = "heading:## Alice"
from = "./scores.csv#lines:3"
note = "Alice's score is the third line of the table."
```

Knowledge can also rest on a **space** of other knowledge: everything that cites a requirement,
or every decision about one topic. What belongs to a space is not known when the entry is
written, so the entry names it with a **query** over the knowledge graph. The query is the
evidence, and what it selects is found each time it is asked. This is how an entry notices
knowledge that did not exist when it was judged.

```toml
[[evidence]]
id = "auth"
at = "heading:## Authentication"
from = [
  "./requirements.md",
  { query = "MATCH (c:Claim)-[:CITES]->(:Evidence {id: 'requirements'}) RETURN c" },
]
```

Some knowledge rests on a ground that nobody else can examine. A value in a hand-written table
may be its author's estimate, or come from a source the author does not trust. Leaving the value
without an entry would say that no evidence was given, which is a different fact. An entry
therefore can be marked **unreliable**, with the reason:

```toml
# vendors.json.evid
[[evidence]]
id = "acme-risk"
at = "json:/0/risk"
unreliable = "The buyer's estimate. There is no document to cite."
```

A marked claim may omit `from`, because the reason takes its place. It may also cite a source
that is itself doubtful, and an automated entry can be marked when what its command yields cannot
be relied on. The mark is a declaration by the author. Evidence records it and carries it to
whatever rests on it ([Unreliable Evidence](#unreliable-evidence)). It does not judge whether the
mark, or its absence, is right.

A subject that depends on nothing else—such as a primary source document or `AGENTS.md`—simply
declares no `evidence` entries. How knowledge is examined beyond its currency is not part of this
declaration. [Verification](verification.md) defines what an examination can rest on.

## The Knowledge Graph

The relationships between pieces of knowledge form the **knowledge graph** of the project. The graph has four
kinds of edge, and they mean different things:

| Edge | From | To | Means | Can form a cycle |
|---|---|---|---|---|
| `definition` | rendered knowledge | its template, and its input at the evaluated snapshot | this template rendered the definition from this input | no |
| `input` | an automated command entry (`by`) | a piece of knowledge named in `from` | generating this knowledge needs that knowledge first | no |
| `claim` | a manual evidence entry | a piece of knowledge named in `from` | this part was judged against that knowledge | yes, including to the entry's own knowledge |
| `selects` | a manual evidence entry | a piece of knowledge or a manual entry its query selects | this may bear on the judgment | yes, except to the entry's own knowledge |

```mermaid
flowchart LR
    scores -- input --> total
    total -. claim .-> summary
    scores -. claim .-> summary
```

Inputs order the work of generating knowledge, which is why they must not form a cycle.
Citations never cause anything to be generated. They only determine which judgments a change
affects, so they may point anywhere, including to another part of the same subject.

A `selects` edge is weaker than the others. An input or a citation says that the knowledge
depends on the other; a selection says only that it might. It therefore takes no part in the
order of generation, in reproduction, in the dependency IDs of a record, or in the
confidentiality of the subject. A query is asked of the graph without `selects` edges, so the
result of one query never depends on another.

From the graph, three questions can be answered for every piece of knowledge: what it depends on, what depends
on it, and everything that lies downstream of it. The rest of the system is built on these
answers.

## Unreliable Evidence

Whoever cites a value marked unreliable has to know it, even through several documents. An entry
**inherits** the mark when it rests on a marked entry, directly or through others:

| An entry | Inherits from a marked or inheriting entry when |
|---|---|
| claim | one of its citations selects any byte of the range that entry covers |
| automated entry (`by`) | one of its inputs does. The mark then covers the whole subject it produces, or the parts its [lineage](#lineage) names |

One such ground is enough, whatever else the entry cites. Two values on the same line are
different ranges, so citing the price of a record does not inherit the mark on its risk. Citing
the whole record does, and so does citing a value inside a marked record. If either range cannot
be found, the mark is inherited until the broken entry is repaired. A selector that counts lines,
records or items names another part once something is inserted before it. If such a part differs
from what the entry was pinned with, the entry counts as covering the whole subject until it is
pinned again.

Three relations do not carry the mark. A `selects` edge says only that something may bear on a
judgment. A `definition` edge explains a definition, not the content of its subject. A part that
no entry covers has no mark to pass on: whether that is a gap or a primary source is a question
for [coverage](extensions/assess.md#claim-coverage).

Marks are read from the present definitions and located in the present versions. A reference fixed
to any other version is reported as unknown (`reliability-unknown`), because the present marks do
not describe that content.

Nothing downstream can cancel an inherited mark. It disappears when the marked entry is given
better evidence and its mark is removed, or when the citation is moved to a better source. The
mark is independent of currency. It changes no state of a claim and causes no run, so a claim can
be matched and unreliable at once.

### Lineage

Evidence does not know what a command does with its inputs, so one marked record makes everything
the command yields unreliable. A command can narrow this by reporting the **lineage** of its
output: which parts of it rest on which parts of the inputs. The format is fixed by Evidence
([Interfaces](interfaces.md#lineage)), while the output itself stays in whatever form the command
chooses.

| A marked part of an input | Reaches |
|---|---|
| is named for a part of the output | that part, and every line of the output that no entry describes |
| is named for the output as a whole | the whole output |
| is not named, and the input is declared **complete** | nothing |
| is not named, or only partly, and the input is not complete | the whole output |

A value can matter without appearing in a record. If it decided which records were selected, how
they were grouped or how they were ranked, it bears on what is missing as well, and the command has
to name it for the whole output.

Whatever the command leaves open widens the result, so a mark is lost only through a statement the
command made. Evidence checks that the parts it names exist. It cannot check that they are the
right ones or that an input is complete, just as it cannot check that a command reads only the part
its input selects. A mark narrowed by a lineage is therefore reported as the command's account.

The parts belong to the versions the run read. When an input has another version now, the mark
covers the whole subject until the command runs again. Adding, moving or removing a mark leaves the
versions as they are, so it takes effect without a run.

## Confidentiality

Some knowledge may not be shown to everyone who holds the project. The model separates the
**structure** of the graph from the **content** of subjects. Structure is always visible: which
pieces of knowledge exist, their dependency IDs, and their record history. Content may be confidential, and
confidentiality follows the graph.

```mermaid
flowchart LR
    secret["confidential source"] --> derived["derived knowledge"]
    public1["public source"] --> mixed["knowledge from both"]
    secret --> mixed
    public2["public source"] --> open["knowledge from public sources only"]
    style secret fill:#f4cccc
    style derived fill:#f4cccc
    style mixed fill:#f4cccc
```

An evidence file declares its confidentiality boundary with `visibility`:

- `"public"`: plaintext snapshots (allowed only when every dependency is public).
- `"confidential"`: encrypted snapshots.
- `"local"`: encrypted snapshots kept on the originating worktree; content bytes are never transferred.
- omitted: inherits from dependencies and the project's default encryption setting (`store.encryption`, enabled by default).

Knowledge derived from confidential knowledge is confidential. Knowledge whose sources are not
known is treated as confidential. Knowledge can be public only when everything it was derived
from is public. Confidential snapshots that are shared are encrypted once under a fresh random
data encryption key (DEK) that is dual-wrapped under both the project key and a key derived from
possessing the exact confidential dependency snapshots, so either key holders or exact dependency
holders can open them. How this is enforced is defined in [The Ledger](ledger.md) and
[Reproduction](reproduction.md).
