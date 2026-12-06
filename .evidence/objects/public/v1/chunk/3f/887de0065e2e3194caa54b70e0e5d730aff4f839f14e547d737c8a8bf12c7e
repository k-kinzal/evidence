# Evidence knowledge graph design

## Research

Reviewed on 2026-11-30.

- RDF uses a directed statement model with subject, predicate, and object. RDF 1.2's
  Candidate Recommendation Draft adds ways to annotate individual triples. OWL 2
  formalizes vocabulary and entailment. SKOS provides preferred and alternate labels.
  Here a statement has a stable ID and an evidence claim of its own. Class inheritance
  is used when checking predicates. Alternate labels aid retrieval without merging
  entities automatically. [RDF 1.2](https://www.w3.org/TR/rdf12-concepts/),
  [OWL 2](https://www.w3.org/TR/owl2-overview/),
  [SKOS](https://www.w3.org/TR/skos-reference/)
- SHACL validates whether a graph meets a shape. The SHACL 1.2 Core working draft
  continues that line. Evidence's JSON Schema validates the document shape, and the
  extension validates links, class hierarchy, predicate domains and ranges, and dates.
  [SHACL Recommendation](https://www.w3.org/TR/shacl/),
  [SHACL 1.2 Core](https://www.w3.org/TR/shacl-core/)
- PROV-O distinguishes entities, activities, and agents. The equivalent records here
  are the exact Evidence subject and input snapshots, the production and its run, and
  the record's author where known. The graph's claims use Evidence references and
  selectors so provenance stays connected to freshness and review.
  [PROV-O](https://www.w3.org/TR/prov-o/)
- Foundation Capital describes context graphs as connected decision traces that preserve
  which facts, policies, exceptions, and precedents were used. The extension records
  source-backed outcomes and documented rationale. Projects can use predicates for
  alternatives, policies, approvers, precedents, and affected entities. Evidence's
  dependencies surface drift in a trace's grounds.
  Recent work on dependency-aware context graphs finds that traces can omit
  alternatives or context needed for a later revision. Capture those grounds as
  explicit sources when they form part of a decision.
  [Context graphs](https://foundationcapital.com/ideas/context-graphs-ais-trillion-dollar-opportunity),
  [Dependency-aware context graphs](https://arxiv.org/abs/2611.19859)
- Graphiti distinguishes when a fact held from when it was recorded. The extension
  uses domain dates for graph filtering and the Ledger's causal history for version
  order. Microsoft GraphRAG local search combines nearby graph context with excerpts.
  This extension uses ID and alias search, bounded traversal, and Evidence-selected
  excerpts. [Zep / Graphiti](https://arxiv.org/abs/2501.13956),
  [GraphRAG local search](https://microsoft.github.io/graphrag/query/local_search/)

## Record boundaries

The semantic graph answers questions like “what does the Ledger provide?” An Evidence
claim selects the part of the JSON asserting the answer and points to its grounds. A
semantic edge can freely point in either direction, including cycles. Its claim links
the assertion to source records whose updates affect its freshness. Evidence resolves
references, snapshots, pin health, and history. The extension stores no independent
history or index.

JSON object keys anchor claims when entities and statements are reordered. The ontology
is copied from a declared input into generated graphs to preserve the vocabulary used
by earlier versions. The format is a small directed graph over Evidence JSON subjects.
Its class constraints and alias lookup are defined locally. RDF exchange, OWL
entailment, SHACL execution, and vector indexing are outside this implementation.

## Execution and publication

The generator reads the captured public versions identified by Core's run context, and
limits model input to the declared source selections. The generated graph (including
item-level citations referencing the command's declared inputs) is written to `{output}`
in the production staging area. A successful result still passes Core's schema,
verification, and adoption checks. Use the active command definition and its recorded
input snapshots to trace the generation method. Record explicit model and CLI versions
when they matter to the experiment.

Retrieval serves the current public graph selected by Core. Status states whether its
citations resolve and still agree with their pins. Source excerpts come from pinned
public snapshots. A reader can distinguish a resolvable current source from an earlier
pin when the source has changed. Availability of a quote is not evidence of semantic
correctness. Use Evidence's assessment workflow where semantic verification is needed.

## Validation experiment

The repository's graph covers Core and Ledger, citations, schema checks, atomic adoption,
and reconciliation. The dated decisions are grounded in explicit commit records. The
integration test uses executable provider fixtures to run through Core and `reconciled`.
It checks selective citation grounding, regeneration on input changes, refusal to pass
confidential snapshots to a model CLI, and preservation of a prior graph when the
replacement fails validation.
