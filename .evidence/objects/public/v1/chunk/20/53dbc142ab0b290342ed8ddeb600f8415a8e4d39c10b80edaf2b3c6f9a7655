# Coverage

`evidence status` tells you whether the claims in a document are current. It says nothing
about the parts of the document that have no claims—a report can be "up to date" with a
single claim on its title while every figure in it is unsupported. *Coverage* measures
what status can't: how much of a document is backed, how much of a source is used, and
which requirements are met.

Coverage is part of the `evidence-assess` extension, which you run as `evidence assess`.
It reads the project without modifying anything.

## Three Questions

Coverage answers three related questions, each from a different side of a citation:

- **Claim coverage**: How much of *this document* is backed by its claims? Every non-blank
  line of the document counts. A line is backed if a current claim covers it, or if you
  declared it as primary information that needs no source.
- **Usage coverage**: How much of *this source* do the citations in other documents
  actually select? A dataset where only one row is ever cited may hold far more than its
  readers rely on, or the citations may be pointing at the wrong rows.
- **Requirement coverage**: Which of *these requirements* are met? A source can declare
  parts of itself as requirements, and claims elsewhere can declare which requirement they
  satisfy.

```mermaid
flowchart LR
    subgraph summary["summary (claim coverage)"]
        p["lines 1-3<br/>primary"]
        t["lines 5-8<br/>claim total"]
        l["lines 9-11<br/>claim leader"]
    end
    subgraph scores["scores (usage coverage)"]
        r5["line 5<br/>erin,11"]
    end
    subgraph brief["brief (requirement coverage)"]
        q1["requirement total"]
        q2["requirement leader"]
        q3["requirement lowest"]
    end
    l -->|cites| r5
    t -->|satisfies| q1
    l -->|satisfies| q2
```

*Figure: Claim coverage looks at the citing document, usage coverage at a cited source, and
requirement coverage at a source that sets requirements.*

All three count lines, so they work on text subjects such as Markdown, plain text, CSV,
JSON, and TOML. A line counts once, no matter how many claims cover it.

## Claim Coverage

Ask how much of the summary is backed:

```console
$ evidence assess coverage summary
reports/summary.md sha256:5e12a6d5b760  66.7% backed (66.7% by matched claims, rest primary); without broad claims 66.7% (66.7%)
  matched 4  primary 0  stale 0  broken 0  uncovered 2  (non-blank lines)
  uncovered lines 1-4
  matched   lines 5-8       total
  matched   lines 9-11      leader
  claim matched  total                    lines 5-8
  claim matched  leader                   lines 9-11
```

The first line gives the document, its current version, and the result: 66.7% of its
non-blank lines are backed. The second line breaks the count down by status: `matched`
lines are covered by a current claim, `stale` and `broken` lines by claims in those
states, and `uncovered` lines by nothing. Below that are the line ranges and claims. Only
*matched* claims count as backing—a stale claim still covers its lines, but they don't
count until the claim is pinned again.

`--lines` shows the status of every line, making the gaps easy to spot:

```console
$ evidence assess coverage summary --lines
reports/summary.md sha256:5e12a6d5b760  66.7% backed (66.7% by matched claims, rest primary); without broad claims 66.7% (66.7%)
  matched 4  primary 0  stale 0  broken 0  uncovered 2  (non-blank lines)
uncovered     1 | # Season summary
uncovered     2 |
uncovered     3 | This page summarizes the team scores for the spring season.
uncovered     4 |
matched       5 | ## Total
matched       6 |
matched       7 | The team scored 36 points in total, across five players.
matched       8 |
matched       9 | ## Leader
matched      10 |
matched      11 | Erin scored the most points, 11.
  claim matched  total                    lines 5-8
  claim matched  leader                   lines 9-11
```

The title and introduction have no claim. They don't need one, because they explain what
the page is rather than stating any scores. Declare them as *primary information* in the
summary's evidence file, as described in [Citing Knowledge](../basics/citing-knowledge.md):

```toml
[[primary]]
select = { lines = "1-3" }
note = "Title and introduction."
```

```console
$ evidence assess coverage summary
reports/summary.md sha256:5e12a6d5b760  100.0% backed (66.7% by matched claims, rest primary); without broad claims 100.0% (66.7%)
  matched 4  primary 2  stale 0  broken 0  uncovered 0  (non-blank lines)
  primary   lines 1-3
  uncovered lines 4
  matched   lines 5-8       total
  matched   lines 9-11      leader
  claim matched  total                    lines 5-8
  claim matched  leader                   lines 9-11
```

Now every counted line is backed. Line 4 is still listed as uncovered, but it's blank, so
it isn't counted and the summary reports `uncovered 0`. The percentage in parentheses
separates the two kinds of backing: 66.7% by matched claims, with the rest primary. A
primary range is the author's declaration that the text needs no source. Treat a document
whose backing is mostly primary with the same skepticism you'd give a paper with no
references.

Adding a primary range doesn't make the summary stale. Because a primary range isn't a
claim, there is nothing to pin.

Without a target, `coverage` reports on every pair in the project—one row each, with a
total at the end:

```console
$ evidence assess coverage
backed   by-claims  narrow   lines  broad  pair
  0.0%     0.0%      0.0%       5      0  scores
  0.0%     0.0%      0.0%       1      0  card
100.0%    66.7%    100.0%       6      0  summary
  0.0%     0.0%      0.0%       1      0  top
  0.0%     0.0%      0.0%       1      0  total
 42.9%    28.6%     42.9%      14      0  total (5 pairs)
```

`backed` and `by-claims` are the two percentages you saw above. `narrow` leaves out broad
claims, which are explained [below](#broad-claims). `lines` counts the non-blank lines,
and `broad` counts the broad ranges. Notice that the produced pairs show 0%: coverage
measures claims, and `card`, `top`, and `total` have none—their evidence is their
production. A project-wide figure is therefore meaningful only for documents you expect to
carry claims. To measure just those, pass them as targets: IDs, paths, or directories.

## Usage Coverage

`--used` looks at the other side of citations: how much of a source do claims select?

```console
$ evidence assess coverage --used scores --lines
used     matched  narrow   in-scope  excluded  broad  target
 20.0%    20.0%    20.0%         5         0      0  scores
unused        1 | alice,9
unused        2 | bob,5
unused        3 | carol,7
unused        4 | dave,4
matched       5 | erin,11
```

Only Erin's row is cited, because the summary's only reference to the table is for the
leader. `used` counts the lines selected by any claim, while `matched` counts only those
selected by current claims. `in-scope` and `excluded` are explained under [Scope](#scope).
Pass `--from PAIR` to count only the claims from specific pairs. For a directory subject,
`--files` outputs one row per file.

Low usage isn't necessarily a problem—a table can rightly be cited one row at a time. Usage
coverage is most useful on sources meant to be covered completely, such as a specification
that a document must address point by point. For that, Evidence provides requirements.

## Requirement Coverage

Suppose the summary was written against a brief listing what it must state. Add the brief
to the project and declare each point as a *requirement*:

```sh
cat > reports/brief.md <<'EOF'
# Report brief

## Total

State the team's total points.

## Leader

Name the player with the most points.

## Lowest

Name the player with the fewest points.
EOF

cat > reports/brief.md.evid <<'EOF'
version = 1
id = "brief"
title = "Report brief"

[storage]
encryption = false

[[extensions.assess.requirements]]
id = "total"
select = { heading = "## Total" }

[[extensions.assess.requirements]]
id = "leader"
select = { heading = "## Leader" }

[[extensions.assess.requirements]]
id = "lowest"
select = { heading = "## Lowest" }
EOF
```

A claim satisfies a requirement through a reference with `satisfies`. Add one to each of
the summary's claims:

```toml
[[claims]]
id = "total"
select = { heading = "## Total" }
evidence = ["total", { ref = "brief", select = { heading = "## Total" }, extensions.assess.satisfies = "total" }]

[[claims]]
id = "leader"
select = { heading = "## Leader" }
evidence = ["top", { ref = "scores", select = { lines = 5 } }, { ref = "brief", select = { heading = "## Leader" }, extensions.assess.satisfies = "leader" }]
note = "Line 5 of the scores is Erin's row."
```

Because the claims' definitions changed, pin them along with the new brief:

```console
$ evidence update --pin brief summary
Pinned brief  0 claim(s)
Pinned summary  2 claim(s)
$ evidence assess coverage brief --requirements
brief sha256:63b27f6c1779  66.7% of 3 requirement(s) matched
  matched        total                lines 3-6      summary#total (matched)
  matched        leader               lines 7-10     summary#leader (matched)
  none           lowest               lines 11-13
```

Two of the three requirements are met by matched claims, and the report names each claim.
Nobody has addressed the lowest scorer yet.

A reference that satisfies a requirement must select the requirement's exact range. If it
selects less—say, only line 5 of the brief—the claim is broken:

```text
broken   summary  reports/summary.md
  claim `total`: `brief#lines=5` must select exactly requirement `total` (heading=## Total) of `brief`; …
```

To check a requirement report against an earlier version of the source, pass `--revision`
with the version's full identifier.

## Scope

By default, an entire source counts toward usage coverage. Nobody needs to cite the
brief's title, so exclude it with a `[[extensions.assess.scope]]` entry in the brief's evidence file:

```toml
[[extensions.assess.scope]]
select = { lines = "1-2" }
exclude = true
note = "Title."
```

```console
$ evidence assess coverage --used brief
used     matched  narrow   in-scope  excluded  broad  target
 66.7%    66.7%    66.7%         6         1      0  brief
```

The excluded line is the title, leaving six non-blank lines in scope, four of which are
used. A scope entry without `exclude` *includes* a range instead; once a subject has an
including entry, only the included ranges count.

## Broad Claims

A claim that covers an entire document with a citation of an entire source makes coverage
look complete without saying which part supports what. Evidence calls such ranges *broad*.
A range is broad when it covers more than half of the non-blank lines of a file that has
at least 40 of them. Both thresholds are configurable: `extensions.assess.coverage.broad_share` (default
`0.5`) and `extensions.assess.coverage.broad_min_lines` (default `40`).

The summary is far too short to have broad ranges. To see one in action, lower the minimum
for this working copy only:

```console
$ evidence config set --local extensions.assess.coverage.broad_min_lines 1
```

Then add a claim stating that the whole page rests on the score table:

```toml
[[claims]]
id = "all"
select = { whole = true }
evidence = ["scores"]
```

After you pin it, the summary is fully backed by claims. However, `--broad` flags the new
claim and exits with status 1:

```console
$ evidence assess coverage summary --broad
broad: a range over 50% of the counted lines of a file of at least 1 lines
  broad summary#all  summary#1-11  6/6 lines (100%)
1 broad range(s), 1 not acknowledged
$ evidence assess coverage scores --broad
broad: a range over 50% of the counted lines of a file of at least 1 lines
  broad summary#all  scores#1-5  5/5 lines (100%)
1 broad range(s), 1 not acknowledged
```

On a document, `--broad` reports its broad claim ranges; on a source, it reports the broad
references to it. Broad ranges never count toward `narrow`. The "without broad claims"
figure on the first line of a report shows the backing you'd have without them—here, the
original 66.7%.

Sometimes a broad claim is legitimate, such as a summary that genuinely rests on its
source as a whole. Acknowledge it on the claim with a reason:

```toml
extensions.assess.broad = "The summary as a whole rests on the score table."
```

```console
$ evidence assess coverage summary --broad
broad: a range over 50% of the counted lines of a file of at least 1 lines
  broad (acknowledged) summary#all  summary#1-11  6/6 lines (100%)  — The summary as a whole rests on the score table.
1 broad range(s), 0 not acknowledged
```

The range is still reported and still left out of `narrow`, but `--broad` no longer
fails. The rest of the book assumes you removed the `all` claim and pinned the summary
again.

## Coverage Changes with the Sources

Because coverage counts only matched claims, it drops when sources change. Add a sixth
player, Frank, with 2 points, pin the table, and update. The total changes while Erin
still leads:

```console
$ evidence assess coverage summary --min 100
reports/summary.md sha256:5e12a6d5b760  66.7% backed (33.3% by matched claims, rest primary); without broad claims 66.7% (33.3%)
  matched 2  primary 2  stale 2  broken 0  uncovered 0  (non-blank lines)
  primary   lines 1-3
  uncovered lines 4
  stale     lines 5-8       total
  matched   lines 9-11      leader
  claim stale    total                    lines 5-8  `total` changed since the pin
  claim matched  leader                   lines 9-11
$ evidence assess coverage brief --requirements
brief sha256:63b27f6c1779  33.3% of 3 requirement(s) matched
  stale          total                lines 3-6      summary#total (stale)
  matched        leader               lines 7-10     summary#leader (matched)
  none           lowest               lines 11-13
```

`--min PERCENT` causes the command to exit with status 1 when the backed share falls below
the threshold (or the matched share when using `--requirements`). This makes coverage a
useful CI check alongside `evidence update`: it fails both when a document falls behind
its sources, as `evidence status` would show, and when someone adds a section with no
claims, which status can't detect. Pass `--json` to get the full report for custom checks.

To undo the experiment, run `evidence revert scores` and `evidence update`. The total goes
back to 36, the claim matches its pin again, and the summary is 100% backed once more.

Coverage tells you that claims exist and are current, but it can't tell you whether a
cited source actually supports what a claim says. That's the subject of the next section.
