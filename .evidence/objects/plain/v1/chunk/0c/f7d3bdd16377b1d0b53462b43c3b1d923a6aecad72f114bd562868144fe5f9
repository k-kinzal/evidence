# Basic Branching and Merging

Consider a realistic scenario. A late result has come in: a fifth player, Erin, scored 11
points in a match nobody recorded. If the result is confirmed, the scores, the total, the
top scorer, the score card, and the season summary will all change. Confirmation will take
a day, and other people need to keep working on the project in the meantime. In this
section, you'll do the work on a branch, keep `main` usable, and merge once the result is
confirmed.

## Working on a Branch

The `recount` branch from [Branches in a Nutshell](nutshell.md) already exists. Switch to
it:

```console
$ evidence switch recount
Switched to recount.
$ evidence branch
  main
* recount
```

Add Erin's row, pin the table, and update:

```sh
cat > data/scores.csv <<'EOF'
alice,9
bob,5
carol,7
dave,4
erin,11
EOF
```

```console
$ evidence update --pin scores
Pinned scores  0 claim(s)
$ evidence update
changed   top/rank  subject changed sha256:036783d15446  input `table` changed (sha256:b2e86e68b320 -> sha256:2885151e8532)
changed   total/sum  subject changed sha256:a4b2c5db1534  input `scores` changed (sha256:b2e86e68b320 -> sha256:2885151e8532)
changed   card/render  subject changed sha256:b9f7891735f9  upstream `total` changed in this run; upstream `top` changed in this run
Affected: summary
$ cat reports/card.txt
erin leads with a team total of 36.
```

This is the same update you saw in [Evidence Basics](../basics/index.md), with the same
consequences: Erin is the new leader, and the summary goes stale because its sources
changed:

```console
$ evidence status
stale    summary  reports/summary.md
  claim `total`: `total` changed since the pin
  claim `leader`: `top` changed since the pin
  #total `total` changed since the pin
  #leader `top` changed since the pin
```

Leave the summary as it is for now—you'll revise it after the merge, once the result is
confirmed. The branch already shows you the full effect of the change before anyone else
sees it.

## Switching Back

Meanwhile, someone asks for a change to the summary on `main`. Switch back:

```console
$ evidence switch main
Switched to main.
$ cat data/scores.csv reports/card.txt
alice,9
bob,5
carol,7
dave,4
alice leads with a team total of 25.
```

Your files are back to `main`: four players, with Alice in the lead. Evidence didn't run
any productions to get there; it simply wrote the versions recorded on `main`.

Now make the requested change so the summary specifies which season it covers:

```sh
sed -i.bak 's/This page summarizes the team scores./This page summarizes the team scores for the spring season./' reports/summary.md
rm reports/summary.md.bak
```

Before pinning it, try switching back to the branch:

```console
$ evidence switch recount
error: record or preserve local edits in reports/summary.md.evid
```

Switching would overwrite your unrecorded edit, so Evidence refuses (exit status 2). Pin
the edit first:

```console
$ evidence update --pin summary
Pinned summary  2 claim(s)
```

Because the edit is in the introduction, outside both claims, pinning it is safe: both
claims are still current against `main`'s total and top scorer.

## Merging

The next day, Erin's result is confirmed and it's time to merge the branch into `main`.
Because `evidence merge` merges *into* the current branch, make sure you're on `main`,
then run:

```console
$ evidence merge recount
$
```

A clean merge prints nothing and exits with status 0. Check the result:

```console
$ cat data/scores.csv reports/card.txt reports/summary.md
alice,9
bob,5
carol,7
dave,4
erin,11
erin leads with a team total of 36.
# Season summary

This page summarizes the team scores for the spring season.

## Total

The team scored 25 points.

## Leader

Alice scored the most points, 9.
```

The table and the card come from `recount`. The card wasn't rebuilt—the merge simply
brought over the result already adopted on that branch. Meanwhile, the summary kept
`main`'s new introduction because `recount` never touched it. Each ID was merged on its
own, taking whichever side changed it.

The history records the merge:

```console
$ evidence log scores
sha256:76f156429ee9 merge      subject  sha256:88bcdced727d sha256:fb63b9e6f16e
sha256:fb63b9e6f16e pin  2026-11-28T07:22:38.459432Z    subject  sha256:88bcdced727d
sha256:88bcdced727d revert  2026-11-28T07:21:38.937752Z    subject  sha256:3dc24f610960
…
```

The `merge` record has two parents: `sha256:88bcdced727d` is `main`'s previous version
(the last revert of the table from [Evidence Basics](../basics/index.md)), and
`sha256:fb63b9e6f16e` is Erin's pin on `recount`. Its parent is also
`sha256:88bcdced727d`, the version both branches shared. (Record IDs include the time a
record was made, so your hashes will differ, though the structure will be the same.)

## Finishing the Merge

The summary still describes the old scores, as `evidence status` confirms:

```console
$ evidence status
stale    summary  reports/summary.md
  claim `total`: `total` changed since the pin
  claim `leader`: `top` changed since the pin
  #total `total` changed since the pin
  #leader `top` changed since the pin
```

This is the part a merge can't do for you. The merged knowledge is consistent and every
produced result matches its inputs, but a human still needs to bring the prose up to date.
Rewrite the two sections:

```sh
cat > reports/summary.md <<'EOF'
# Season summary

This page summarizes the team scores for the spring season.

## Total

The team scored 36 points.

## Leader

Erin scored the most points, 11.
EOF
```

Erin's row is line 5 of the table, so update the `leader` claim's citation and note:

```toml
[[claims]]
id = "leader"
select = { heading = "## Leader" }
evidence = ["top", { ref = "scores", select = { lines = 5 } }]
note = "Line 5 of the scores is Erin's row."
```

Then pin:

```console
$ evidence update --pin summary
Pinned summary  2 claim(s)
$ evidence status
Everything is up to date.
```

The branch has done its job, so delete it:

```console
$ evidence branch -d recount
$ evidence branch
* main
```

Two takeaways from this section are worth keeping in mind: a merge combines recorded
versions without running productions or revising documents, and anything a merge leaves
stale shows up in `evidence status`. That makes post-merge follow-up the same loop you
already know: check the status, revise, and pin.
