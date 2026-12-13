# What Is Evidence?

Before typing any commands, it's worth spending a few minutes on how Evidence thinks about
knowledge. Once its core model clicks, every command in the CLI makes intuitive sense.

If you've used Git, much of Evidence will feel familiar: it tracks versions, supports
branches and merges, and syncs records with peers. If you've used build tools like Make,
productions will remind you of build rules. Still, try not to map those mental models over
too literally—managing knowledge comes with a few important differences from managing
source code.

## Knowledge, Not Just Files

Git tracks files. Evidence tracks *knowledge*: a file together with a declaration of where
its content comes from.

The file itself is called the *subject*. It can be anything—a Markdown report, a JSON
dataset, a CSV table, or an entire directory. Beside it sits a TOML *evidence file* with
the same name plus `.evid`. For instance, `reports/triage.md` is described by
`reports/triage.md.evid`. The evidence file assigns the knowledge an *ID* (the name other
knowledge uses to refer to it) and declares its evidence.

```text
reports/
├── triage.md          ← the subject
└── triage.md.evid     ← its evidence file
```

Evidence never alters the format of your subjects. They remain plain files that any editor
or tool can read and write; everything Evidence needs lives in `.evid` files and the
project's `.evidence/` directory.

## Two Kinds of Evidence

Knowledge comes into existence in two ways, and the evidence file captures each
differently:

- **Generated knowledge** is created by running a command. Its evidence file defines a
  *production*: the command to execute, the knowledge it reads as *inputs*, and the subject
  it writes. Because anyone can re-run the command on the same inputs to reproduce the
  result, the production itself is the evidence.
- **Written knowledge** is written and updated by hand. Its evidence file defines *claims*. Each
  claim selects a region of the subject—such as a Markdown section, a line range, or a JSON
  value—and lists the *references* that support it. References can also target specific
  regions of a cited source, so unrelated edits elsewhere in that source won't trigger
  false alarms. The citations are the evidence.

A single subject can combine both: a generated dataset can also carry claims documenting
specific fields.

## Knowledge Forms a Graph

Productions consume other knowledge as inputs, and claims cite other knowledge as
references. Each relationship is a directed edge, connecting every piece of knowledge in a
project into one dependency graph.

```mermaid
flowchart BT
    advisory["advisory<br/>(acquired)"] -->|input| summary["summary<br/>(generated)"]
    scan["scan<br/>(acquired)"] -->|input| summary
    summary -->|cited by| triage["triage<br/>(written)"]
    analysis["analysis<br/>(written)"] -->|cited by| triage
```

*Figure: Productions and claims connect knowledge into a dependency graph. Arrows point from
a source to the knowledge that depends on it.*

This graph is the heart of Evidence. It answers the question that dates and static
citations can't: *if this changes, what else is affected?* You can inspect and query the
graph at any time with `evidence graph`.

## Changes Flow Through the Graph

When a subject changes, Evidence walks the graph to every dependent piece of knowledge and
responds according to the kind of knowledge it finds:

- **Generated knowledge is rebuilt.** Running `evidence update` executes affected
  productions in dependency order so each one receives fresh inputs. Productions whose
  inputs and definitions haven't changed are skipped.
- **Written knowledge is marked stale.** Because no declared command produces
  it, Evidence flags the knowledge as *stale* and identifies the exact claim and reference
  that changed. Once you've reviewed or updated the text, you *pin* it with
  `evidence update --pin`, recording the exact source versions you verified it against. The
  next time any of those cited parts change, the claim becomes stale again.

Unlike a build system, Evidence never assumes written documents are up to date just because
a build succeeded. Written knowledge is either pinned against current sources or clearly
flagged for review.

## Nearly Every Operation Is Local

Evidence stores its records locally inside the project. Recording versions, running
productions, checking status, browsing history, and comparing revisions all work without a
server. If you've configured remotes, `evidence update` fetches new records from them
automatically, and you can pass `--offline` whenever you want to skip the network. You only
need connectivity to sync with peers—or to run a production whose command talks to the
network.

## Evidence Has Integrity

Everything Evidence stores is content-addressed using the SHA-256 hash of its bytes. Every
subject snapshot, history record, and directory tree has a deterministic ID derived from
its contents. Throughout Evidence's output, you'll see shortened twelve-character hashes
like this:

```text
sha256:1e34842b1376
```

Because IDs come directly from content, identical content produces the same ID on every
machine, and any modification produces a different ID. When you receive records from a
peer, you don't have to trust the peer or the network—Evidence verifies that every object
matches its hash.

## Evidence Only Adds Records

Every action Evidence records—a production run, a pin, a definition edit, a revert, or a
removal—appends a new immutable record. Existing records are never altered. Because each
record points to its parent by hash, the history of every piece of knowledge forms an
append-only chain that can't be quietly rewritten without changing every subsequent ID.

As a result, you can always inspect past versions, diff them, or revert to an earlier
state, and fetching from peers can never delete records you already hold. When two lines of
work diverge, Evidence keeps both versions and records a conflict; resolving that conflict
simply adds another record.

## The States of Knowledge

In day-to-day work, every piece of knowledge in a project is in one of eight states. Running
`evidence status` lists everything that isn't `ok`:

| State | Meaning |
|---|---|
| `ok` | Up to date; nothing needs attention. |
| `due` | A production's `interval` has elapsed and it's ready to run again. |
| `suspect` | Knowledge was added that a claim asked to be told about with a query. |
| `stale` | Something it depends on changed since it was last recorded (an input, its definition, or a cited part of a source), or a claim has never been pinned. |
| `modified` | A generated subject was edited manually outside Evidence after its last run. |
| `failed` | The most recent run of its production failed. |
| `missing` | The subject file doesn't exist on disk. |
| `broken` | Something can't be resolved, such as a reference to an unknown ID. |

Working with Evidence revolves around a simple loop: you edit a source, definition, or
document; `evidence status` shows what became `stale`; `evidence update` rebuilds generated
knowledge back to `ok`; and you revise and pin written knowledge to bring it back to `ok`
too.

```mermaid
stateDiagram-v2
    ok --> stale: a source changes
    stale --> ok: generated - evidence update
    stale --> ok: written - revise, then evidence update --pin
```

*Figure: The core workflow. A change makes dependent knowledge stale; updating or pinning
brings it back to `ok`.*

## Correctness Is Checked, Not Claimed

One final principle is worth keeping in mind from the start: Evidence doesn't certify that
knowledge is *true*. Having citations doesn't prove a claim is right, and no tool can
guarantee truth. What Evidence does guarantee is that every piece of knowledge is linked to
its sources and kept current with them.

Evaluating whether a citation actually supports a claim is a separate step handled by the
`evidence-assess` extension, which measures citation coverage and runs citation
assessments. Each assessment produces an *assessment record*—not a certificate of truth,
but a reproducible log of how the evaluation was performed so anyone can verify or repeat
it. See [Evidence Tools](../tools/index.md) for details.
