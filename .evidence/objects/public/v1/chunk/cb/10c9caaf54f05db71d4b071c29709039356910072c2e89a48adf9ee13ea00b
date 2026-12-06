# Working with Peers

So far, you've worked in a single project directory. To collaborate with anyone else, you
need to exchange what you've recorded. In Evidence, you do that with *peers*: other Evidence
projects whose records you fetch and to which you push your own.

This section covers the everyday workflow: setting up a peer, viewing configured peers,
adding and removing them, sending your recorded versions, receiving other people's work, and
working while a peer is out of reach. Running your own shared peer is covered in
[Evidence on a Server](../server/index.md), and team setups are covered in
[Distributed Evidence](../distributed/index.md).

You'll share your `scores` project once, then practice collaborating between two clones of
it—`scores-ana` and `scores-ben`—playing both teammates yourself. That keeps your original
`scores` project in the exact state Basics left it for the next chapters: nothing in this
section records a new version in `scores`.

## What a Peer Exchanges

Before running any commands, it helps to know what actually travels between projects.

Every time you pin an editable subject—or `evidence update` adopts the result of a
production—Evidence writes a *record*: an immutable description of that version of one
evidence ID. A record contains the evidence file's text, the IDs the version depends on,
the record before it (its *parent*), and how the accepted subject can be restored. The
bytes of the subject itself are stored separately as *objects*.

Exchanging with a peer means copying records and the objects they need. Two properties shape
everything in this section:

- **A transfer only adds.** Because records are identified by a hash of their content and
  never change, sending a record can't overwrite anything on the other side. There's no
  "force push" in Evidence, because there's nothing to force.
- **The receiver decides.** Receiving a record doesn't change your files by itself. An
  update inspects what arrived and applies the versions that follow from yours, integrating
  concurrent versions where needed.

If you're familiar with Git, this feels close to `git fetch` followed by a merge, with one
important difference: there's no project-wide commit. Each evidence ID has its own history,
so a peer can send you a new version of the scores table without touching anything else.

```mermaid
flowchart LR
  subgraph ana["scores-ana"]
    a1["scores v2"] --> a0["scores v1"]
  end
  subgraph hub["hub.evidence (bare peer)"]
    s1["scores v2"] --> s0["scores v1"]
  end
  subgraph ben["scores-ben"]
    b0["scores v1"]
  end
  ana -- "evidence push" --> hub
  hub -- "evidence update" --> ben
```

*Figure: Records flow from one project to a peer and on to another. Arrows inside a
project point from a version to its parent.*

## Setting Up a Shared Peer

[Getting an Evidence Project](getting-a-project.md) previewed how to share the project
you've now built—now do it for real. In the directory above `scores`, create a *bare peer*
(a project that holds records and objects, but no working files). Then, from inside
`scores`, configure it as `origin` and push to it:

```console
$ evidence init --bare hub.evidence
Initialized evidence project in /home/you/hub.evidence
$ cd scores
$ evidence config set --local remote.origin.url ../hub.evidence
Set remote.origin.url in /home/you/scores/.evidence/config.local.toml
$ evidence push origin
Sent 33 record(s) and 40 object part(s).
```

Configuring a peer and pushing to it write no records in your project; they only copy what
you already have. Next, create the two teammates' copies alongside it:

```console
$ cd ..
$ evidence clone hub.evidence scores-ana
Cloned evidence project in /home/you/scores-ana
Received 33 record(s).
restored  card
restored  scores
restored  summary
restored  top
restored  total
$ evidence clone hub.evidence scores-ben
Cloned evidence project in /home/you/scores-ben
Received 33 record(s).
restored  card
restored  scores
restored  summary
restored  top
restored  total
```

`restored` means Evidence wrote the accepted version of each subject from the peer's
objects. Nothing had to run—each clone holds the exact bytes your project adopted.

```mermaid
flowchart TB
  scores["scores (yours, unchanged from here on)"] -- "push once" --> hub[("hub.evidence")]
  hub <--> ana["scores-ana"]
  hub <--> ben["scores-ben"]
```

*Figure: The setup for this section. Ana and Ben exchange through `hub.evidence`; your
`scores` project only sends.*

## Showing Your Peers

Evidence has no separate `remote` command: a peer is simply a configuration entry,
`remote.<name>.url`. To see which peers a project knows about, list its configuration:

```console
$ cd scores
$ evidence config list --show-origin
remote.origin.url = "../hub.evidence"  # local (/home/you/scores/.evidence/config.local.toml)
$ evidence config get remote.origin.url
../hub.evidence
```

This entry lives in `.evidence/config.local.toml`, which belongs only to this working copy
and is never committed to Git. The URL can be a path relative to the project root, an
absolute path, or `tls://HOST[:PORT]` for a peer served by the daemon;
[The Protocols](../server/protocols.md) compares them.

`evidence clone` configured the peer it cloned from as `origin` and stored the relative path
as an absolute one, so the clone keeps working wherever you run it:

```console
$ cd ../scores-ana
$ evidence config list --show-origin
remote.origin.url = "/home/you/hub.evidence"  # local (/home/you/scores-ana/.evidence/config.local.toml)
```

## Adding a Peer

A project can have as many peers as you like—add one by giving it a name and a URL. Back in
`scores`, create a second bare peer as a backup and add it under the name `backup`:

```console
$ cd ../scores
$ evidence init --bare ../backup.evidence
Initialized evidence project in /home/you/backup.evidence
$ evidence config set --local remote.backup.url ../backup.evidence
Set remote.backup.url in /home/you/scores/.evidence/config.local.toml
$ evidence config list
remote.backup.url = "../backup.evidence"
remote.origin.url = "../hub.evidence"
```

With more than one peer configured, `evidence push` needs to know where to send:

```console
$ evidence push
error: choose a remote configured as remote.NAME.url
$ evidence push backup
Sent 33 record(s) and 40 object part(s).
```

Get into the habit of naming the peer (`evidence push origin`). Updates behave differently:
they fetch from *every* configured peer, as you'll see below. You'll remove both peers from
`scores` at the end of this section.

## Pushing to a Peer

Now make a change worth sharing as Ana: a new player, Erin, joins with 2 points. Record the
table, then bring the reports built from it up to date:

```console
$ cd ../scores-ana
$ echo "erin,2" >> data/scores.csv
$ evidence update --pin scores
Pinned scores  0 claim(s)
$ evidence update reports/
note      nothing to run: `summary` has no productions (its editable subject is maintained separately)
unchanged top/rank  subject unchanged sha256:f87165e305b0  requested
changed   total/sum  subject changed sha256:932ab0a0e419  requested
changed   card/render  subject changed sha256:d0df14500ebd  requested
Affected: summary
$ cat reports/card.txt
alice leads with a team total of 27.
```

`Affected: summary` tells you that written knowledge depends on what just changed. The
summary still says the team scored 25 points:

```console
$ evidence status
stale    summary  reports/summary.md
  claim `total`: `total` changed since the pin
  #total `total` changed since the pin
```

Push only knowledge you've checked. Update the number, pin the summary, and push:

```console
$ sed -i '' 's/scored 25 points/scored 27 points/' reports/summary.md
$ evidence update --pin summary
Pinned summary  2 claim(s)
$ evidence status
Everything is up to date.
$ evidence push origin
Sent 4 record(s) and 8 object part(s).
```

`evidence push` sends the records on your current branch that the peer lacks, together with
the objects their subjects need—here, the new versions of `scores`, `total`, `card`, and
`summary`. Because `top`'s result didn't change, there was nothing to send for it. Push
again and nothing is sent, since the peer already has every record:

```console
$ evidence push origin
Sent 0 record(s) and 0 object part(s).
```

A push never fails just because someone else pushed first. If Ben had recorded a different
version of the table in the meantime, both versions would sit side by side on the peer, and
whoever updates next would integrate them. You'll see that happen shortly, and in more
detail in [Contributing to a Project](../distributed/contributing.md).

Some versions can't be restored by a peer at all, such as a subject with
`visibility = "local"` or an acquisition that has no `reproduce.run` command. Their records
are still sent so your teammates know the version exists, and `push` lists them after its
summary. In a project with a local-only `notes` subject, that looks like this:

```text
Local or unavailable  notes (`visibility = "local"` keeps this subject on its worktree)
```

Nothing is listed for the scores project: setting `visibility = "public"` on `scores` in
[Getting an Evidence Project](getting-a-project.md) made it plaintext, and everything
derived from it can be shared publicly too.

## Receiving Changes

Switch to Ben's copy. `evidence status` doesn't know about Ana's push yet:

```console
$ cd ../scores-ben
$ evidence status
Everything is up to date.
```

`evidence status` reads only local records, so it can only report what has already arrived.
To inspect the peer without changing anything, use `--dry-run`:

```console
$ evidence update --dry-run card
Received 3 record(s).
incoming  card  would adopt definition with productions render
incoming  scores  would adopt definition
incoming  total  would adopt definition with productions sum
would run card/render    requested
```

A dry run fetches records and shows what an update would do, without restoring files or
running commands. The fetched records stay stored locally so the actual update won't fetch
them again, and `incoming` lists the IDs with new versions.

Notice that the dry run listed only `card`, `scores`, and `total`. When you give `update` a
target, it fetches only that ID and the IDs it depends on, keeping large projects fast when
you only need a single result:

```console
$ evidence update card
restored  card
restored  scores
restored  total
$ cat reports/card.txt
alice leads with a team total of 27.
```

Again, nothing had to run: Ben's copy now holds the exact results Ana adopted. The new
summary isn't here yet because `card` doesn't depend on it. An update without targets
fetches the rest:

```console
$ evidence update
Received 1 record(s).
restored  summary
```

`evidence log` now shows Ana's version of the table on top of the history you built earlier:

```console
$ evidence log scores
sha256:600ceaab1879 pin  2026-11-28T08:26:05.608778Z    subject  sha256:88bcdced727d
sha256:88bcdced727d revert  2026-11-28T07:21:38.937752Z    subject  sha256:3dc24f610960
…
```

Record IDs include the time they were written, so your new records will have different IDs
than the ones shown here. Snapshot IDs, such as `sha256:932ab0a0e419` for the new total,
depend only on content, so yours will match.

## Working Offline

`evidence update` (including `update --pin`), `evidence push`, and `evidence clone`
contact peers. `evidence status` and `evidence log` inspect local state. `switch`, `merge`,
`resolve`, and `revert` use local records and can ask reachable peers only for missing
objects. Fetch a branch and its objects with `evidence update --branch NAME` before
working offline.

An update contacts *every* configured peer and fails if any one can't be reached. Suppose
Ben adds a peer served from a laptop that's switched off:

```console
$ evidence config set --local remote.laptop.url tcp://127.0.0.1:48913
Set remote.laptop.url in /home/you/scores-ben/.evidence/config.local.toml
$ evidence update
error: TCP peer: Connection refused (os error 61): Connection refused (os error 61)
```

Pass `--offline` to work from the records you already have. You can keep recording versions
locally and push to any reachable peer by name:

```console
$ evidence update --offline
Everything is up to date.
$ evidence push origin
Sent 0 record(s) and 0 object part(s).
```

Since the laptop isn't coming back, Ben removes the peer. There's no command for that: open
`.evidence/config.local.toml` and delete the `[remote.laptop]` table along with its `url`
line. Updates then work normally again:

```console
$ cat .evidence/config.local.toml
[remote]

[remote.origin]
url = "/home/you/hub.evidence"
$ evidence update
Everything is up to date.
```

## Record Your Work Before You Update

An update never overwrites a file you've changed without recording it. The best habit is to
record your own work first, then bring in other people's: once both versions are recorded,
Evidence can integrate them. Because `update --pin` also fetches, pass `--offline` when you
only want to record locally.

Here, Ana and Ben edit the summary at the same time. Ben rewords the opening sentence and
records it offline:

```console
$ sed -i '' 's/the team scores\./the team scores for the season./' reports/summary.md
$ evidence update --pin summary --offline
Pinned summary  2 claim(s)
```

Meanwhile, Ana marks the title as a draft and pushes:

```console
$ cd ../scores-ana
$ sed -i '' 's/^# Season summary$/# Season summary (draft)/' reports/summary.md
$ evidence update --pin summary
Pinned summary  2 claim(s)
$ evidence push origin
Sent 1 record(s) and 2 object part(s).
```

Now Ben updates:

```console
$ cd ../scores-ben
$ evidence update
Received 1 record(s).
restored  summary
$ cat reports/summary.md
# Season summary (draft)

This page summarizes the team scores for the season.

## Total

The team scored 27 points.

## Leader

Alice scored the most points, 9.
$ evidence log summary
sha256:9bef5b2b3f1a merge      subject pin:leader pin:total  sha256:cb6cae0f08e9 sha256:ebd9a37cbd21
sha256:ebd9a37cbd21 pin  2026-11-28T08:26:18.874629Z    subject pin:leader pin:total  sha256:8d30ded152e4
sha256:cb6cae0f08e9 pin  2026-11-28T08:26:19.862145Z    subject pin:leader pin:total  sha256:8d30ded152e4
sha256:8d30ded152e4 pin  2026-11-28T08:26:08.517617Z    subject pin:leader pin:total  sha256:8ed42d52358d
…
```

```mermaid
flowchart RL
  m["merge 9bef5b"] --> b["Ben: opening ebd9a3"]
  m --> a["Ana: draft title cb6cae"]
  b --> p["Ana: 27 points 8d30de"]
  a --> p
```

*Figure: Both versions of the summary descend from Ana's earlier pin; Ben's update joined
them with a merge record.*

Because both versions were recorded, the update could integrate them. The edits touched
different lines, so Evidence wrote a `merge` record whose two parents are Ana's version and
Ben's. Neither edit touched a claimed section, so the claims still hold:

```console
$ evidence status
Everything is up to date.
$ evidence push origin
Sent 2 record(s) and 4 object part(s).
```

That push sent both Ben's version and the merge record. When edits overlap, Evidence records
a conflict instead of a merge; see
[Resolving Conflicts](../branching/resolving-conflicts.md).

## Renaming and Removing Peers

There's no command to rename or remove a peer—edit the configuration file where the peer was
set instead. `evidence config path` shows where each layer lives. Switch back to `scores`:

```console
$ cd ../scores
$ evidence config path
global   /home/you/.config/evidence/config.toml  (not present)
project  /home/you/scores/.evidence/config.toml  (not present)
local    /home/you/scores/.evidence/config.local.toml
$ cat .evidence/config.local.toml
[remote]

[remote.origin]
url = "../hub.evidence"

[remote.backup]
url = "../backup.evidence"
```

To rename a peer, change its table name. Here, remove both: `scores` has done its job, and
if it kept `origin`, its next `evidence update` would fetch everything Ana and Ben pushed.
Delete the `[remote.origin]` and `[remote.backup]` tables along with their `url` lines:

```console
$ cat .evidence/config.local.toml
[remote]
$ evidence config list
$
```

Removing a peer deletes only its name and URL—any records already received from it stay,
though `scores` never received any. Confirm that your project is right where Basics left it:

```console
$ evidence status
Everything is up to date.
$ evidence log scores
sha256:88bcdced727d revert  2026-11-28T07:21:38.937752Z    subject  sha256:3dc24f610960
sha256:3dc24f610960 pin  2026-11-28T07:20:42.57927Z    subject  sha256:26b8937a4cbb
…
```

The newest record is still the revert from [Undoing Things](undoing.md). Erin's row, the
draft title, and everything else Ana and Ben recorded live in `scores-ana`, `scores-ben`,
and `hub.evidence`, which you can delete when you're done.

You can now share a project, take in other people's work, and keep working offline. Next,
[Branching](../branching/index.md) shows how to keep separate lines of work apart before
sharing them.
