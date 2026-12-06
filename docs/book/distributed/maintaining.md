# Maintaining a Project

Now take the maintainer's side. Ana is responsible for the scores project. Contributors
push topic branches to the shared peer; Ana reviews them, merges what's right into
`main`, and publishes the result. She also wants to be sure that nothing reaches `main`
in anyone's project except through the shared peer.

## The Model: Storing Is Not Adopting

Everything in this section rests on one distinction. A record that arrives in your
project is *stored*. Whether it changes your files depends on whether it becomes part of
the history of your current branch, which your project decides when you update:

- A record from another branch is stored and waits until you switch to that branch or
  merge it.
- A record on your branch that descends from your current version is applied.
- Concurrent records on your branch are integrated with a merge or a conflict.
- When an upstream is set for the branch, only records received through that remote count.

Nobody else can make that decision for you. A maintainer's control over a project comes
from two places: what the shared peer accepts (configured with `[extensions.daemon.write]`) and what
each project adopts (configured with `branch.<name>.remote`).

## Setting Up the Shared Peer

Ana serves the bare peer `shared` with the daemon and lets the team's network push any
branch except `main`:

```toml
[extensions.daemon]
receive = true

[extensions.daemon.write]
main = []
"*" = ["127.0.0.0/8"]
```

In this example, everyone is on one machine, so the network is `127.0.0.0/8`; on a real
network, it would be your team's subnet. Ana keeps her own `origin` pointing at the bare
peer's path (`../shared`). Because the daemon's rules apply only to TCP clients—while
filesystem pushes are governed by filesystem permissions—Ana can write to `main`, and
nobody else can.

In [Contributing to a Project](contributing.md), Carol pushed a branch named `add-dave`
with one new row.

## Receiving a Branch

Fetch the branch with `--branch`. Its records are stored, while your working copy stays
on `main`:

```console
$ evidence update --branch add-dave
Received 1 record(s).
$ evidence branch
  add-dave
* main
$ evidence log scores --branch add-dave
sha256:d3640ea149b7 pin  2026-11-28T07:06:42.980923Z    subject  sha256:de12186303ad
sha256:de12186303ad resolve  2026-11-28T07:06:39.740828Z    subject  sha256:4907ae12959b
...
```

Carol's version (`d3640ea149b7`) sits on top of `de12186303ad`, the resolution currently
at the head of `main`. In other words, the branch starts where `main` is now.

```mermaid
flowchart RL
  d["add-dave: dave,4 (d3640e…)"] --> r["main: resolve (de1218…)"]
  r --> c["conflict"]
```

*Figure: The fetched branch. Its first record's parent is the current head of `main`.*

## Reviewing the Change

The fetched records already tell you what kind of change Carol made. The log line for
`d3640ea149b7` shows a `pin` whose only change is `subject`: she edited the table, not its
evidence file. A change to the definition would be listed key by key, like the `+$schema
+id +visibility …` entries of the first version. To inspect the new table itself,
merge the branch and look at the result before publishing it.

## Merging

Ana merges the branch into `main`:

```console
$ evidence merge add-dave
$ cat data/scores.csv
alice,9
bob,7
carol,6
dave,4
$ evidence log scores
sha256:f76800f2cf89 merge      subject  sha256:d3640ea149b7 sha256:de12186303ad
sha256:d3640ea149b7 pin  2026-11-28T07:06:42.980923Z    subject  sha256:de12186303ad
sha256:de12186303ad resolve  2026-11-28T07:06:39.740828Z    subject  sha256:4907ae12959b
...
```

The merge fetched Carol's table, wrote it to `data/scores.csv`, and recorded a `merge` on
`main` that brings in Carol's version. Nothing is published yet—the merge exists only in
Ana's project until she pushes. If `main` had moved on in the meantime and the two
versions couldn't be combined, `merge` would record a conflict instead, which you would
resolve just as in
[Contributing to a Project](contributing.md#resolving-the-conflict).

Before publishing, check what the merge means for the rest of the project:

```console
$ evidence status
stale    summary  reports/summary.md
  claim `leader`: `scores` changed since the pin
  #leader `scores` changed since the pin
```

As a maintainer, this is your review checklist. Merging a change to a source is only half
the work until the knowledge citing it has been checked. Ana can revise the summary now,
or publish and leave it flagged for its owner; either way, everyone who updates sees the
same `stale` line.

Next, she publishes `main`:

```console
$ evidence push
Sent 1 record(s) and 0 object part(s).
```

Only the merge record needed to be sent, since the peer already had Carol's table. Carol
switches back to `main` and updates, and her project adopts the merge:

```console
carol$ evidence switch main
Switched to main.
carol$ evidence update
Received 1 record(s).
restored  scores
```

Once a branch is merged, you can delete it from your project with `evidence branch -d
add-dave`. That only hides the branch locally; its records stay, because the merge refers
to them.

## Controlling Which Peer Moves Main

The daemon controls what the shared peer collects, not what each project adopts—and every
update fetches from every remote. Ben, for instance, has added Ana's working copy as a
second remote, `ana`, to pick up her work quickly. Without further configuration, anything
Ana records, reviewed or not, would reach Ben's `main` on his next update.

To prevent that, Ben sets `origin` as the upstream for `main`:

```console
ben$ evidence config set --local branch.main.remote origin
Set branch.main.remote in /path/to/ben/.evidence/config.local.toml
```

```toml
[branch.main]
remote = "origin"
```

Now `main` in Ben's project advances only with records Ben wrote himself or records
received through `origin`. Suppose Ana records another correction in her working copy
without pushing it, and Ben updates:

```console
ben$ evidence update
Received 1 record(s).
ben$ evidence log scores
sha256:6ebac672ff72 pin  2026-11-28T07:06:45.383654Z    subject  sha256:f76800f2cf89
sha256:f76800f2cf89 merge      subject  sha256:d3640ea149b7 sha256:de12186303ad
...
ben$ evidence log scores --all
sha256:79c7429c69e3 pin  2026-11-28T07:13:28.357877Z    subject  sha256:6ebac672ff72
sha256:6ebac672ff72 pin  2026-11-28T07:06:45.383654Z    subject  sha256:f76800f2cf89
...
```

The record arrived from `ana` and is stored, so `--all` shows it. However, it isn't part
of `main`, and Ben's files didn't change. Once Ana pushes it to the shared peer, it
arrives through `origin`, and Ben's next update applies it:

```console
ben$ evidence update
restored  scores
```

```mermaid
flowchart LR
  ana["Ana's working copy"] -- "remote ana: stored only" --> ben["Ben"]
  ana -- "push" --> shared[("shared")]
  shared -- "remote origin: may advance main" --> ben
```

*Figure: With `branch.main.remote = "origin"`, only records seen through `origin` move
`main` forward.*

Set the same upstream in every clone that should follow the reviewed line. Paired with
`[extensions.daemon.write]` on the shared peer, it ensures the main line changes only through the
maintainer while contributors can keep pushing branches whenever they like.
