# Resolving Conflicts

Most merges are clean because most changes don't touch the same thing. Two branches
conflict only when both modify the same part of the same piece of knowledge in ways that
can't be combined—meaning the same lines of a subject or the same field of an evidence
file. In this section, you'll create both kinds of conflict on purpose and resolve them.

## A Conflict in a Subject

Start a branch to reword part of the summary:

```console
$ evidence branch wording
$ evidence switch wording
Switched to wording.
```

On `wording`, change the sentence about the total to
`The team scored 36 points across five players.` and pin it:

```console
$ evidence update --pin summary
Pinned summary  2 claim(s)
```

Meanwhile, on `main`, someone edits the same sentence to
`The team scored 36 points in total.` and pins that:

```console
$ evidence switch main
Switched to main.
$ evidence update --pin summary
Pinned summary  2 claim(s)
```

Now merge:

```console
$ evidence merge wording
conflict  summary  unresolved subject
```

The merge exits with status 1. The output names the ID (`summary`) and the part that
couldn't be merged (`subject`). Every other ID merges as usual—a conflict always belongs
to a single ID, never the whole branch.

### What a Conflict Looks Like

Your files haven't changed; the summary still holds `main`'s version. Instead, the
conflict appears in the history and in `evidence status`:

```console
$ evidence status
conflict  summary  unresolved concurrent versions
$ evidence log summary
sha256:e4528d957f98 conflict      subject  sha256:2d582d29dbfc sha256:5defe0358ead
sha256:5defe0358ead pin  2026-11-28T07:23:42.216392Z    subject pin:leader pin:total  sha256:63dca4136683
sha256:2d582d29dbfc pin  2026-11-28T07:23:43.798713Z    subject pin:leader pin:total  sha256:63dca4136683
sha256:63dca4136683 pin  2026-11-28T07:22:44.180198Z    ~evidence.leader.from ~evidence.leader.note subject pin:leader pin:total  sha256:d371a11f0970
…
```

Rather than picking a side, Evidence recorded the conflict. The `conflict` record lists
both versions as parents, and both share the same parent (`sha256:63dca4136683`), the
version you pinned at the end of the previous section.

```mermaid
flowchart RL
    c["summary<br/>conflict"] --> a["sha256:2d582d29dbfc<br/>main: in total"]
    c --> b["sha256:5defe0358ead<br/>wording: across five players"]
    a --> base["sha256:63dca4136683"]
    b --> base
```

*Figure: A conflict record joins the two concurrent versions and stays at the head of the
history until you resolve it.*

To see exactly what each side changed, compare them against their common parent:

```console
$ evidence diff summary --subject
side sha256:2d582d29dbfc
--- a/reports/summary.md.evid
+++ b/reports/summary.md.evid
@@ -7,1 +7,1 @@
-The team scored 36 points.
+The team scored 36 points in total.

side sha256:5defe0358ead
--- a/reports/summary.md.evid
+++ b/reports/summary.md.evid
@@ -7,1 +7,1 @@
-The team scored 36 points.
+The team scored 36 points across five players.
…
```

(For each side, the output also lists which claims' selections changed.)

While a conflict remains unresolved, some branch operations are blocked. For example,
you can't create a new branch from it:

```console
$ evidence branch other
error: resolve the current branch before creating a branch
```

### Resolving with Conflict Markers

`evidence resolve ID` writes both sides into your files so you can combine them:

```console
$ evidence resolve summary
Wrote conflict markers for summary.
$ cat reports/summary.md
<<<<<<< evidence sha256:2d582d29dbfc
# Season summary

This page summarizes the team scores for the spring season.

## Total

The team scored 36 points in total.

## Leader

Erin scored the most points, 11.

>>>>>>>
<<<<<<< evidence sha256:5defe0358ead
# Season summary

This page summarizes the team scores for the spring season.

## Total

The team scored 36 points across five players.

## Leader

Erin scored the most points, 11.

>>>>>>>
```

Unlike Git's conflict markers, these don't isolate only the differing lines. Each block
contains one side's complete subject, labeled with the version it came from. While the
markers are in the file, every heading appears twice, so the claims can't locate their
sections:

```console
$ evidence status
broken   summary  reports/summary.md
  claim `total`: range heading:## Total: heading `## Total` is ambiguous (2 matches)
  claim `leader`: range heading:## Leader: heading `## Leader` is ambiguous (2 matches)
  …
conflict  summary  unresolved concurrent versions
```

That's expected. Replace the whole file with the text you want—here, a sentence that keeps
both changes:

```sh
cat > reports/summary.md <<'EOF'
# Season summary

This page summarizes the team scores for the spring season.

## Total

The team scored 36 points in total, across five players.

## Leader

Erin scored the most points, 11.
EOF
```

Pinning the result resolves the conflict:

```console
$ evidence update --pin summary
Pinned summary  2 claim(s)
$ evidence status
Everything is up to date.
$ evidence log summary
sha256:8cac006478e7 resolve  2026-11-28T07:23:47.268433Z    subject pin:leader pin:total  sha256:e4528d957f98
sha256:e4528d957f98 conflict      subject  sha256:2d582d29dbfc sha256:5defe0358ead
…
```

The pin is recorded as a `resolve` record on top of the conflict. You resolve a subject
conflict the same way you record any edit to an editable subject: with
`evidence update --pin`. As with any pin, you're also confirming that the claims still
hold for the combined text.

## A Conflict in an Evidence File

Evidence files can conflict, too. Switch to `wording` and merge `main` into it so the
branch has the resolution you just made. This merge is clean:

```console
$ evidence switch wording
Switched to wording.
$ evidence merge main
$
```

Now give the summary a title on `wording` by adding `[meta]` with `title = "Spring summary"`
in `reports/summary.md.evid`, and record it with `evidence update`. On `main`, add
`title = "Season summary"` under `[meta]` instead and record that. Then merge:

```console
$ evidence merge wording
conflict  summary  unresolved meta.title
```

This time the conflicting part is `meta.title`, a single field of the evidence file. If the
two branches had changed different fields—say, the title on one side and a citation's note
on the other—the merge would have combined them automatically.

### Taking One Side

When you know one side is right, you can take it whole. The output below comes from a
separate copy of the project; in your own project, skip ahead to
[Combining by Hand](#combining-by-hand) so your summary matches the rest of the book.

```console
$ evidence resolve summary --take theirs
Resolved summary at sha256:e480e738044d.
$ cat reports/summary.md.evid
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "summary"
…
[meta]
title = "Spring summary"
```

`ours` refers to the current branch (`main`), and `theirs` refers to the branch being
merged (`wording`). You can also pass the version ID of either side, as shown in the
conflict record. Because `--take` writes the chosen version to your files and records the
resolution in one step, there's nothing left to pin.

### Combining by Hand

If neither side is right on its own, run `evidence resolve summary` without `--take`:

```console
$ evidence resolve summary
Wrote conflict markers for summary.
```

For an evidence file, the markers are written as TOML comments, keeping the file valid
TOML while you edit it:

```text
# <<<<<<< evidence sha256:b2b5f52a59ba
# "$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
# id = "summary"
# …
# [meta]
# title = "Season summary"
# >>>>>>>
# <<<<<<< evidence sha256:b9ba46506511
# "$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
# id = "summary"
# …
# [meta]
# title = "Spring summary"
# >>>>>>>
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "summary"

[[evidence]]
id = "total"
at = "heading:## Total"
from = "total"
…
```

Each side is labeled with its version—the same two versions named in the `conflict` record
from `evidence log summary`. Below the commented sides is an editable copy of the
definition taken from one side. Replace the entire file with the definition you want,
using a title that combines both sides and removing all comment lines:

```toml
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "summary"

[[evidence]]
id = "total"
at = "heading:## Total"
from = "total"

[[evidence]]
id = "leader"
at = "heading:## Leader"
from = ["top", "scores#lines:5"]
note = "Line 5 of the scores is Erin's row."

[meta]
title = "Spring season summary"
```

Then record it with a plain update:

```console
$ evidence update
Everything is up to date.
$ evidence status
Everything is up to date.
$ evidence log summary
sha256:c5589a0aba2a resolve  2026-11-28T08:31:36.876906Z    ~meta.title  sha256:f90853732cde
sha256:f90853732cde conflict      meta.title  sha256:b2b5f52a59ba sha256:b9ba46506511
…
```

The new definition is recorded as a `resolve` record on top of the conflict, listing
`~meta.title`—the single field that changed.

To summarize the ways to resolve a conflict:

| Conflict in | Resolve by |
|---|---|
| The subject | `evidence resolve ID`, edit the file, then `evidence update --pin ID` |
| The evidence file | `evidence resolve ID`, edit the definition, remove the comments, then `evidence update` |
| Either, taking one side | `evidence resolve ID --take ours`, `--take theirs`, or `--take VERSION` |
