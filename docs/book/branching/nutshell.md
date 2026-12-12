# Branches in a Nutshell

To understand branches in Evidence, start with what you already know about its history.
Every ID has its own chain of records, with each record pointing to its parent
([Viewing the History](../basics/viewing-history.md)), and each record also names the
branch it was recorded on. Until now, that's always been `main`, the branch every project
starts with:

```console
$ evidence branch
* main
```

## What a Branch Is

A branch is a named line of work through those histories. For each ID, the branch tracks a
latest version, and that version is what appears in your files when the branch is the
current one. Creating a branch copies nothing; the new branch starts out with the same
latest version as the current branch for every ID:

```console
$ evidence branch recount
$ evidence branch
* main
  recount
$ evidence log scores --branch recount
sha256:88bcdced727d revert  2026-11-28T07:21:38.937752Z    subject  sha256:3dc24f610960
sha256:3dc24f610960 pin  2026-11-28T07:20:42.57927Z    subject  sha256:26b8937a4cbb
…
```

`evidence branch NAME` creates the branch and prints nothing. The `*` marks the current
branch, which is still `main`—creating a branch doesn't switch to it. The history of
`scores` on `recount` matches `main`, record for record.

```mermaid
flowchart RL
    m(["main"]) -.-> r3
    rc(["recount"]) -.-> r3
    r3["scores<br/>sha256:88bcdced727d"] --> r2["sha256:3dc24f610960"] --> r1["…"]
```

*Figure: Right after `evidence branch recount`, both branches share the same latest version
of `scores` and every other ID.*

## Recording on a Branch

`evidence switch recount` makes `recount` the current branch. From then on, every record
you create—whether a pin, an adopted result, or a changed definition—is recorded on
`recount`. If you pin a new version of `scores` there, the two branches diverge for that
one ID:

```mermaid
flowchart RL
    rc(["recount"]) -.-> n["scores<br/>pin on recount"]
    n --> r3["sha256:88bcdced727d"]
    m(["main"]) -.-> r3
    r3 --> r2["…"]
```

*Figure: A pin on `recount` adds a record whose parent is the shared version, leaving
`main` unchanged.*

The update that follows also rebuilds `total`, `top`, and `card` on `recount`, so the
branch gets new versions of those IDs as well. Every other ID remains untouched and
shared.

## Switching Rewrites Your Files

Your files always reflect one branch at a time. `evidence switch NAME` writes the subject
and evidence file for every piece of knowledge whose latest version differs between the two
branches. Nothing is run—the content comes straight from the recorded versions. That's why
switching refuses to proceed while you have unrecorded edits, as it would otherwise
overwrite them.

Compare this with Git. A Git branch points to a commit, and that commit holds the entire
tree. An Evidence branch works more like a separate latest version per ID, so switching
only touches the knowledge that actually differs between branches.

## Merging Is per Knowledge and per Part

Merging brings another branch's versions into the current one. Evidence handles each ID
independently:

- If only one branch has new versions of an ID, the merge takes them.
- If both branches have new versions, Evidence compares them part by part. Each field of
  the evidence file is one part, and the subject is another. Parts changed on only one
  side are taken from that side, while a subject changed on both sides is merged line by
  line, much like a text merge in Git.
- Anything that can't be combined automatically becomes a *conflict* for that specific ID
  and part; Evidence records it and leaves it for you to resolve.

A merge writes `merge` records whose two parents are the latest versions from each branch:

```mermaid
flowchart RL
    mg["scores<br/>merge"] --> n["pin on recount"]
    mg --> r3["sha256:88bcdced727d"]
    m(["main"]) -.-> mg
    n --> r3
```

*Figure: After `evidence merge recount` on `main`, the latest version of `scores` on
`main` is a merge record with both lines as parents.*

A merge also brings over *results*. Produced knowledge rebuilt on the other branch arrives
with the results that branch adopted. Nothing is run again, and claims citing merged
knowledge become stale on the current branch just as they did on the other.

With that model in mind, the next section walks through the commands step by step.
