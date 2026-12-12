# Checking Status

You've used `evidence status` after almost every step so far. It's the command you'll run
most often, because it answers the question Evidence exists for: *what is no longer current,
and why?* This section explains what status compares, how to read every kind of line it
prints, and what it doesn't tell you.

## What Status Compares

`evidence status` changes nothing. It reads three things:

- Your files as they are on disk
- The evidence files as they are on disk
- The records in `.evidence/`

It then compares them. For produced knowledge, it checks whether the production's inputs and
definition still match the adopted result, and whether the subject on disk still matches
that result. For a claim, it checks whether everything the claim cites, the text it covers,
and its definition still match what was pinned. Everything that passes is `ok` and omitted
from the output. When everything passes, you see the line you've seen many times:

```console
$ evidence status
Everything is up to date.
```

`evidence status` works solely with what's already in your project. It doesn't contact peers
or run commands, so it's fast and always safe to run. That also means it can't know about
work other people have recorded until you fetch it—[Working with Peers](working-with-peers.md)
shows how to check for that.

## Reading the Output

Each piece of knowledge that needs attention gets a heading line and one or more indented
reasons:

```text
stale    summary  reports/summary.md
  claim `total`: `total` changed since the pin
  claim `leader`: `top` changed since the pin
  #total `total` changed since the pin
  #leader `top` changed since the pin
```

The heading gives its *health*, its ID, and the path to its subject. Each reason
starts with the name of the production (`sum:`) or the claim (``claim `total` ``) it refers
to, while lines starting with `#` identify the claim by its address, `#CLAIM`.

The health is one of these states, roughly in order of how much action they require:

| Health | Meaning | What to do |
|---|---|---|
| `ok` | Everything matches its records (not printed) | Nothing |
| `due` | A command's `refresh.interval` has passed since its last run | `evidence update` |
| `suspect` | Something was added to the space a claim names with a query | Read the addition; revise the claim if needed and run `evidence update --pin` |
| `stale` | An input, a cited source, the claimed text, or a definition changed since the last run or pin, or a claim was never pinned | `evidence update` for productions; for claims, revise if needed and run `evidence update --pin` |
| `modified` | A produced subject was edited after Evidence adopted it | `evidence update` restores the adopted version; fix the input or production instead if the edit was right |
| `missing` | The subject does not exist | `evidence update` runs or restores it; for an editable subject, create the file |
| `failed` | The last attempt to run a production failed | Fix the cause, then run `evidence update ID` |
| `broken` | Something cannot be resolved: a missing heading, an unknown ID, or a version that is not stored | Fix the evidence file or the subject |

You've already seen most of these in the running example: `stale` when the scores changed,
`missing` when `total` had never run and again when `card` was deleted, `modified` when
`total` was edited by hand, `failed` when the `sort` command broke, and `broken` when the
heading was renamed.

```mermaid
stateDiagram-v2
    ok --> stale: input, source or definition changes
    ok --> modified: produced subject edited by hand
    ok --> missing: subject deleted
    stale --> ok: update or pin
    modified --> ok: evidence update
    missing --> ok: evidence update
    stale --> failed: production fails
    failed --> ok: fix, then evidence update ID
    ok --> broken: selector or reference no longer resolves
    broken --> ok: fix the evidence file
```

*Figure: How the health of a piece of knowledge moves between states. `due` and `suspect`
are omitted; they work like `stale`, triggered by elapsed time and by new knowledge.*

## Diagnostics

Below the knowledge entries, `evidence status` prints *diagnostics*—problems with the
evidence files themselves. Each has a severity, a stable code in brackets, the file path,
and often a line number. Suppose you misspell a field in `card`'s command:

```toml
[commands.render]
titel = "Score card"
```

```console
$ evidence status
error[schema] reports/card.txt.evid: unknown field `titel`, expected one of `run`, `stdout`, `stdin`, `env`, `cwd`, `timeout`, `verify`, `reproduce`, `refresh`
```

Fix the field name, and the diagnostic disappears. Because diagnostics appear in
`evidence status`, check status whenever you edit an evidence file by hand.

Other diagnostics you're likely to see:

```text
error[duplicate-id] data/scores.csv.evid: id `scores` is already used by data/dup.csv.evid
error[unknown-ref] reports/summary.md.evid: references unknown evidence `totals`
error[placeholder] reports/total.txt.evid:10 /commands/sum/run/2: unknown placeholder `{ s += $2 }` (known: …)
error[claim-broken] reports/summary.md.evid: evidence `leader`: range heading:## Leader: heading `## Leader` not found
warning[missing-subject] data/dup.csv.evid: subject data/dup.csv does not exist yet
```

A duplicate ID usually happens when you copy an evidence file to start a new one and forget
to change or remove its `id`. Give the copy an ID of its own, or omit `id` to let Ledger
issue an opaque identifier.

For live validation and completion while editing, point your editor at the JSON Schema
`schemas/v1/evid.schema.json` in the Evidence repository (referenced by `"$schema"` at the
top of every evidence file).

## Sharing Problems

Two more kinds of lines concern sharing rather than freshness, and appear after the
knowledge entries:

```text
local-only  scores  `visibility = "local"` keeps this subject on its worktree
conflict  summary  unresolved concurrent versions
```

`local-only` means other projects can receive the record of the current version, but not its
content—for example when `visibility = "local"` is set or when an acquisition has no
`reproduce.run` command. [Storage Policy](../customizing/storage-policy.md) explains the
choices.

`conflict` means two versions of a piece of knowledge were recorded concurrently—on
different branches or by different people—and Evidence couldn't combine them automatically.
That is the subject of [Resolving Conflicts](../branching/resolving-conflicts.md).

## What Status Does Not Show

There are three things `evidence status` doesn't tell you:

- **Unrecorded edits to editable subjects.** If you edit the score table without pinning it,
  status marks the productions that read the table as stale, not the table itself. Likewise,
  editing the introduction of the summary—which no claim covers—leaves status at "Everything
  is up to date." Use `evidence diff ID` to see an editable subject's unrecorded changes; see
  [Viewing the History](viewing-history.md).
- **Other people's work.** Status reads only local records.
- **Correctness.** `ok` means knowledge is up to date with what it rests on, not that it's
  right—a claim pinned against the wrong source is still `ok`.
  [Evidence Tools](../tools/index.md) covers tools that look further.

## Status in Scripts

`evidence status` exits with status 0 whenever it manages to run, regardless of what it
finds. Don't use its exit status to decide whether a project is up to date—use its JSON
output instead:

```console
$ evidence status --json
{
  "status": {
    "diagnostics": [],
    "distributed": [],
    "knowledge": [
      {
        "commands": [ … ],
        "currency": "stale",
        "evid": "reports/top.txt.evid",
        "id": "top",
        "observation": "executed",
        "origin": "generated",
        "reasons": [
          {
            "code": "input-changed",
            "currency": "stale",
            "message": "rank: input `table` changed (sha256:b2e86e68b320 -> sha256:c3fbbfa0ce3b)"
          }
        ],
        "snapshot": "sha256:f87165e305b0f7c4824d3806434f9d0909610a25641ab8773cf92a48c9d77670",
        "subject": "reports/top.txt"
      },
      …
    ],
    "pending_adoptions": 0
  },
  "version": 1
}
```

Every reason includes a stable `code` alongside the message, so a script can distinguish an
input change from a never-pinned claim without parsing English. The JSON also includes
details omitted from terminal output—for example, when a claimed heading moves, a claim may
carry a `suggestion` for a new selector. [Writing Extensions](../customizing/extensions.md)
shows a small command built on this output.

`evidence update`, by contrast, exits with status 1 when a production fails or a pin is
refused, making it the right command to fail a CI job on.
