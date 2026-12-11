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
    class Pair {
        Ledger ID
        alias ID?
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
    Project "1" o-- "*" Pair
    Pair "1" -- "1" Subject
    Pair "1" -- "1" Definition
    EvidenceFile --> Definition : declares
    DefinitionRule --> Definition : derives by key
    Subject "1" -- "*" Version : has had
    Definition "1" *-- "*" EvidenceEntry : evidence
    Definition "1" *-- "*" Command : commands
    EvidenceEntry "1" *-- "*" Reference : from
    EvidenceEntry "0..1" --> "0..1" Command : by
    Reference "*" --> "1" Pair : resolves to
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

A **pair** binds a subject to a **definition**. A definition declares the subject, its evidence
entries, and any commands. An **evidence file** is the portable TOML representation. It declares
`"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"` and normally sits next
to the subject with `.evid` appended to its name.

A **definition rule** supplies a keyed collection of definitions. A pair opts in with
`definition_rule = "keyed-json"`. Its current subject is a JSON object mapping stable member
keys to definitions. The current version of a generated collection is its last adopted snapshot.
For an editable collection it is the captured worktree version. Each member has its own pair
history, identified by the rule pair's Ledger ID and the member key. Renaming an alias or
subject path preserves this identity. A missing key retires the definition and leaves the
subject on disk. Reintroducing the key continues the same history.

A **definition derivation** identifies the rule pair, its definition revision, the collection
snapshot and storage class, and the member key. These explain why a member has its definition.
Its own evidence entries explain the content of its subject. A change to another member can
therefore change membership without changing this member's command fingerprint. Rule evaluation
uses the same confidentiality boundary as its source. How to declare a collection is described
in the [evidence file reference](../docs/reference/guides/evid-format.md#definition_rule).

Every pair has a **Ledger ID** under which its history is kept. When an evidence file omits
`id`, the Ledger issues a fresh opaque identifier (`ev_` followed by 32 lowercase hexadecimal
characters) upon first adoption. An author may optionally declare an explicit `id` as a
human-readable alias that is unique within the project. Other pairs reference a target using
relative paths (`./` or `../` from the declaring evidence file's directory), a Ledger ID, an
explicit `id` alias, or a project-relative subject or `.evid` path. Move tracking preserves a
pair's Ledger ID when its files are moved, matching active Ledger heads by exact `.evid` path,
explicit `id`, or definition digest against disappeared heads.

An evidence file contains only the **definition** of the pair, which is what its author declares,
plus an optional `[meta]` table that is opaque to Evidence Core. What is learned while working
with the pair, such as the versions that were adopted, the judgments that were pinned, and the
runs that failed, is recorded separately, in the project's `.evidence/` directory. A definition
can therefore be edited by hand at any time without corrupting what has been recorded, and a
change to it is itself recorded as a new version of the pair.

A **project** is a directory that contains `.evidence/`. Its pairs come from the evidence documents discovered below it and their definition rules.
File discovery skips hidden and ignored paths and the contents of directory subjects.

## Versions and Identity

Every state of a subject that has been recorded is a **version**, and its content is a
**snapshot**. A snapshot is identified by its content alone. The ID of a file is computed from
its bytes, and the ID of a directory from the names, kinds, and IDs of its entries. The same
content therefore has the same ID wherever it is computed, different content has a different ID,
and the ID does not depend on how or where the content is stored.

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
The entry's `from` field declares the pairs the command reads as **inputs**. One execution of a
command is a **run**, and a successful run whose result passes schema and verification checks
**adopts** that result as the new version of the subject. At most one automated entry may
produce a given subject, and an automated entry always produces the whole subject (it cannot set
`at`). A pair is generated (*produced*) when an evidence entry declares `by`, and written by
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
(**citations** or **references**). Each reference names a target pair (by relative path, Ledger
ID, explicit `id` alias, or project-relative path), and may narrow it to a part with a selector
(`#<selector>` or `at`), to one file of a directory subject (`:<path>` or `path`), or both. An
entry can also carry an optional `id` and a `note`, which records why its author believes the
citations support it.

A reference normally follows the knowledge it names: it means whatever the present version of
that knowledge is. A reference can instead be **fixed** to a revision, a snapshot named by its
ID (`@sha256:...` or `revision`), and then it means that content permanently. A fixed reference
is how a claim cites what a source said at a particular time.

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

A subject that depends on nothing else—such as a primary source document or `AGENTS.md`—simply
declares no `evidence` entries. How knowledge is examined beyond its currency is not part of this
declaration. [Verification](verification.md) defines what an examination can rest on.

## The Knowledge Graph

The relationships between pairs form the **knowledge graph** of the project. The graph has four
kinds of edge, and they mean different things:

| Edge | From | To | Means | Can form a cycle |
|---|---|---|---|---|
| `definition` | a derived pair | the rule pair at the evaluated collection snapshot | this rule supplied the pair definition | no |
| `input` | an automated command entry (`by`) | a pair named in `from` | generating this knowledge needs that knowledge first | no |
| `claim` | a manual evidence entry | a pair named in `from` | this part was judged against that knowledge | yes, including to the entry's own pair |
| `selects` | a manual evidence entry | a pair or a manual entry its query selects | this may bear on the judgment | yes, except to the entry's own pair |

```mermaid
flowchart LR
    scores -- input --> total
    total -. claim .-> summary
    scores -. claim .-> summary
```

Inputs order the work of generating knowledge, which is why they must not form a cycle.
Citations never cause anything to be generated. They only determine which judgments a change
affects, so they may point anywhere, including to another part of the same subject.

A `selects` edge is weaker than the other two. An input or a citation says that the knowledge
depends on the other; a selection says only that it might. It therefore takes no part in the
order of generation, in reproduction, in the dependency IDs of a record, or in the
confidentiality of the subject. A query is asked of the graph without `selects` edges, so the
result of one query never depends on another.

From the graph, three questions can be answered for every pair: what it depends on, what depends
on it, and everything that lies downstream of it. The rest of the system is built on these
answers.

## Confidentiality

Some knowledge may not be shown to everyone who holds the project. The model separates the
**structure** of the graph from the **content** of subjects. Structure is always visible: which
pairs exist, their dependency IDs, and their record history. Content may be confidential, and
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
