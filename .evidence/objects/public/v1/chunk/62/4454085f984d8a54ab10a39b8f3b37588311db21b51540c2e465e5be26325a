# The Currency of Knowledge

AGENTS.md requires that when knowledge serving as evidence is updated, the knowledge affected
by it is detected. This chapter defines what that requirement means: what it is for knowledge
to be current, what has to be remembered for currency to be decided, and what is decided from
it. It also defines the limit of the decision, which AGENTS.md sets just as firmly: evidence
does not prove that knowledge is correct.

## A Running Example

The chapter uses one small project throughout. A table of scores is written by hand. A total
is generated from it. A report, also written by hand, states the total in one section and
mentions one player's score in another.

```mermaid
flowchart LR
    scores["scores<br/><i>scores.csv, written by hand</i>"]
    total["total<br/><i>total.txt, generated</i>"]
    summary["summary<br/><i>summary.md, written by hand</i>"]
    scores -- "input of the command" --> total
    total -- "cited by evidence <b>total</b>" --> summary
    scores -- "line 3 cited by evidence <b>alice</b>" --> summary
```

```toml
# total.txt.evid: the total is whatever this command yields from the scores.
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "total"

[evidence]
from = "./scores.csv"
by = "sum"

[commands.sum]
run = ["awk", "-F,", "NR > 1 {{ s += $2 }} END {{ print s }}", "{input}"]
stdout = true
```

```toml
# summary.md.evid: two sections of the report and what each rests on.
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "summary"

[[evidence]]
id = "total"
at = "heading:## Total"
from = "./total.txt"
note = "The section states the generated total."

[[evidence]]
id = "alice"
at = "heading:## Alice"
from = "./scores.csv#lines:3"
note = "Alice's score is the third line of the table."
```

## Judgments and What They Depend On

Knowledge rests on other knowledge through evidence entries. A manual evidence entry (a **claim**)
states that a part of one subject, the claimed part (`at`, or the whole subject when `at` is
omitted), is based on parts of other knowledge, the cited parts (`from`). Whether the cited
parts actually support the claimed part is not something evidence can know. It is a
judgment. For written knowledge it is made outside the system and recorded by an explicit pin.
For generated knowledge the run itself is the judgment, since generated knowledge is by
definition whatever its method yields from its inputs.

What evidence can know is whether a judgment still applies. A judgment was made about
particular content: the claimed part as it read at that moment, each cited part as it read at
that moment, and the evidence entry as it was then defined, including the note in which its author
recorded the reasoning. If all of these are still what they were, the judgment applies to the
present as it applied then, whatever it was worth. If any of them is different, the judgment
was not made about the present, and a new one is needed.

```mermaid
flowchart LR
    subgraph judged["what a judgment of entry alice depends on"]
        def["the entry's definition<br/><i>id, at, from, note, unreliable</i>"]
        claimed["the claimed part<br/><i>summary, section ## Alice</i>"]
        cited["the cited part<br/><i>scores, line 3</i>"]
    end
    pin(["pin"]) -- "records" --> judged
```

Knowledge is therefore **current** when every judgment it rests on applies to its present
content and to the present content of what it cites. This is the whole of the definition.
The rest of the chapter makes its terms precise: what "the same content" means, which version
of a piece of knowledge is "the present" one, and how a judgment is remembered.

## Sameness of Content

Records are identified by their content, and so are the parts that judgments depend on. Two
versions of a part are the same when their content is the same, regardless of where the part
lies in its subject and regardless of anything outside the part. A change to a subject
therefore affects exactly the judgments that depend on a part it touches. In the example,
correcting Bob's score on line 2 gives the table a new version, but line 3 is unchanged, so
the judgment of entry `alice` still applies.

What counts as the content of a part is fixed by this specification rather than left to the
bytes, because a change that alters no meaning must not demand a new judgment. Otherwise the
demands would soon be ignored. Whether a part is still found after an edit is a separate
property, which depends on how the part is addressed.

| Addressed by | Content of the part | Found after the part moves |
|---|---|---|
| the whole subject (`at` omitted) | snapshot kind and digest | always |
| a range of lines (`lines`) | the lines' text, without trailing whitespace | no |
| a heading (`heading`) | the section's text, without trailing whitespace | yes |
| a marker (`marker`) | the text between the markers, without trailing whitespace | yes |
| an RFC 6901 pointer (`json`, `jsonl`, `yaml`, `toml`) | the parsed JSON, JSON Lines, YAML, or TOML value | yes, while the pointer holds |
| a CSV or TSV row or cell (`csv`, `tsv`) | the ordered rows of decoded field strings, or the single decoded field string | no, coordinates stay at their positions |
| an XPath, CSS, or text fragment selector (`xpath`, `css`, `text`) | the exact bytes of the selected source range | yes, while the query still matches uniquely |

Trailing whitespace is excluded so that a section does not change merely because it has
become, or has ceased to be, the last section of its document. Pointer comparisons use
a canonical value representation, with map keys sorted and array order preserved.
JSON, JSON Lines, and YAML use compact JSON. TOML uses compact TOML values, including
TOML date and time types. The recorded comparison for an existing JSON Pointer falls back
to comparing trimmed source when the selected JSON value cannot be represented by the JSON
decoder. CSV and TSV compare decoded field strings so a change to quoting alone leaves a
judgment current. Source snippets and coverage still use original byte and line ranges. Full
snapshot identities continue to use all original bytes. For XPath, CSS, and text fragments,
a change in the selected source bytes changes the part even if a renderer would show the same
content.

A citation of a whole subject depends on the whole subject. It is affected by every change
anywhere in it, which is why a citation of a large whole is reported as broad: it records
less about what the judgment rested on than a narrow citation would. Entry `total` in the
example cites a whole subject, but that subject is a single number, which is the case where a
whole citation is exactly right.

## The Present Version

Deciding currency compares a judgment with "the present". Which version is the present one
depends on the kind of knowledge.

| Knowledge | Its present version |
|---|---|
| written by hand | its content as it stands now |
| generated | the version its command last produced and that was adopted |
| a reference fixed to a revision | that revision, permanently |
| another part of the entry's own subject | the same version as the claimed part |

A pin is made from one reading of each subject. Whatever the pin records about a subject comes
from the same version, and a pin is not recorded if the subject changes while the pin is being
made, so a pin never mixes content from before and after a concurrent edit. Deciding the state
of a claim reads the present content when it is asked; a report made during an edit can
therefore describe a moment in which the edit was half done, and the next report describes the
result.

The present version of generated knowledge is not whatever its file holds. Generated
knowledge is defined by its method, so content that the method did not produce is not that
knowledge, even if it is stored where the knowledge is kept. This definition determines the
order in which change travels. When an input of generated knowledge changes, the generated
knowledge is out of date. Its present version, however, has not changed yet, and claims that
cite it still apply to that present version. They become affected only when the command has
run and a new version has been adopted. In the example, a correction to the scores travels to
the report like this:

```mermaid
sequenceDiagram
    actor P as participant
    participant S as scores
    participant T as total
    participant R as summary
    P->>S: corrects Bob's score (line 2)
    Note over T: out of date: its input changed<br/>present version: still the old total
    Note over R: claim total: still matched,<br/>with notice "total is waiting to be generated again"<br/>claim alice: still matched (line 3 unchanged)
    P->>T: update runs the command
    Note over T: new total adopted, current
    Note over R: claim total: stale (cited part changed)
    P->>R: reviews the section and pins claim total
    Note over R: claim total: matched
```

Change thus propagates one dependency at a time, in the order of the graph, and at no moment
does knowledge depend on a result that does not yet exist. The intermediate state is
reported, but it does not make the citing claim out of date.

A reference fixed to a revision never follows the knowledge it names, so it can never be
affected by a change to that knowledge. When the present version differs, the report says
whether the cited part is changed, unchanged, or absent there, so that whoever relies on the
fixed reference can decide whether to move it forward.

## Remembering a Judgment

A judgment is remembered by a **pin**. A pin records, at the moment of judgment, the identity
of everything the judgment depends on, together with self-reported information about the
judgment itself.

| A pin records | Why |
|---|---|
| the identity of the normalized entry definition (`id`, `at`, `from`, `note`, and `unreliable` when declared) | a changed definition is a different claim |
| the version of the subject | names the content that was judged |
| the identity of the claimed part | detects a change of the claimed text |
| for each reference, its slot, normalized reference, resolved Ledger ID and version | identifies the source and content of this citation |
| for each reference of a part, the identity of the part | detects a change of exactly what was cited |
| the Ledger ID, and the entry key if it is an entry, of everything the queries select | detects what is added to the space |
| who pinned it and when | self-reported; never the basis for any decision |

Shorthand and object forms of `at` and `from` normalize identically, so changing between
shorthand and object notation without changing meaning leaves the entry fingerprint unchanged.
Every identity in a pin is derived from content, so a pin cannot later come to refer to
anything else. Records are immutable, so a pin cannot be changed either; a new judgment is a
new pin.

A pin has to describe a state that actually existed. A request that pins several entries is
recorded entirely or not at all, so that no entry is left pinned against a state the others
were not pinned against. If anything a pin depends on changes while the pin is being made,
nothing is recorded. A pin can be made against generated knowledge only when the version being
looked at is its adopted version. A pin against content the command did not produce would
remember a judgment about something that is not the knowledge.

Pinning is the only way a judgment about a manual evidence entry enters the record, and it
happens only when it is explicitly requested: updating generated knowledge never pins a manual
evidence entry.

A source with no manual evidence entries, such as `AGENTS.md` itself, has no judgments to
remember. Pinning it records its present content as a version, which gives the entries that
cite it something definite to be pinned against.

## The State of a Claim

The definition of currency gives every manual evidence entry (claim) exactly one of four
states, decided as follows.

```mermaid
flowchart TD
    start(["claim"]) --> found{"the claimed part and every cited part<br/>can be found in their present versions,<br/>and every query can be evaluated?"}
    found -- no --> broken["<b>broken</b><br/>cannot be evaluated"]
    found -- yes --> pinned{"pinned?"}
    pinned -- no --> unjudged["<b>stale</b><br/>never judged"]
    pinned -- yes --> same{"definition, claimed part, and every cited part<br/>the same as the pin records?"}
    same -- no --> changed["<b>stale</b><br/>names each part that differs"]
    same -- yes --> added{"a query selects something<br/>the pin does not record?"}
    added -- yes --> suspect["<b>suspect</b><br/>names each addition"]
    added -- no --> matched["<b>matched</b>"]
```

A claim is **broken** when the question cannot be asked at all, because the knowledge it names
does not exist, a fixed revision is not available, a part cannot be located, a query is invalid, or its shared
encrypted pin record is unavailable in this worktree (`pin-locked`). A broken claim is neither
current nor out of date, and it has to be repaired before anything can be said about it.

Each declared citation must match the pin at its own position, even when several citations
name one target. A missing slot or a different reference is stale. A current reference
also becomes stale when the same path now names a different Ledger ID, even for identical
content. Fixed revisions follow the named snapshot independently of a path's present owner.
Older pins may use the reference's display spelling and omit a target ID. Compare every
recorded fact in the corresponding slot. Never skip comparison of the selected content.

A **stale** claim always names what differs. When the claimed part differs only because its
text has moved, and the pinned text can still be found in exactly one place, exactly or apart from
the whitespace around its lines, that place is offered as a suggestion (using `at = "lines:A-B"`
or a heading/marker selector). It is never applied automatically, because whether
the text that moved is the text that was meant is itself a judgment.

A **suspect** claim still rests on exactly what was judged, but its space has grown. Something
that did not exist at the time of the judgment may change its conclusion, and whether it does
is a new judgment. Nothing but an addition makes a claim suspect: knowledge that leaves the
space, or changes within it, was already there to be considered, and knowledge whose content
the claim depends on is cited. Pinning the claim again accepts the space as it is now. The
entry's own knowledge is never part of its space.

A **matched** claim is one whose judgment applies to the present. It does not mean that the
claim is true, and no state of a claim depends on whether its citations support it. Examining
that is the subject of [Verification](verification.md), and it never changes the state of any claim.

| Change in the example | Claim `total` | Claim `alice` |
|---|---|---|
| Bob's score corrected, command not yet run | matched, with a notice | matched |
| the command runs and adopts a new total | stale: the cited part changed | matched |
| Alice's score corrected | matched, with a notice | stale: the cited part changed |
| the `## Alice` section reworded | matched | stale: the claimed part changed |
| a new section added above `## Total` | matched | matched |
| the note of claim `alice` rewritten | matched | stale: the definition changed |
| a query is added to claim `alice` | matched | stale: the definition changed |
| a new entry enters the space that query selects, after a pin | matched | suspect: names the new entry |
| `scores.csv` deleted | matched (`scores` itself is reported missing) | broken |

## The Currency of Generated Knowledge

For generated knowledge, compare the present method and its inputs with the run that
produced the **adopted content**. The command name, run identity and output snapshot must
agree wherever they are recorded. A restored public snapshot can have only a definition
baseline. In that case compare the definition and refresh any inputs whose observations
are missing.

Suppose `alpha` ran, then `beta` ran, and the definition now names `alpha` again. The
adopted run belongs to `beta`. The earlier success of `alpha` cannot make the present
definition current, even if both commands wrote identical bytes. The next ordinary update
runs `alpha`. When the resulting content is unchanged, the change of producer alone gives
a consumer of that content no reason to run.

The method fingerprint comprises everything that determines what a run yields:

- the command name, `run` program and arguments, `stdout`, `stdin`, `env`, and `cwd`,
- the `from` inputs, their aliases, and their normalized references,
- the `[commands.<name>.verify]` command (`run`, `stdin`, `env`, `cwd`),
- the `[commands.<name>.reproduce]` lifecycle (`locate`, `run`, `stdout`, `stdin`, `env`, `cwd`),
- the subject `format` and `visibility` declared in the evidence file,
- the declared subject `schema`, including the bytes of local schema files and local `$ref`
  targets it reads, and the format used to validate the subject.

It excludes `timeout` settings (on the command, `verify`, and `reproduce`),
`[commands.<name>.refresh].interval`, the entry's `unreliable` mark, and opaque `[meta]`, because
those change when or how long a command runs, say how far its result can be relied on, or carry
non-Core metadata rather than changing what the command produces.
For current inputs, compare the resolved Ledger ID, recorded storage class when known, and
content against the adopted run. For a selection, compare the identity of that part or
selected file. For a whole subject compare kind and digest. An input
that has not been generated yet does not put the knowledge that reads it out of date. The
pending knowledge is the input itself.

Generated knowledge can also fall out of step in ways that call for different responses, and
each is distinguished as its own state.

| State | When | Response |
|---|---|---|
| `due` | `[commands.<name>.refresh].interval` has elapsed since the last run | the next update runs it; this keeps knowledge fetched from outside the project fresh |
| `stale` | its method or an input changed, or it has never run | the next update runs it |
| `modified` | the content where it is kept is not its adopted version | generated content was edited manually; the next update replaces it |
| `failed` | its most recent attempt did not succeed | fix the cause; the adopted version stays in place |
| `missing` | its content is gone, or it is waiting for a locked accepted version | the next update restores or produces it |

Generated knowledge kept in plaintext also becomes `stale` (`storage-changed`) when its
visibility policy or dependencies no longer allow plaintext, so that its next version is
protected as the confidentiality rules require.

## The State of Knowledge

A piece of knowledge is as current as the least current of its manual evidence entries and of the command
that generates it. Problems of the knowledge itself also count: knowledge it reads that does not
exist (`unknown-ref`), a subject that should exist and does not (`subject-missing`), or a
working subject that violates its declared `schema` (`subject-schema`, which marks the knowledge
`broken`). Its state is the most severe of all these, in this order:

```mermaid
flowchart LR
    ok --> due --> suspect --> stale --> modified --> failed --> missing --> broken
```

The order expresses what has to be dealt with first. Knowledge that cannot be evaluated or
violates its schema contract has to be repaired before its currency means anything, and
knowledge that is merely due will be renewed by the next update.

Some findings explain a situation without asking for an action, and they do not change any
state (reported as **notices**):

- a cited piece of knowledge is waiting to be generated again,
- a fixed reference no longer names the present version,
- an entry is marked unreliable, or [rests on one that is](model.md#unreliable-evidence).

Deciding currency changes nothing. It depends only on definitions, on the record, and on the
present content, so it gives the same answer whenever it is asked. The decision of what an
update has to do is made from the same facts that are reported as the state of the project.

## What Is Guaranteed

These definitions give one guarantee in each direction. Whenever a claimed part, a cited part,
or the definition of a manual evidence entry changes, or something is added to a space it
names, the claim is no longer matched. Whenever
the method or an input of generated knowledge changes, that knowledge is no longer current. No
change to anything a judgment depends on can go unnoticed. Conversely, a change confined to
content that no judgment depends on leaves every judgment in place, so every report of a change
is a report of something that has to be judged again.

Nothing beyond that is guaranteed. That knowledge is current says that it rests on exactly what
was judged, not that the judgment was right.
