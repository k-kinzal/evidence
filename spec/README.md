# Specification of Evidence

This directory holds the specification of `evidence`. It defines what the system is for, the
concepts it is built on, and how it behaves, so that the implementation, its tests, and its
documentation can be checked against it. Start with the [Overview](overview.md), which also
describes how the chapters are organized.

## How This Specification Is Traced

This repository records its own evidence with `evidence`, and the specification is part of that
record. The evidence files live under [`evidence/`](../evidence/), which mirrors the layout of
the repository.

```mermaid
flowchart BT
    agents["AGENTS.md<br/><i>primary: depends on nothing</i>"]
    spec["spec/<br/><i>this specification</i>"]
    code["source code"]
    tests["tests"]
    docs["README files, docs/"]
    spec --> agents
    code --> spec
    tests --> spec
    tests --> code
    docs --> spec
    docs --> code
    docs --> tests
```

An arrow points from a claim's subject toward the evidence it cites. `AGENTS.md` is the
primary source for the design. Specification claims cite the passages they refine. Code cites
the specification it implements. Tests cite the behavior they verify and the code they exercise.
Documentation cites the specification, implementation, or tests that support each statement.

For example, [`spec.ledger`](../evidence/spec/ledger.md.evid) cites the atomicity principle in
[`agents`](../evidence/AGENTS.md.evid). The journal implementation cites that specification,
and the [journal recovery tests](../evidence/crates/evidence-ledger/src/tests/journal_recovery.rs.evid)
cite the journal. In a fresh checkout, first restore the accepted production state with
`evidence update --offline`, then inspect the graph and its freshness.

```sh
evidence update --offline
evidence graph "MATCH (p:Evidence)-[:HAS_CLAIM]->(c:Claim)-[:CITES]->(s:Evidence) WHERE p.id = 'spec.ledger' RETURN c.id, s.id"
evidence status
```

Markdown headings and source line ranges keep citations focused on the supporting passages.
When wording changes or lines move, use `evidence status` to find affected claims. Check that
each selected passage still supports its claim, fix any outdated selectors, then run
`evidence update --offline --pin 'ID#CLAIM'`. Commit the definition edits with
the updated per-ID adoption references, immutable records and newly shared chunks. A matched pin records which versions
were reviewed. Citation evaluations have their own records and coverage can be inspected
with `evidence assess coverage --used spec/ --from evidence/crates`.

Before sharing, check a fresh copy without local keys. A pin can still match a
passage from an older snapshot that is no longer published. All pins in one record
must be shareable together to be readable without a key. If needed, review the
unchanged passages against the current public snapshots and pin them together.

### Generated evidence

The [standalone architecture diagram](../evidence/knowledge/architecture.mmd) is generated
from the Mermaid block in `AGENTS.md`. Its [production definition](../evidence/knowledge/architecture.mmd.evid)
records the extraction command and declares the `## Architecture` section of `agents` as
its input. `evidence update --offline knowledge.architecture` runs that command against the
captured input and records the result. A change outside the selected section leaves the
production current during an untargeted update.

The [Core decision rules](core-verification.md) link each required comparison to the
corresponding Lean theorems, Rust implementation and public API test through their
`.evid` claims. [The case table](../crates/evidence/tests/data/core-cases.tsv) is
generated from the executable definitions. A fresh measurement checks the adopted
table, the complete set of cases and the observed results independently of pinning.
