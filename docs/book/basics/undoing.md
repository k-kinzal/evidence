# Undoing Things

At some point, you'll want to take something back—an edit you haven't recorded, a version
you pinned too early, or a change that turned out to be wrong. This section shows how to do
that and where Evidence differs from Git.

## Nothing Is Erased

As you saw in [Viewing the History](viewing-history.md), Evidence only ever adds records,
and the same holds for undoing changes. There's no command that removes a version or rewinds
history to an earlier point the way `git reset` does. To go back, you record a *new* version
whose content matches an earlier one. Evidence calls this a *revert*.

```mermaid
flowchart RL
    r["sha256:88bcdced727d<br/>revert<br/>(content of 26b8937a4cbb)"] --> c["sha256:3dc24f610960<br/>pin: bob,12"]
    c --> b["sha256:26b8937a4cbb<br/>pin: bob,5"]
    b --> a["…"]
```

*Figure: A revert is a new record at the head of the history. The version it undoes is
still there, so you can always look at it or go back to it again.*

This is similar to `git revert`, except a revert in Evidence restores an entire version of
one piece of knowledge rather than inverting a diff. Because the old version stays in
history, an undo can itself be undone—and because a revert is an ordinary record, it shares
with peers just like any other.

## Discarding Edits You Have Not Recorded

Suppose you start adding a new player to the table, then change your mind:

```console
$ echo "erin,3" >> data/scores.csv
$ evidence diff scores
--- a/data/scores.csv.evid
+++ b/data/scores.csv.evid
@@ -4,0 +5,1 @@
+erin,3
```

Evidence has no dedicated "discard" command. If your project lives in a Git repository, you
can use Git for this. Within Evidence itself, you can restore the recorded version by
deleting the file and letting `evidence update` put it back:

```console
$ rm data/scores.csv
$ evidence update
restored  scores
$ cat data/scores.csv
alice,9
bob,12
carol,7
dave,4
```

This works because the pinned version's content is stored in `.evidence/`. Between `rm` and
`evidence update`, status reports the table as `missing` and the summary's citation of
line 2 as `broken`; both clear as soon as the file is restored.

Be careful: the deleted edit is gone for good because it was never recorded. If you might
want an edit later, pin it first—you can always revert afterward.

## Going Back to an Earlier Version

Bob's 12 points turned out to be a misunderstanding—the team had counted a bonus round. To
undo the last pin, revert `scores`:

```console
$ evidence revert scores
Recorded sha256:88bcdced727d for scores.
$ cat data/scores.csv
alice,9
bob,5
carol,7
dave,4
```

`evidence revert ID` restores the version before the current one and prints the identifier
of the new record. Evidence updates the file on disk, and the history now has a `revert`
record at the top:

```console
$ evidence log scores
sha256:88bcdced727d revert  2026-11-28T07:21:38.937752Z    subject  sha256:3dc24f610960
sha256:3dc24f610960 pin  2026-11-28T07:20:42.57927Z    subject  sha256:26b8937a4cbb
…
```

A revert is a change like any other, so everything that depends on the table is now out
of date:

```console
$ evidence status
stale    summary  reports/summary.md
  claim `leader`: `scores#lines=2` changed since the pin
  #leader `scores#lines=2` changed since the pin
stale    top  reports/top.txt
  rank: input `table` changed (sha256:199ff20c1f25 -> sha256:b2e86e68b320)
stale    total  reports/total.txt
  sum: input `scores` changed (sha256:199ff20c1f25 -> sha256:b2e86e68b320)
$ evidence update
changed   top/rank  subject changed sha256:f87165e305b0  input `table` changed (sha256:199ff20c1f25 -> sha256:b2e86e68b320)
changed   total/sum  subject changed sha256:64aeb9975f23  input `scores` changed (sha256:199ff20c1f25 -> sha256:b2e86e68b320)
changed   card/render  subject changed sha256:c3cc4f996727  upstream `total` changed in this run; upstream `top` changed in this run
Affected: summary
```

Notice the identifiers in that output: `top` is back at `sha256:f87165e305b0`, `total` at
`sha256:64aeb9975f23`, and `card` at `sha256:c3cc4f996727`—the exact versions they had before
Bob's correction. The same input yields the same result, and the same result yields the same
identifier.

### Reverting to a Specific Version

The summary still states that Bob leads with 32 points, which is now wrong again. Rather
than rewriting it, you can restore the first version you pinned—25 points, with Alice
leading—by naming it with `ID@VERSION`. It's the oldest version in `evidence log summary`:

```console
$ evidence revert summary@89f859f54408
Recorded sha256:8ed42d52358d for summary.
$ cat reports/summary.md
# Season summary

This page summarizes the team scores.

## Total

The team scored 25 points.

## Leader

Alice scored the most points, 9.
$ evidence status
Everything is up to date.
```

A revert restores the entire version: the subject, the evidence file, and the pins. The
evidence file is back to the `## Leader` heading and the citation of line 1, and the pins
match the total of 25 and Alice as top scorer. Because those are the current versions again,
nothing is stale—Evidence didn't have to take your word for it; it verified the identifiers.

## Reverting Produced Knowledge

You can revert a produced pair too, though think carefully about what you want first. A
revert restores the old result while leaving its inputs unchanged. Here's what happens if
you revert `total` right now:

```console
$ evidence revert total
Recorded sha256:1c7c4bb8fc9c for total.
$ cat reports/total.txt
32
$ evidence status
stale    card  reports/card.txt
  render: input `total` changed (sha256:64aeb9975f23 -> sha256:2115cdb6bfcf)
stale    summary  reports/summary.md
  claim `total`: `total` changed since the pin
  #total `total` changed since the pin
stale    total  reports/total.txt
  sum: input `scores` changed (sha256:199ff20c1f25 -> sha256:b2e86e68b320)
```

Because the restored total of 32 was computed from a different version of the table, `total`
is immediately stale, and the next `evidence update` simply computes 25 again. To change a
produced result, change what it's produced from (its inputs or its production) and revert
*those* if needed. For the rest of the chapter, assume you didn't run this command.

## Removing Knowledge

To remove a pair from the project, delete its evidence file. The next `evidence update`
records the removal as a `define` record with every field removed:

```console
$ rm reports/card.txt.evid
$ evidence update
Everything is up to date.
$ evidence log card
sha256:6f51438ec7d0 define  2026-11-28T07:35:38.007507Z    -id -productions.render.inputs.top -productions.render.inputs.total -productions.render.name -productions.render.run -productions.render.writes -version subject  sha256:ddd3561bf0a9
```

Evidence doesn't delete the subject, `reports/card.txt`—it simply becomes an ordinary
untracked file that you can delete yourself if you don't need it. If anything still refers
to the removed ID, status reports that reference as `broken`.

To bring a removed pair back, restore its evidence file (from Git or your own copy). The
pair returns as a new version on top of the removal:

```console
$ evidence status
stale    card  reports/card.txt
  render: never run; run `evidence update`
$ evidence update
changed   card/render  subject changed sha256:c3cc4f996727  never run; run `evidence update`
```

## When a Revert Is Refused

Because `evidence revert` overwrites your files, it refuses to run if the pair has
unrecorded edits:

```console
$ echo "carol,8" >> data/scores.csv
$ evidence revert scores
error: record or preserve local edits in data/scores.csv.evid
```

Pin the edit if you want to keep it—or discard it as shown earlier—and run `evidence revert`
again. `evidence switch`, which you'll meet in [Branching](../branching/index.md), refuses
in the same situation for the same reason.

You can now take back anything you've recorded. The last step in this chapter is sharing
your work with other people.
