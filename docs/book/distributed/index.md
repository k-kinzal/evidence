# Distributed Evidence

With a shared peer in place, you can start thinking about how a team works together.
Evidence is distributed in the same sense as Git: each participant keeps a full set of the
records they've seen, can record new versions without asking anyone, and can act as both a
consumer of other people's peers and a peer for others. That opens up several ways to
organize a team, from a single shared peer that everyone pushes to, to a maintainer who
decides what reaches the main line.

Two properties keep all of these workflows safe. First, a transfer only adds
records—nothing anyone sends can overwrite or delete your history. Second, the receiving
project decides what to adopt. Pushing a record to a peer makes it available, but it
doesn't force anyone to use it. Where Git asks you to merge before you push, Evidence
accepts both versions and lets the next update integrate them, recording either a merge or
a conflict.

There is one important difference from source control. Some of what a project knows comes
from outside through *acquisitions*: downloads, queries, and exports. Those bytes never
travel between peers. Instead, each participant runs the acquisition with their own access,
and the project records what came back. The last section of this chapter explains what that
means and how to make acquired data reproducible for everyone.

This chapter starts with the shapes a team can take in
[Distributed Workflows](workflows.md). [Contributing to a Project](contributing.md)
follows two people editing the same table at the same time, walking through both an
automatic merge and a conflict. [Maintaining a Project](maintaining.md) takes the other
side: receiving a contributor's branch, reviewing and merging it, and controlling which
peer can advance the main line. [Acquisitions and Reconstruction](acquisitions.md) covers
external data.

The running example is a small team project: a table of scores (`data/scores.csv`) and a
written summary (`reports/summary.md`) whose claim cites the table. Ana created the
project, and Ben and Carol work on clones of it.
