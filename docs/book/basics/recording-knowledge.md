# Recording Knowledge

You have a project with one piece of knowledge in it—the score table—and you've pinned its
first version. In this section, you'll add knowledge that Evidence *produces* for you, watch
it react when the table changes, and see what Evidence records along the way.

## Editable and Produced Knowledge

Every piece of knowledge in a project is one of two kinds, and the difference drives almost
everything Evidence does.

A piece of **editable** knowledge has a subject that you write yourself. `scores` is
editable: you type the rows by hand. Because Evidence can't check where the content came
from, it only keeps the versions you explicitly mark as worth keeping with `--pin`.

A piece of **produced** knowledge has a subject written by a command. Its evidence file
contains a *production*: the command to run and the other knowledge it reads, called its
*inputs*. The production itself is the evidence—anyone can see exactly how the subject was
created and reproduce it. You never pin a produced subject; instead, Evidence decides when
to run the production and records each result it adopts.

If you've used a build system such as Make, a production will feel familiar: it's a rule
with inputs and an output. Two differences set Evidence apart. First, a build system
compares file modification times (or at best file hashes) and keeps no history, whereas
Evidence compares the *recorded versions* of inputs, keeps a record of every adopted result,
and links that record to the exact input versions used to build it. Second, a build system
knows nothing about the documents people write from its outputs—Evidence does, as you'll see
in [Citing Knowledge](citing-knowledge.md).

```mermaid
stateDiagram-v2
    direction LR
    state "editable" as E {
        [*] --> edited: you change the file
        edited --> pinned: evidence update --pin
        pinned --> edited: you change it again
    }
    state "produced" as P {
        [*] --> stale: an input or the definition changes
        stale --> adopted: evidence update runs it
        adopted --> stale: something changes again
    }
```

*Figure: You record editable knowledge by pinning it. Evidence records produced knowledge
by running its production and adopting the result.*

## Your First Production

Add a piece of knowledge that holds the team's total. You write only the evidence file; the
production will generate the subject, `reports/total.txt`:

```sh
mkdir reports
cat > reports/total.txt.evid <<'EOF'
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "total"

[evidence]
from = "scores"
by = "sum"

[commands.sum]
stdout = true
run = ["awk", "-F,", "{ s += $2 } END { print s }", "{input}"]
EOF
```

Here:

- `[evidence]` binds the subject to the `sum` command via `by = "sum"` and declares its
  input in `from = "scores"` (you can also reference it by path, such as
  `"../data/scores.csv"`).
- `[commands.sum]` defines the command lifecycle:
  - `run` specifies the program and its arguments—here, an `awk` command that sums the
    second column, receiving the single input via `{input}` (or `{input.scores}`).
  - `stdout = true` captures the program's standard output as the new subject.

Before running anything, check the status:

```console
$ evidence status
error[placeholder] reports/total.txt.evid:10 /commands/sum/run/2: unknown placeholder `{ s += $2 }` (known: output, subject, root, dir, id, cache, context, input, input.snapshot, input.NAME, input.NAME.snapshot, env.NAME, locate.KEY)
```

This is the first trap almost everyone hits. Inside `run`, text in braces is a *placeholder*
that Evidence replaces before running the command. `{input}` is meant as a placeholder,
while `awk`'s own braces aren't—but Evidence can't tell them apart. To pass a literal
brace, double it. Change the `run` line to:

```toml
run = ["awk", "-F,", "{{ s += $2 }} END {{ print s }}", "{input}"]
```

Now `evidence status` shows what you expect:

```console
$ evidence status
missing  total  reports/total.txt
  sum: never run; run `evidence update`
```

`missing` means the subject doesn't exist yet, and the indented line explains why each
production needs to run. To preview what an update would do without running anything, add
`--dry-run` (or `-n`):

```console
$ evidence update --dry-run
would run total/sum    never run; run `evidence update`
```

Then run it:

```console
$ evidence update
changed   total/sum  subject changed sha256:917df3320d77  never run; run `evidence update`
$ cat reports/total.txt
10
```

Each line of `update` output identifies a production as `ID/NAME`, followed by what happened
(`changed`), the identifier of the new subject version, and why the production ran. That
identifier is the SHA-256 hash of the subject's bytes, shortened to twelve hex digits. Here
it's the hash of the text `10` plus a newline, so the same content produces the same
identifier on any machine.

Run `evidence update` again, and nothing happens:

```console
$ evidence update
No commands were run.
```

### What Was Recorded

That single update wrote two records for `total`:

```console
$ evidence log total
sha256:2bf4f29e73cc run  2026-11-28T07:20:21.979014Z    subject  sha256:c0f9ed56cdc1
sha256:c0f9ed56cdc1 define  2026-11-28T07:20:21.979014Z    +$schema +commands.sum.run +commands.sum.stdout +evidence.by +evidence.from +id
```

Read it from the bottom up. The `define` record captures the new evidence file, where every
field is new. The `run` record captures the result that the production generated and
Evidence adopted, and its last column points to its parent, the `define` record. Whenever
you change an evidence file, the next `evidence update` writes a new `define` record (even
when it prints nothing else), and every adopted result gets a `run` record.

## Recording Changes

Carol had a better game than recorded. Update the table:

```sh
cat > data/scores.csv <<'EOF'
alice,3
bob,5
carol,7
EOF
```

```console
$ evidence status
stale    total  reports/total.txt
  sum: input `scores` changed (sha256:509b51806bb5 -> sha256:942d1698c6e4)
```

`total` is now `stale` because an input changed since its last run, and the reason shows the
old and new identifiers of that input. Bring it up to date:

```console
$ evidence update
changed   total/sum  subject changed sha256:238903180cc1  input `scores` changed (sha256:509b51806bb5 -> sha256:942d1698c6e4)
$ cat reports/total.txt
15
```

The production read the table directly from disk, so `scores` itself still hasn't been
recorded—its history contains only the first version. `evidence status` didn't list `scores`
either, because status doesn't report unrecorded edits to an editable subject; it only
reports how those edits affect knowledge that depends on them. Pin the table so its history
includes this version too:

```console
$ evidence update --pin scores
Pinned scores  0 claim(s)
```

Make this a habit: pin an editable subject once you finish editing it. To check for
unrecorded edits, use `evidence diff`, which you'll meet in
[Viewing the History](viewing-history.md).

## A Chain of Productions

Productions can also read the results of other productions. Add two more pieces of
knowledge: one finds the top scorer, and the other turns both results into a one-line score
card:

```sh
cat > reports/top.txt.evid <<'EOF'
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "top"

[evidence]
from = { table = "scores" }
by = "rank"

[commands.rank]
run = ["sh", "-c", "sort -t, -k2 -nr {input.table} | head -n 1 | cut -d, -f1 > {output}"]

[commands.rank.verify]
run = ["test", "-s", "{output}"]
EOF

cat > reports/card.txt.evid <<'EOF'
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "card"

[evidence]
from = ["total", "top"]
by = "render"

[commands.render]
run = ["sh", "-c", "echo \"$(cat {input.top}) leads with a team total of $(cat {input.total}).\" > {output}"]
EOF
```

There are a few new details here:

- `top` writes the subject with `> {output}` instead of `stdout = true`. `{output}` is the
  path where the command must write the new subject.
- Its `from` uses a named map, `{ table = "scores" }`, which exposes the input as `table`
  in `{input.table}`.
- The `[commands.rank.verify]` table checks each new result before Evidence adopts it.
  You'll see why that matters in a moment.
- `card` reads `total` and `top`, which are both produced.

Check what an update would do:

```console
$ evidence update --dry-run
would run top/rank    never run; run `evidence update`
would run card/render    upstream `top` changed in this run
```

Evidence determines the order from the inputs: `top` runs before `card` because `card` reads
it, while `total` isn't listed because none of its inputs changed. Notice the reason for
`card`: it will run because `top` changes *in this run*. Run the update:

```console
$ evidence update
changed   top/rank  subject changed sha256:08f3ab46053f  never run; run `evidence update`
changed   card/render  subject changed sha256:0dba92595811  upstream `top` changed in this run
$ cat reports/top.txt reports/card.txt
carol
carol leads with a team total of 15.
```

Now make a change that affects everything—Alice's real score was 9:

```sh
cat > data/scores.csv <<'EOF'
alice,9
bob,5
carol,7
EOF
```

```console
$ evidence update --pin scores
Pinned scores  0 claim(s)
$ evidence update
changed   top/rank  subject changed sha256:f87165e305b0  input `table` changed (sha256:942d1698c6e4 -> sha256:d18c02b660cf)
changed   total/sum  subject changed sha256:6e2ae11dad06  input `scores` changed (sha256:942d1698c6e4 -> sha256:d18c02b660cf)
changed   card/render  subject changed sha256:a5e3deba0d7a  upstream `total` changed in this run; upstream `top` changed in this run
$ cat reports/card.txt
alice leads with a team total of 21.
```

One edit, one pin, and one update: every result that depends on the table was rebuilt in
order, and each new version was recorded.

```mermaid
flowchart LR
    s["scores<br/>pinned"] --> t["total<br/>changed"]
    s --> p["top<br/>changed"]
    t --> c["card<br/>changed"]
    p --> c
```

*Figure: A change to `scores` reaches every production that depends on it, directly or
through other results.*

## How Commands Are Run

Evidence runs `run` directly rather than through a shell, so pipes, redirection, and `$(…)`
won't work unless you invoke a shell yourself, as `top` and `card` do with `sh -c`. Before
running the command, Evidence replaces these placeholders:

| Placeholder | Becomes |
|---|---|
| `{output}` | The path where the command writes the new subject |
| `{lineage}` | The path where the command can [report which parts of the output come from which parts of the inputs](../../reference/guides/evid-format.md#narrowing-a-mark-through-a-command-lineage) |
| `{input}` | The path of a read-only copy of the single declared input |
| `{input.snapshot}` | The identifier of that single input's version |
| `{input.NAME}` | The path of a read-only copy of input `NAME`, at the version this run uses |
| `{input.NAME.snapshot}` | The identifier of that version |
| `{subject}` | A read-only copy of the current subject |
| `{id}` | The evidence ID |
| `{root}` | The project root |
| `{dir}` | The directory of the evidence file |
| `{cache}` | A cache directory for this knowledge that is kept between runs |
| `{context}` | A JSON file describing the run |
| `{env.NAME}` | The environment variable `NAME`, which must be set |
| `{locate.KEY}` | A recorded locator value (in `reproduce.run` only) |

The command also receives environment variables with the same information: `EVIDENCE_ID`,
`EVIDENCE_ROOT`, `EVIDENCE_SUBJECT`, `EVIDENCE_OUTPUT`, `EVIDENCE_CACHE`, and
`EVIDENCE_CONTEXT`.

Keep two details in mind:

- **The command never writes the subject directly.** `{output}` points to a temporary
  location, and Evidence moves the result into place only after the command (and any check)
  succeeds. A failed run leaves the previous subject untouched.
- **Evidence only knows about declared inputs.** It decides what to run—and in what
  order—from `evidence.from`. If a command also reads a file you didn't declare, Evidence
  can't tell when that file changes. Declare everything a command reads.

## When Someone Edits a Result

A produced subject belongs to its production. Suppose someone "fixes" the total by hand:

```console
$ echo 100 > reports/total.txt
$ evidence status
modified total  reports/total.txt
  sum: subject differs from the adopted version sha256:6e2ae11dad06; `evidence update` replaces it
$ evidence update
unchanged total/sum  subject unchanged sha256:6e2ae11dad06  subject differs from the adopted version sha256:6e2ae11dad06; `evidence update` replaces it
$ cat reports/total.txt
21
```

`modified` means the file no longer matches the version Evidence adopted. Running
`evidence update` re-ran the production, got the same result as before (`unchanged`), and
restored it. If a manual edit is actually right, fix the input or the production instead of
the generated file.

Deleting a produced subject is just as harmless:

```console
$ rm reports/card.txt
$ evidence status
missing  card  reports/card.txt
  render: subject was deleted; `evidence update` restores it
$ evidence update
restored  card
```

This time nothing ran—the adopted version was still stored, so Evidence restored it from
`.evidence/`.

## Checking Results Before They Are Adopted

Here's why `top` has a `[commands.rank.verify]` table. Suppose you edit the command and
pass `sort` an option it doesn't recognize:

```toml
run = ["sh", "-c", "sort -t, -k3 -nr --strict {input.table} | head -n 1 | cut -d, -f1 > {output}"]
```

`sort` fails with `unrecognized option`, but `sh` reports only the exit status of the *last*
command in a pipeline. Here that's `cut`, which succeeds on empty input. Without `verify`,
the run would succeed and Evidence would silently adopt an empty file as the new top scorer.
With `[commands.rank.verify]`, the empty result is rejected:

```console
$ evidence update
 WARN failed id=top command=rank error=verification failed: `test` exited with code 1
failed    top/rank    the command definition changed since the last run
          verification failed: `test` exited with code 1
$ cat reports/top.txt
alice
```

The update exits with status 1, and the previous subject stays in place so anything reading
`top` continues to see the last good result. `[commands.<name>.verify]` runs its command
with `{output}` pointing to the candidate result. Any command-line check works—a `test`, a
`grep`, or a custom validator—and for structured formats you can also declare a top-level
`schema` JSON Schema contract directly in the evidence file.

Restore the original `run` line and run `top` again:

```console
$ evidence update top
unchanged top/rank  subject unchanged sha256:f87165e305b0  requested
$ evidence status
Everything is up to date.
```

## Updating Part of a Project

A plain `evidence update` checks the whole project. You can narrow it with *targets*—IDs,
paths to evidence files or subjects, or directories. A target always runs, with the reason
`requested`, while knowledge that depends on it runs only if the target's result changes.

Add a fourth player and pin the table:

```sh
cat > data/scores.csv <<'EOF'
alice,9
bob,5
carol,7
dave,4
EOF
```

```console
$ evidence update --pin scores
Pinned scores  0 claim(s)
```

Suppose you want the new total right away, without updating anything else yet. `--isolated`
runs only the specified targets:

```console
$ evidence update --isolated total
changed   total/sum  subject changed sha256:64aeb9975f23  requested
Affected: card
```

`Affected:` lists knowledge that depends on what changed but wasn't updated. `card` is now
stale, along with `top`, which wasn't targeted at all:

```console
$ evidence status
stale    card  reports/card.txt
  render: input `total` changed (sha256:6e2ae11dad06 -> sha256:64aeb9975f23)
stale    top  reports/top.txt
  rank: input `table` changed (sha256:d18c02b660cf -> sha256:b2e86e68b320)
```

A plain update catches everything up and shows another useful behavior:

```console
$ evidence update
unchanged top/rank  subject unchanged sha256:f87165e305b0  input `table` changed (sha256:d18c02b660cf -> sha256:b2e86e68b320)
changed   card/render  subject changed sha256:c3cc4f996727  input `total` changed (sha256:6e2ae11dad06 -> sha256:64aeb9975f23)
```

`top` had to run because its input changed, but Dave's score didn't change who leads, so its
result is identical (`unchanged`). If `total` hadn't changed either, `card` wouldn't have
run at all. Evidence decides whether to run dependents based on a production's *result*, not
simply whether it ran. Build tools call this *early cutoff*—in a large project, a change
stops spreading as soon as it stops making a difference.

Two more options cover the remaining cases. `--force` runs a production even when nothing
changed—useful when something outside the project, invisible to Evidence, might give a
different result:

```console
$ evidence update --force card
unchanged card/render  subject unchanged sha256:c3cc4f996727  forced
```

A directory as a target selects every piece of knowledge under it:

```console
$ evidence update reports/
unchanged top/rank  subject unchanged sha256:f87165e305b0  requested
unchanged total/sum  subject unchanged sha256:64aeb9975f23  requested
unchanged card/render  subject unchanged sha256:c3cc4f996727  requested
```

Independent productions run in parallel. Use `-j` (or `--jobs`) to set how many run at once;
the default is your CPU count or the `execution.jobs` setting.

## Other Production Settings

A production supports a few more fields. You won't need them often, so they're only
summarized here; see the [Evidence File Format](../../reference/guides/evid-format.md) guide
for details:

| Field | Meaning |
|---|---|
| `stdin` | A file fed to the command's standard input, relative to the evidence file |
| `cwd` | The working directory, relative to the evidence file (default: its directory) |
| `env` | Extra environment variables for the command |
| `timeout` | How long the command may run, such as `"10m"`. A command that runs longer fails. The default comes from `execution.timeout`. |
| `[commands.<name>.refresh]` | Sets `interval`, such as `"6h"` or `"1d"`, to run again after that duration has elapsed (`due`). |
| `[commands.<name>.reproduce]` | Declares `locate` and `run` for external acquisitions so peers can reacquire recorded versions. |

Acquisitions, such as a command that downloads a dataset, matter when you share a project
because a peer can't re-run a download and expect the same bytes.
[Acquisitions and Reconstruction](../distributed/acquisitions.md) explains how Evidence
handles them.

You now have three pieces of produced knowledge that keep themselves current. Next, you'll
add knowledge that no command can generate: a document you write yourself that cites these
results.
