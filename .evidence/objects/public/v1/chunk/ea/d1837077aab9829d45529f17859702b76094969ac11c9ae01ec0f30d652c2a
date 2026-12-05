# Evidence on a Server

You can collaborate with Evidence without any server at all. Any project can fetch from
any other project it can reach, and every working copy keeps the full set of records it
has seen. In practice, though, teams usually want a single place that's always available:
your laptop isn't online at 2 a.m. when a colleague in another time zone wants your latest
scores, and pointing five people at each other's working copies quickly gets confusing.

The usual answer is the same as in Git: set up an intermediate peer that everyone can
reach, push to it, and fetch from it. That peer is normally *bare*—it holds records and
the objects other projects need to restore subjects, and nothing else. Nobody edits files
directly in it, so nothing there can get in the way of incoming records.

Keep one principle in mind throughout this chapter: a server in Evidence is a convenience,
not an authority. Every record carries its own content-hashed identity, and every project
verifies records when it receives them. Whoever runs the server can decide what to accept,
but they can't alter a record without the change being detected, and they can't force
anyone else's project to adopt a version it doesn't want.

This chapter starts by comparing the two ways to reach a peer in
[The Protocols](protocols.md). Next, [Bare Peers](bare-peers.md) shows how to create a
shared peer, what lives inside it, and how to mirror one peer into another. Finally,
[The Daemon](daemon.md) covers serving a peer over TCP and controlling who can push to
each branch. The examples use a small project similar to the one in
[Working with Peers](../basics/working-with-peers.md): a scores table (`data/scores.csv`)
and a written summary that cites it. Ana owns the project, and the shared peer lives in
`srv/scores`.
