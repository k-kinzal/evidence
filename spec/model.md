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
        evidence ID
    }
    class Subject {
        format
    }
    class EvidenceFile {
        definition
    }
    class Version {
        snapshot ID
    }
    class Production {
        method
    }
    class Claim {
        selector
        note
    }
    class Citation {
        evidence ID
        selector?
        fixed revision?
    }
    Project "1" o-- "*" Pair
    Pair "1" -- "1" Subject
    Pair "1" -- "1" EvidenceFile
    Subject "1" -- "*" Version : has had
    EvidenceFile "1" *-- "*" Production
    EvidenceFile "1" *-- "*" Claim
    Production "1" *-- "*" Citation : inputs
    Claim "1" *-- "1..*" Citation : evidence
    Citation "*" --> "1" Pair : names
```

## Pieces of Knowledge

A **subject** is a piece of knowledge as it exists in the project: a file, or a directory
treated as one unit. Evidence interprets a subject only as far as needed to address parts of it,
and for that purpose every subject has a **format**:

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
also be addressed by a line range, a marker, an exact text fragment, or as a whole.

The evidence of a subject is written in an **evidence file**, a TOML document that normally sits
next to the subject and is named after it with `.evid` appended. A subject together with its
evidence file is a **pair**. A pair is identified by its **evidence ID**, a short name chosen by
its author and unique within the project. Other pairs refer to the ID, not to the path, and the
history of a pair is kept under its ID. A subject can therefore be moved without losing its
relationships, while renaming the ID starts a new history.

An evidence file contains only the **definition** of the pair, which is what its author declares.
What is learned while working with the pair, such as the versions that were adopted, the
judgments that were pinned, and the runs that failed, is recorded separately, in the project's
`.evidence/` directory. A definition can therefore be edited by hand at any time without
corrupting what has been recorded, and a change to it is itself recorded as a new version of the
pair.

A **project** is a directory that contains `.evidence/`. Its pairs are the evidence files found
below it, apart from hidden paths, paths the project ignores, and the contents of directory
subjects.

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
| Who writes the content | a person or an agent | a method declared in the evidence file |
| Its evidence | the citations its author declares | the method and the exact inputs a run read |
| Its present version | the content as it stands | the version the last successful run adopted |
| How a judgment is recorded | a person pins the claims | the run is the judgment |
| In the example | `scores`, `summary` | `total` |

**Generated** knowledge is declared by a **production**. A production is a method: a command,
the pairs it reads as **inputs**, and what it writes, which can be the subject, claims about the
subject, or both. One execution of a production is a **run**, and a successful run whose result
is accepted **adopts** that result as the new version of the subject. At most one production
writes a given subject. A pair is generated when a production writes its subject, and written by
hand otherwise. A production may still write claims about a subject a person writes.

A production that brings data in from outside the project is an **acquisition**. Its result
cannot be computed again from anything in the project, only fetched again, so its evidence
records where the data came from in **locator** values. A production can also declare a
**schedule**: an interval after which it is due to run again even if nothing it reads has
changed, which is how acquired knowledge is kept fresh.

A pair whose subject is a list can declare that every entry of the list is a pair of its own, a
**member**, generated from a template and kept in step with the list as entries are added,
changed, and removed.

## Parts of Knowledge

A citation of a whole document says little: it does not say which statement rests on what, and
it is affected by every change anywhere in the document. Evidence therefore addresses parts of
subjects. A **selector** names a part of a document. Structure can identify a value, node,
element, or field in the source. Text can be addressed by its position, content, Markdown
heading, or by the lines between a pair of **markers**, comments containing `span:NAME` and
`/span:NAME`:

```rust
// span:sum-scores
fn total(scores: &[u32]) -> u32 {
    scores.iter().sum()
}
// /span:sum-scores
```

Markers can be placed in any text, including source code, so code can be cited by what it does
rather than by where it happens to be in its file.

An external parser can also supply named ranges as **command markers**. A production
creates a separate text subject containing the exact source file and its marker index.
The generated subject depends on the production definition and its captured inputs,
including the source file and any parser code declared as an input. A citation to one
marker names that generated subject and a marker within its adopted version. The same
snapshot provides both the marker's position and the text it selects. Fixed citations
resolve against the index recorded in their fixed snapshot. The generated subject follows
the ordinary storage policy for derived content and inherits confidentiality from its inputs.

Resolving a selector against a particular version yields exactly one range, or fails. A selector
that matches nothing fails, and so does one that could mean more than one range, such as a
heading that occurs twice. A selector never guesses. How a selector behaves when the document is
edited depends on its kind. A row coordinate, line number, or pointer array index stays at
its position. A heading, text fragment, or query follows whatever uniquely matches it.

A selector narrows the part that a claim, citation, or production input depends on.
The selected range comes from the exact snapshot that supplied the text. The evidence
ID and snapshot ID still identify the source, including when the producing command
receives the complete captured input. A fixed citation resolves in its named snapshot.
A current citation resolves in the current version. The selector and the identity of
its selected content record the narrower dependency. A narrow citation or input
inherits confidentiality from the referenced knowledge under the ordinary graph policy.

[The Currency of Knowledge](freshness.md) defines what counts as the content of a part,
and [Interfaces](interfaces.md) defines how selectors are written.

## Claims and Citations

A **claim** states that a part of a subject, the **claimed part**, rests on parts of other
knowledge, the **cited parts**. The claimed part is chosen by the claim's selector. The cited
parts are given as **citations** (*references* in the evidence file). A citation names a pair by
its evidence ID, and may narrow it to a part with a selector of its own, to one file of a
directory subject, or both. A claim can also carry a **note**, which records why its author
believes the citations support it.

A citation normally follows the knowledge it names: it means whatever the present version of
that knowledge is. A citation can instead be **fixed** to a revision, a snapshot named by its ID,
and then it means that content permanently. A fixed citation is how a claim cites what a source
said at a particular time.

```toml
# summary.md.evid
[[claims]]
id = "alice"
select = { heading = "## Alice" }
evidence = [{ ref = "scores", select = { lines = 3 } }]
note = "Alice's score is the third line of the table."
```

Claims serve generated knowledge as well. A production can return claims that tie parts of its
output to the parts of its inputs they were computed from.

Not every part of a document needs a citation. Some text originates in the document itself,
such as a title, an introduction, or a decision recorded for the first time. A part like this is
declared **primary**, explicitly and by its author, and is counted separately from claims, so
that a document resting mainly on its own word can be recognized. AGENTS.md, which depends on
nothing, is primary as a whole.

Two further declarations shape what is measured about a subject. A subject can declare
**requirements**, parts that other knowledge is expected to address, such as the points of a
brief. A claim elsewhere can then state that one of its citations **satisfies** a requirement,
provided the citation selects exactly the requirement's part. A subject can also declare its
**scope**, the parts that coverage counts, so that material nothing needs to cite, such as front
matter, is left out. Both are used by [Verification](verification.md).

## The Knowledge Graph

The relationships between pairs form the **knowledge graph** of the project. The graph has three
kinds of edge, and they mean different things:

| Edge | From | To | Means | Can form a cycle |
|---|---|---|---|---|
| input | a production | the pair it reads | generating this knowledge needs that knowledge first | no |
| citation | a claim | the pair it cites | this part was judged against that knowledge | yes, including to the claim's own pair |
| membership | a member | its parent | this pair is an entry of that list | no |

```mermaid
flowchart LR
    scores -- input --> total
    total -. citation .-> summary
    scores -. citation .-> summary
```

Inputs order the work of generating knowledge, which is why they must not form a cycle.
Citations never cause anything to be generated. They only determine which judgments a change
affects, so they may point anywhere, including to another part of the same subject.

From the graph, three questions can be answered for every pair: what it depends on, what depends
on it, and everything that lies downstream of it. The rest of the system is built on these
answers.

## Confidentiality

Some knowledge may not be shown to everyone who holds the project. The model separates the
**structure** of the graph from the **content** of subjects. Structure is always visible: which
pairs exist, how they are defined, and what they depend on. Content may be confidential, and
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

Knowledge derived from confidential knowledge is confidential. Knowledge whose sources are not
known is treated as confidential. Knowledge can be public only when everything it was derived
from is public. How this is enforced is defined in [The Ledger](ledger.md).
