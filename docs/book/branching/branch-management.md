# Branch Management

You've now created, switched, merged, and deleted branches. This section gathers the
branch management commands in one place, highlights where they differ from Git, and shows
how branches travel between projects.

## Listing and Creating Branches

Run with no arguments, `evidence branch` lists local branches and marks the current one
with `*`. Given a name, it creates a new branch from the current one without switching to
it. At this point, your project still has `wording` from the previous section:

```console
$ evidence branch draft
$ evidence branch
  draft
* main
  wording
```

Branch names follow the same rules as evidence IDs: lowercase letters, digits, `.`, `_`,
and `-`, starting with a letter or digit. Both invalid names and names that already exist
are rejected with the same error:

```console
$ evidence branch "Bad Name"
error: invalid or existing branch `Bad Name`
```

To work on the new branch, switch to it with `evidence switch draft`.

## Looking at Other Branches

You don't have to switch to a branch to inspect it. `evidence log` accepts `--branch` to
view one other branch and `--all` to view every branch together. Suppose you switch to
`draft`, add a sixth player (`frank,2`), pin the table, and switch back to `main`:

```console
$ evidence log scores --branch draft
sha256:cb6d0af167f5 pin  2026-11-28T08:29:59.373399Z    subject  sha256:76f156429ee9
sha256:76f156429ee9 merge      subject  sha256:88bcdced727d sha256:fb63b9e6f16e
…
$ evidence log scores --all
sha256:cb6d0af167f5 pin  2026-11-28T08:29:59.373399Z    subject  sha256:76f156429ee9
sha256:76f156429ee9 merge      subject  sha256:88bcdced727d sha256:fb63b9e6f16e
…
```

To inspect the actual difference, pass the version to `evidence diff`, just as you would
for a version on your current branch:

```console
$ evidence diff scores@cb6d0af167f5
--- a/data/scores.csv.evid
+++ b/data/scores.csv.evid
@@ -6,1 +5,0 @@
-frank,2
```

## Deleting Branches

`evidence branch -d NAME` deletes a branch. You can't delete `main` or the branch you're
currently on; both are rejected with the same error:

```console
$ evidence branch -d main
error: cannot delete local branch `main`
```

Frank's row on `draft` was just an experiment, so delete the branch without merging it:

```console
$ evidence branch -d draft
```

Deleting a branch removes only its name. The records themselves remain intact because
Evidence never erases records: `evidence log scores --all` still lists Frank's pin, and
`evidence revert scores@cb6d0af167f5` can still bring that version back onto the current
branch. Doing that for every ID a branch touched is tedious, though, so before deleting a
branch, either merge it or check with `evidence log --branch NAME ID` that nothing on it is
still needed.

## Branches and Peers

Because every record names its branch, branches travel along with records between
projects. To see how this works, you'll need a peer and a second copy of the project. Your
`scores` project has no peer configured after
[Working with Peers](../basics/working-with-peers.md), so create a new bare peer,
`share.evidence`, next to the project, push `main` to it, and clone it into
`scores-review`:

```console
$ evidence init --bare ../share.evidence
Initialized evidence project in /home/you/share.evidence
$ evidence config set --local remote.share.url ../share.evidence
Set remote.share.url in /home/you/scores/.evidence/config.local.toml
$ evidence push share
Sent 52 record(s) and 58 object part(s).
$ cd ..
$ evidence clone share.evidence scores-review
Cloned evidence project in /home/you/scores-review
Received 52 record(s).
restored  card
restored  scores
restored  summary
restored  top
restored  total
```

Your counts may differ depending on how many records your project has accumulated.

`evidence push` sends only the records of your *current* branch. To publish another
branch, switch to it and push. Back in `scores`, start a branch that adds a section on the
lowest scorer to the summary:

```console
$ cd scores
$ evidence branch lowest
$ evidence switch lowest
Switched to lowest.
```

Append this to `reports/summary.md`:

```markdown

## Lowest

Dave scored the fewest points, 4.
```

```console
$ evidence update --pin summary
Pinned summary  2 claim(s)
$ evidence push share
Sent 1 record(s) and 2 object part(s).
```

On the receiving side, `evidence update` fetches and applies only the current branch. To
fetch another branch, pass its name with `--branch`. The branch appears locally, but your
working files don't change because only the current branch is applied:

```console
$ cd ../scores-review
$ evidence branch
* main
  recount
  wording
$ evidence update --branch lowest
Received 1 record(s).
$ evidence branch
  lowest
* main
  recount
  wording
$ tail -3 reports/summary.md
## Leader

Erin scored the most points, 11.
```

The clone also lists `recount` and `wording`. Even though you deleted `recount` in your
own project, its records became part of `main` when you merged it, so any peer that
receives `main` learns about that branch too. Branch deletion is local to your project.

From here, a fetched branch works just like one you created yourself. You can inspect it
with `evidence log --branch lowest scores`, merge it, or switch to it:

```console
$ evidence switch lowest
Switched to lowest.
$ tail -3 reports/summary.md
## Lowest

Dave scored the fewest points, 4.
```

The rest of the book doesn't use the lowest-scorer section or the extra peer, so clean up
in `scores`: switch back to `main`, delete the branch, and remove the peer. Because there
is no command to remove a peer, delete the `[remote.share]` table from
`.evidence/config.local.toml`, just as you did for `origin` in
[Working with Peers](../basics/working-with-peers.md):

```console
$ cd ../scores
$ evidence switch main
Switched to main.
$ evidence branch -d lowest
$ evidence config list
$ evidence status
Everything is up to date.
```

`evidence config list` prints nothing because no settings remain. You can now delete the
`share.evidence` and `scores-review` directories.

When several people can push to a peer, you may want to control who can advance a branch.
The `branch.NAME.remote` setting restricts which peer `main` (or any other branch) accepts
new versions from; [Maintaining a Project](../distributed/maintaining.md) explains how to
use it.

## Working with Branches

Because branches cost nothing to create and merge independently per piece of knowledge, a
few simple habits go a long way:

- **One question per branch.** A branch for "Erin's result" or "the spring rewrite" is
  easy to review, merge, and delete; a branch that bundles unrelated changes isn't.
- **Merge, then follow the status.** A merge never revises documents. Plan on a round of
  revising and pinning right after merging, as in
  [Basic Branching and Merging](basic-branching-and-merging.md).
- **Resolve conflicts immediately.** Handle them right after the merge that reports them,
  on the same branch. See [Resolving Conflicts](resolving-conflicts.md).
- **Delete what you've merged.** Keep your branch list short enough that you always know
  what each branch is for.
