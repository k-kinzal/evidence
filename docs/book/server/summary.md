# Summary

You now know how to set up and run a shared peer. Evidence reaches peers either through a
filesystem path or over TCP, using the same self-verifying records in both cases, with the
choice trading filesystem permissions against a daemon you run yourself. You can create a
bare peer, inspect its contents, mirror it into another peer, and serve it with
`evidence-daemon`—either read-only or with per-branch push rules and size limits.

You've also seen the boundaries of a server's role: it decides what it stores, but it
can't alter a record or force anyone to adopt one. The next chapter,
[Distributed Evidence](../distributed/index.md), builds on that foundation, showing how
teams arrange their peers, how contributors submit work, and how maintainers decide what
moves a project forward.
