# Summary

You can now keep separate lines of work apart and bring them back together. Along the way,
you've seen how Evidence branches differ from Git's: an Evidence branch tracks a latest
version for each piece of knowledge rather than a single commit for the whole tree.
Switching rewrites only the knowledge that differs and never runs productions. Merging
works per ID and per part of the evidence file, so changes to different pieces of
knowledge or different fields combine automatically.

You've also seen what a merge *doesn't* do. It carries recorded results over instead of
rebuilding them, and it never revises written documents. Claims that depend on merged
knowledge become stale, leaving you with the familiar follow-up loop: check the status,
revise, and pin.

When two branches modify the same lines of a subject or the same field of an evidence
file, Evidence records a conflict for that single ID and part, blocking the branch until
you resolve it. You can resolve a conflict either by taking one side with
`evidence resolve ID --take`, or by writing both sides out with `evidence resolve ID`,
combining them, and recording the result—using `--pin` for a subject or a plain update for
an evidence file.

Finally, branches travel with records: `evidence push` publishes the current branch, and
`evidence update --branch NAME` fetches another one.
[Evidence on a Server](../server/index.md) shows how to run the shared peers that make
this convenient, and [Distributed Evidence](../distributed/index.md) explains how teams
organize their work around them. If you'd like to analyze the knowledge you've built so
far, continue with [Evidence Tools](../tools/index.md).
