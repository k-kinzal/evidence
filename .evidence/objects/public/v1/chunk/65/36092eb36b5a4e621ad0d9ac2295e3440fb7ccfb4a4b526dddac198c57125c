# Evidence Internals

This chapter looks beneath the commands. You can use Evidence for years without reading
it, but understanding how it stores data answers many practical questions: why a push can
never destroy anything, how tampering is detected, what a peer can and can't see, and
what happens if your laptop loses power mid-update.

At the bottom of Evidence sits the *ledger*: a data model of immutable records identified
by their content and linked to their predecessors. The ledger knows nothing about claims,
productions, or staleness. It handles only record structure and the connections between
records: identity, immutability, history, peer transfer, and confidentiality. Everything
Evidence does—recording a pin, adopting a production's result, or merging a branch—is
expressed as records in this model. Storage backends and transports exist only to carry
those records and could be swapped out without changing the model.

Despite the name, *ledger* doesn't imply consensus. There's no global ordering of records
and no central authority deciding which version is true. Each project keeps the records
it has seen and decides for itself which ones advance its history.

The chapter starts with the model and its guarantees in [The Ledger](ledger.md). The next
two sections cover the two kinds of stored data: [Objects](objects.md), which hold the
bytes of snapshots, and [Records](records.md), which describe versions.
[The Journal](journal.md) explains how several files are adopted atomically.
[Snapshot Encryption](encryption.md) shows how confidentiality follows the dependency
graph, and [Replay](replay.md) explains how someone holding a version's exact inputs can
still reopen an encrypted snapshot.

The examples follow a single project throughout: Ana's score table and its total, a
directory of score rounds, a large raw file, and private salary notes with both a
production and a written budget derived from them.
