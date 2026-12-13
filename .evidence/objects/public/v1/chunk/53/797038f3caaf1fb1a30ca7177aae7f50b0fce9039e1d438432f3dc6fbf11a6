# Summary

You now know how to handle everyday work in Evidence: creating or cloning a project,
describing knowledge in evidence files (as editable knowledge you pin or produced knowledge
Evidence builds), and writing documents whose claims cite other knowledge down to a single
line or section. You can also read `evidence status` and act on what it reports, browse
history, compare versions, revert to earlier ones, and exchange records with peers.

Along the way, you've met the ideas that the rest of the book builds on:

- Knowledge is recorded one ID at a time. Each ID has its own chain of records, and records
  are only ever added.
- Produced knowledge is rebuilt in dependency order whenever something it reads changes, and
  a production whose result doesn't change stops the change from spreading further.
- Written knowledge is never rebuilt automatically. Its claims are pinned against exact
  versions of what they cite, and Evidence flags a claim as stale whenever any of those
  versions, the claimed text, or the claim itself changes.
- Content is identified by its hash. The same content has the same identifier everywhere,
  which is how Evidence knows that a reverted table gives back the old results or that a
  clone received exactly what was recorded.
- Editable knowledge is encrypted and kept local unless you declare it shareable, and
  knowledge derived from it inherits that choice.

A few habits will save you trouble:

- Pin editable subjects when you finish an edit. `evidence status` doesn't show unrecorded
  edits, whereas `evidence diff ID` does.
- Run `evidence status` after editing an evidence file by hand, and fix any diagnostics it
  prints.
- Add a `[commands.<name>.verify]` check to commands that can fail silently, such as
  shell pipelines.
- Cite the narrowest part of a source that supports a claim.

So far, your project has had a single line of work. In [Branching](../branching/index.md),
you'll try out a change on a branch of its own and merge it back when it's ready.
