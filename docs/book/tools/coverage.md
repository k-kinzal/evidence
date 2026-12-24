# Coverage

`evidence status` tells you whether the claims in a document are current. It says nothing
about the parts of the document that have no claims—a report can be "up to date" with a
single claim on its title while every figure in it is unsupported. *Coverage* measures
what status can't: how much of a document is backed by claims, how much of a source is
used by citations, and which ranges are too broad to serve as precise evidence.

Coverage is part of the `evidence-assess` extension, which you run as `evidence assess`.
It reads the project without modifying anything.

## Two Sides of Coverage

Coverage answers two related questions, from opposite sides of a citation:

- **Claim coverage**: How much of *this document* is backed by its claims? Every non-blank
  line of the document counts. A line is backed if a current (matched) claim covers it.
- **Usage coverage (`--used`)**: How much of *this source* do the citations in other
  documents actually select? A dataset where only one row is ever cited may hold far more
  than its readers rely on, or the citations may be pointing at the wrong rows.

```mermaid
flowchart LR
    subgraph summary["summary (claim coverage)"]
        u["lines 1-3<br/>uncovered"]
        t["lines 5-8<br/>claim total"]
        l["lines 9-11<br/>claim leader"]
    end
    subgraph scores["scores (usage coverage)"]
        r5["line 5<br/>erin,11"]
    end
    l -->|cites| r5
```

*Figure: Claim coverage looks at the citing document, while usage coverage looks at a cited
source.*

Both count non-blank lines, so they work on text subjects such as Markdown, plain text,
CSV, JSON, and TOML. A line counts once, no matter how many claims cover it.

## Claim Coverage

Ask how much of the summary is backed:

```console
$ evidence assess coverage summary
reports/summary.md sha256:5e12a6d5b760  66.7% backed; without broad claims 66.7%
  matched 4  suspect 0  stale 0  broken 0  uncovered 2  (non-blank lines)
  uncovered lines 1-4
  matched   lines 5-8       total
  matched   lines 9-11      leader
  claim matched  total                    lines 5-8
  claim matched  leader                   lines 9-11
```

The first line gives the document, its current version, and the result: 66.7% of its
non-blank lines are backed. The second line breaks the count down by status: `matched`
lines are covered by a current claim, `suspect`, `stale`, and `broken` lines by claims in those
states, and `uncovered` lines by nothing. Below that are the line ranges and claims. Only
*matched* claims count as backing—a stale claim still covers its lines, but they don't
count until the claim is pinned again.

`--lines` shows the status of every line, making the gaps easy to spot:

```console
$ evidence assess coverage summary --lines
reports/summary.md sha256:5e12a6d5b760  66.7% backed; without broad claims 66.7%
  matched 4  suspect 0  stale 0  broken 0  uncovered 2  (non-blank lines)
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

Without a target, `coverage` reports on every piece of knowledge in the project—one row
each, with a total at the end:

```console
$ evidence assess coverage
backed   narrow   lines  broad  id
  0.0%     0.0%       5      0  scores
  0.0%     0.0%       1      0  card
 66.7%    66.7%       6      0  summary
  0.0%     0.0%       1      0  top
  0.0%     0.0%       1      0  total
 28.6%    28.6%      14      0  total (5 subjects)
```

`backed` is the share of non-blank lines covered by matched claims. `narrow` leaves out
broad claims, which are explained [below](#broad-claims). `lines` counts the non-blank
lines, and `broad` counts the broad ranges. Notice that the produced knowledge shows 0%:
coverage measures manual citations, and `card`, `top`, and `total` have none—their
evidence is their command lifecycle. A project-wide figure is therefore meaningful only
for documents you expect to carry citations. To measure just those, pass them as targets:
IDs, paths, or directories.

If a claim is marked [`unreliable`](../../reference/guides/evid-format.md#unreliable-evidence-unreliable),
or rests on one that is, the report adds an `unreliable` line count and the reasons. The lines keep
their status, because the claim exists and is current. A line counts as covered when any claim
touches it, so for data with several values on a line, check the listed claims as well. All lines of
a generated subject count when an input is unreliable, unless its command reports the
[lineage](../../reference/guides/evid-format.md#narrowing-a-mark-through-a-command-lineage) of its output.

## Usage Coverage

`--used` looks at the other side of citations: how much of a source do claims select?

```console
$ evidence assess coverage --used scores --lines
used     matched  narrow   lines  broad  target
 20.0%    20.0%    20.0%       5      0  scores
unused        1 | alice,9
unused        2 | bob,5
unused        3 | carol,7
unused        4 | dave,4
matched       5 | erin,11
```

Only Erin's row is cited, because the summary's only reference to the table is for the
leader. `used` counts the lines selected by any claim, while `matched` counts only those
selected by current claims. Pass `--from TARGET` to count only the claims from specific
pieces of knowledge. For a directory subject, `--files` outputs one row per file.

Low usage isn't necessarily a problem—a table can rightly be cited one row at a time.
Usage coverage is most useful on sources meant to be covered thoroughly, such as a
specification or checklist that a document should address point by point.

## Broad Claims

A claim that covers an entire document with a citation of an entire source makes coverage
look complete without saying which part supports what. Evidence calls such ranges *broad*.
A range is broad when it covers more than half of the non-blank lines of a file that has
at least 40 of them. Both thresholds are configured under `[extensions.assess.coverage]`:
`extensions.assess.coverage.broad_share` (default `0.5`) and
`extensions.assess.coverage.broad_min_lines` (default `40`).

The summary is far too short to have broad ranges with the default minimum. To see one in
action, lower the minimum for this working copy only:

```console
$ evidence config set --local extensions.assess.coverage.broad_min_lines 1
```

Then add a whole-document citation stating that the whole page rests on the score table
(omitting `at` selects the whole document):

```toml
[[evidence]]
id = "all"
from = "scores"
```

After you pin it, the summary is 100% backed by claims. However, `--broad` flags the new
claim and exits with status 1:

```console
$ evidence assess coverage summary --broad
broad: a range over 50% of the counted lines of a file of at least 1 lines
  broad summary#all  summary#1-11  6/6 lines (100%)
1 broad range(s)
$ evidence assess coverage scores --broad
broad: a range over 50% of the counted lines of a file of at least 1 lines
  broad summary#all  scores#1-5  5/5 lines (100%)
1 broad range(s)
```

On a document, `--broad` reports its broad claim ranges; on a source, it reports the broad
references to it. Broad ranges never count toward `narrow`. The "without broad claims"
figure on the first line of a report shows the backing you'd have without them—here, the
original 66.7%. Adjust `[extensions.assess.coverage]` thresholds when a project needs
different limits, or narrow the selectors so each citation points to the specific section
or lines it supports. The rest of the book assumes you removed the `all` entry and pinned
the summary again.

## Coverage Changes with the Sources

Because coverage counts only matched claims, it drops when sources change. Add a sixth
player, Frank, with 2 points, pin the table, and update. The total changes while Erin
still leads:

```console
$ evidence assess coverage summary --min 60
reports/summary.md sha256:5e12a6d5b760  33.3% backed; without broad claims 33.3%
  matched 2  suspect 0  stale 2  broken 0  uncovered 2  (non-blank lines)
  uncovered lines 1-4
  stale     lines 5-8       total
  matched   lines 9-11      leader
  claim stale    total                    lines 5-8  `total` changed since the pin
  claim matched  leader                   lines 9-11
```

`--min PERCENT` causes the command to exit with status 1 when the matched share falls
below the threshold (both for claim coverage and for `--used`). This makes coverage a
useful CI check alongside `evidence update`: it fails both when a document falls behind
its sources, as `evidence status` would show, and when someone adds a section with no
claims, which status can't detect. Pass `--json` to get the full report for custom checks.

To undo the experiment, run `evidence revert scores` and `evidence update`. The total goes
back to 36, the claim matches its pin again, and the summary returns to 66.7% backed.

Coverage tells you that claims exist and are current, but it can't tell you whether a
cited source actually supports what a claim says. That's the subject of the next section.
