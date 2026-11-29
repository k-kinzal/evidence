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

Each section of the specification cites the parts of AGENTS.md it refines. Source code and tests
cite the sections of the specification they implement or verify, and tests also cite the code
they exercise. Code is selected by ranges of lines, so the source carries no annotations for
the sake of tracing. When lines move, the claims on them become stale, and `evidence status`
suggests where the pinned text now is. The README files and the documentation under
`docs/` cite the specification, the code, and the tests they describe. A change anywhere in this
chain makes everything resting on it stale, and `evidence status` shows what has to be reviewed.

Sections are cited by their headings, so renaming a heading breaks the citations that use it, and
`evidence status` reports each one. Which parts of the specification the code and tests cite is
shown by `evidence assess coverage --used spec/ --from evidence/crates`.
