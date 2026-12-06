# Contributing to a Project

This section takes the contributor's side. You'll follow Ana and Ben through the
centralized workflow: both edit the same table at the same time, both push, and Evidence
integrates their work—first automatically and then through a conflict. At the end, you'll
see how contributing changes when a project accepts only topic branches.

## The Model: Concurrent Versions Are Normal

Each evidence ID has its own history: a chain of records where every record names its
parent. When two people record a new version of the same ID starting from the same
parent, the history forks. There are now two *heads*—two versions with no successor.

In Git, a fork like that on a shared branch is something you have to fix before pushing.
In Evidence, it's an ordinary state. Both records can be pushed, and both are kept.
Whoever updates next resolves the fork in their own project by writing one more record
with two parents:

- A **merge** record, when the two versions can be combined automatically—for example,
  because they changed different lines of a text subject.
- A **conflict** record, when they can't. The conflict record names both versions and
  what couldn't be combined, and it blocks that ID (and everything depending on it) until
  someone records a resolution.

```mermaid
flowchart RL
  m["merge"] --> b["Ben: bob,7"]
  m --> a["Ana: carol,6"]
  b --> v1["first version"]
  a --> v1
```

*Figure: Two concurrent versions of `scores` and the merge that joins them. Arrows point
from a record to its parents.*

Because the integration is itself a record, it's shared like any other. Once one person
has merged, everyone else's update simply adopts the merge.

## The Project

Ana created the project with two subjects: a table and a summary that cites it:

```sh
cat > data/scores.csv <<'EOF'
alice,3
bob,5
carol,2
EOF

cat > data/scores.csv.evid <<'EOF'
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "scores"
visibility = "public"

[meta]
title = "Team scores"
EOF

cat > reports/summary.md <<'EOF'
# Summary

Bob leads the team with 5 points.
EOF

cat > reports/summary.md.evid <<'EOF'
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "summary"
visibility = "public"

[evidence]
id = "leader"
at = "heading:# Summary"
from = "scores"
EOF
```

She pinned both and pushed to a bare peer `shared`, and Ben cloned it:

```console
$ evidence clone shared ben
Cloned evidence project in /path/to/ben
Received 2 record(s).
restored  scores
restored  summary
```

## Two Edits at Once

Ben corrects Bob's score and records it. At the same time, Ana corrects Carol's and
pushes:

```console
ben$ sed -i '' 's/^bob,5$/bob,7/' data/scores.csv
ben$ evidence update --pin scores
Pinned scores  0 claim(s)
```

```console
ana$ sed -i '' 's/^carol,2$/carol,6/' data/scores.csv
ana$ evidence update --pin scores
Pinned scores  0 claim(s)
ana$ evidence push
Sent 1 record(s) and 2 object part(s).
```

Now Ben pushes. Ana's version is already on the peer, but that doesn't matter:

```console
ben$ evidence push
Sent 1 record(s) and 2 object part(s).
```

The peer now holds two heads for `scores`. Ben's own history doesn't know about Ana's
version yet:

```console
ben$ evidence log scores
sha256:40babdbe9756 pin  2026-11-28T07:06:36.002012Z    subject  sha256:9339f07b3498
sha256:9339f07b3498 pin  2026-11-28T07:06:35.160243Z    +$schema +id +meta.title +visibility subject
```

## Integrating: A Merge

Ben updates:

```console
ben$ evidence update
Received 1 record(s).
restored  scores
ben$ cat data/scores.csv
alice,3
bob,7
carol,6
ben$ evidence log scores
sha256:338d9d2585ab merge      subject  sha256:40babdbe9756 sha256:a10cbe51354d
sha256:a10cbe51354d pin  2026-11-28T07:06:36.354771Z    subject  sha256:9339f07b3498
sha256:40babdbe9756 pin  2026-11-28T07:06:36.002012Z    subject  sha256:9339f07b3498
sha256:9339f07b3498 pin  2026-11-28T07:06:35.160243Z    +$schema +id +meta.title +visibility subject
```

The update fetched Ana's record (`a10cbe51354d`) and found that `scores` now had two
heads with a common parent (`9339f07b3498`). Because the two versions changed different
lines, Evidence combined them and recorded a `merge` whose parents are both heads. It
then wrote the merged table to `data/scores.csv`, producing the `restored` line.

## Knowledge That Depends on the Change

The table changed, and the summary cites it. `evidence status` flags the dependency:

```console
ben$ evidence status
stale    summary  reports/summary.md
  claim `leader`: `scores` changed since the pin
  #leader `scores` changed since the pin
```

This is the part of collaboration that source control can't do for you. The summary's
claim was pinned against the old table; now that the table has changed, Evidence flags the
claim for review. Ben checks the summary, updates the number, and pins it:

```console
ben$ printf '# Summary\n\nBob leads the team with 7 points.\n' > reports/summary.md
ben$ evidence update --pin summary
Pinned summary  1 claim(s)
ben$ evidence status
Everything is up to date.
ben$ evidence push
Sent 2 record(s) and 4 object part(s).
```

The push sent both the merge record and the new summary. When Ana updates, she doesn't
merge again: the merge record already joins her version and Ben's, so her project simply
adopts it:

```console
ana$ evidence update
Received 3 record(s).
restored  scores
restored  summary
ana$ cat reports/summary.md
# Summary

Bob leads the team with 7 points.
```

## Integrating: A Conflict

Now both of them change the same line. Ben sets Alice's score to 4, Ana sets it to 9, and
both record and push as before:

```console
ben$ sed -i '' 's/^alice,3$/alice,4/' data/scores.csv
ben$ evidence update --pin scores
Pinned scores  0 claim(s)
```

```console
ana$ sed -i '' 's/^alice,3$/alice,9/' data/scores.csv
ana$ evidence update --pin scores
Pinned scores  0 claim(s)
ana$ evidence push
Sent 1 record(s) and 2 object part(s).
```

```console
ben$ evidence push
Sent 1 record(s) and 2 object part(s).
ben$ evidence update
Received 1 record(s).
conflict  scores  unresolved subject
```

The update exits with status `1`. Look at the history:

```console
ben$ evidence log scores
sha256:4907ae12959b conflict      subject  sha256:a9f61dd6a42a sha256:ce58701788a2
sha256:ce58701788a2 pin  2026-11-28T07:06:38.705636Z    subject  sha256:338d9d2585ab
sha256:a9f61dd6a42a pin  2026-11-28T07:06:38.456525Z    subject  sha256:338d9d2585ab
...
```

```mermaid
flowchart RL
  c["conflict (unresolved: subject)"] --> b["Ben: alice,4"]
  c --> a["Ana: alice,9"]
  b --> m["merge"]
  a --> m
```

*Figure: A conflict record joins the two versions but records that the subject could not
be combined.*

Evidence didn't discard either version. It recorded a `conflict` whose parents are both
versions, and left Ben's file untouched with his own version. `evidence status` lists the
conflict alongside the stale summary:

```console
ben$ evidence status
stale    summary  reports/summary.md
  claim `leader`: `scores` changed since the pin
  #leader `scores` changed since the pin
conflict  scores  unresolved concurrent versions
```

Until the conflict is resolved, nothing that depends on `scores` is updated from it.

## Resolving the Conflict

There are two ways to resolve a conflict. If one side is simply right, take it with
`--take`. It accepts `ours`, `theirs`, or the ID of one of the conflicting versions, and
records the resolution right away:

```console
$ evidence resolve scores --take theirs
Resolved scores at sha256:9d485f6353b4.
```

If you need to combine the two by hand, write conflict markers to the file:

```console
ben$ evidence resolve scores
Wrote conflict markers for scores.
ben$ cat data/scores.csv
<<<<<<< evidence sha256:a9f61dd6a42a
alice,4
bob,7
carol,6

>>>>>>>
<<<<<<< evidence sha256:ce58701788a2
alice,9
bob,7
carol,6

>>>>>>>
```

Each block holds one complete version, labeled with its record ID. Ben checks with Ana,
learns that 9 is right, writes the final table, and pins it:

```console
ben$ printf 'alice,9\nbob,7\ncarol,6\n' > data/scores.csv
ben$ evidence update --pin scores
Pinned scores  0 claim(s)
ben$ evidence log scores
sha256:de12186303ad resolve  2026-11-28T07:06:39.740828Z    subject  sha256:4907ae12959b
sha256:4907ae12959b conflict      subject  sha256:a9f61dd6a42a sha256:ce58701788a2
...
ben$ evidence push
Sent 2 record(s) and 0 object part(s).
```

The pin became a `resolve` record whose parent is the conflict. The push sent the conflict
and the resolution, but no objects: the resolved table is byte-for-byte identical to Ana's
version, which the peer already had. Pinning refuses any file that still contains conflict
markers, so you can't record a half-finished resolution by accident.

The summary is still stale, since Alice now leads. That's a job for whoever knows the
summary best; the status line will remind everyone until it's done.
[Resolving Conflicts](../branching/resolving-conflicts.md) covers conflicts in evidence
files and other cases in more detail.

## Contributing to a Project That Reviews Changes

Some projects don't let contributors write to `main` at all. In the integration-manager
workflow, the shared peer's daemon accepts topic branches only, and a maintainer merges
them. Carol works on such a project. She clones it over TCP and creates a branch before
changing anything:

```console
carol$ evidence clone tcp://127.0.0.1:47571 carol
Cloned evidence project in /path/to/carol
Received 10 record(s).
restored  scores
restored  summary
carol$ evidence branch add-dave
carol$ evidence switch add-dave
Switched to add-dave.
carol$ echo "dave,4" >> data/scores.csv
carol$ evidence update --pin scores
Pinned scores  0 claim(s)
carol$ evidence push
Sent 1 record(s) and 2 object part(s).
```

The order matters. A push includes the earlier versions a branch descends from. If Carol
had pinned on `main` first and branched afterward, her `main` record would be part of the
branch's history, the push would include it, and the daemon would refuse it:

```text
error: peer: push to branch main from 127.0.0.1 is denied
```

Branch first, then record. Once the branch is pushed, let the maintainer know its name.
The next section picks up from there.
