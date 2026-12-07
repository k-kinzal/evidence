# Citing Knowledge

Productions cover knowledge that a command can generate, but much important knowledge isn't
like that—a report, an analysis, a decision record, or a handbook page. It's written by hand,
and it's only as good as the sources it rests on. In this section, you'll write such a
document and connect its statements to their sources so Evidence can tell you whenever a
source changes underneath them.

## Claims, References, and Pins

A footnote in a paper names its source, but it doesn't react when that source changes. If
the cited figure is corrected next year, nothing in the paper alerts its readers. A wiki
has the same problem: a link keeps pointing at the same page even after the page changes.
Evidence adds two things to a citation to fix this.

The first is precision. A *claim* ties part of your document—such as a section under a
heading—to the *references* that support it. A reference names another piece of knowledge
by ID and can also select only part of it, such as one line of a table or one section of a
document.

The second is a *pin*. When you pin a claim, Evidence records the exact version of
everything the claim cites, along with the claimed text itself. From then on, Evidence
compares the current versions against the pinned ones. If any of them change, the claim
becomes *stale*, and `evidence status` tells you which claim and which source.

```mermaid
flowchart LR
    subgraph summary["reports/summary.md"]
        c1["## Total<br/>claim total"]
        c2["## Leader<br/>claim leader"]
    end
    c1 -->|"cites (pinned at sha256:64aeb9975f23)"| total["total"]
    c2 -->|"cites (pinned)"| top["top"]
    c2 -->|"cites line 1 (pinned)"| scores["scores"]
```

*Figure: Each claim covers a section of the summary and cites what supports it. A pin
records the version of each cited source.*

This is the key difference from productions. Evidence can rebuild a produced result itself,
but it can't rewrite your prose. When something a document rests on changes, Evidence
doesn't update the document—it *reports* the change, and the document stays as it is until
you revise it or pin it again.

## Writing a Claim

Write a short season summary:

```sh
cat > reports/summary.md <<'EOF'
# Season summary

This page summarizes the team scores.

## Total

The team scored 25 points.

## Leader

Alice scored the most points, 9.
EOF
```

Then describe its claims in the evidence file:

```sh
cat > reports/summary.md.evid <<'EOF'
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "summary"

[[evidence]]
id = "total"
at = "heading:## Total"
from = "total"

[[evidence]]
id = "leader"
at = "heading:## Leader"
from = ["top", "scores#lines:1"]
note = "Line 1 of the scores is Alice's row."
EOF
```

Each manual `[[evidence]]` entry has:

- `id` (optional): A unique name within this evidence file. When omitted, Evidence derives
  the entry key from `at` (or `"whole"`).
- `at` (optional): The part of *this* subject that the citation covers. `"heading:## Total"`
  selects the section from that heading up to the next heading of the same or higher level.
  Omitting `at` selects the whole document.
- `from`: The reference or list of references that support the entry. `"total"` cites the
  whole of `total`, while `"scores#lines:1"` cites only line 1 of the table, Alice's row.
  References can use explicit IDs or paths (such as `"../data/scores.csv#lines:1"`).
- `note` (optional): Your reasoning or caveats. Evidence keeps it with the entry but
  doesn't interpret it.

The summary is editable—you wrote it, and nothing produces it.

### Selecting Part of a Document

The same selectors work in `at` for the claimed range and after `#` (or in `at`) on
references. Every selector accepts either shorthand `<kind>:<value>` strings or single-key
tables `{ <kind> = <value> }`:

| Shorthand | Object form | Selects |
|---|---|---|
| *(omit `at`)* | — | The whole document |
| `"lines:4-7"` or `"lines:4"` | `{ lines = "4-7" }` or `{ lines = 4 }` | Lines 4 to 7, or line 4. Numbering starts at 1, and both ends are inclusive. |
| `"heading:## Results"` | `{ heading = "## Results" }` | A Markdown section, up to the next heading of the same or higher level. The leading `#`s set the level. |
| `"json:/items/0"` | `{ json = "/items/0" }` | The JSON value at that pointer (RFC 6901); `jsonl:`, `yaml:`, and `toml:` work similarly. |
| `"xpath://item[@id='1']"` | `{ xpath = "//item[@id='1']" }` | An XML node; `css:` selects an HTML element. |
| `"csv:row=2-4"` | `{ csv = "row=2-4" }` | Records or cells (`cell=2,3`) in CSV or TSV (`tsv:`). |
| `"text:exact%20phrase"` | `{ text = "exact%20phrase" }` | A unique excerpt of source text. |
| `"marker:intro"` | `{ marker = "intro" }` | The lines between one containing `span:intro` and one containing `/span:intro`, in any comment syntax. |

Prefer the narrowest selector that still expresses what you mean. A heading survives edits
elsewhere in a document, whereas line numbers shift whenever a line is inserted above them.
Narrow citations also make Evidence less noisy, as you'll see shortly.

## Pinning Claims

A new claim hasn't been checked against anything yet:

```console
$ evidence status
stale    summary  reports/summary.md
  claim `total`: not pinned yet; run `evidence update --pin`
  claim `leader`: not pinned yet; run `evidence update --pin`
  #total not pinned yet; run `evidence update --pin`
  #leader not pinned yet; run `evidence update --pin`
```

A line starting with `#` names the claim by its address, `ID#CLAIM`.

Pinning is your statement: *I have read these sources, and they support this text.*
Evidence can't make that judgment for you—it records that you made it, and against which
versions. Check the total and top scorer against the text, then pin:

```console
$ evidence update --pin summary --dry-run
Would pin summary  2 claim(s)
$ evidence update --pin summary
Pinned summary  2 claim(s)
$ evidence status
Everything is up to date.
```

`--pin` takes IDs or paths, and `ID#CLAIM` pins a single claim. For example,
`evidence update --pin 'summary#total'` pins only the `total` claim (quote it so the shell
doesn't treat `#` as a comment). All claims named in one command are pinned together or not
at all. `--pin` never runs a production—it simply records what's there.

## When a Source Changes

Bob's score was recorded incorrectly: he scored 12, not 5. Fix the table and pin it:

```sh
cat > data/scores.csv <<'EOF'
alice,9
bob,12
carol,7
dave,4
EOF
```

```console
$ evidence update --pin scores
Pinned scores  0 claim(s)
$ evidence status
stale    top  reports/top.txt
  rank: input `table` changed (sha256:b2e86e68b320 -> sha256:199ff20c1f25)
stale    total  reports/total.txt
  sum: input `scores` changed (sha256:b2e86e68b320 -> sha256:199ff20c1f25)
```

The summary isn't listed yet, even though it cites `total` and `top`. Claims follow
*adopted* versions: `total` is stale, but its adopted version is still the old one, so the
claim still matches it. Run an update:

```console
$ evidence update
changed   top/rank  subject changed sha256:1a1707bb54e5  input `table` changed (sha256:b2e86e68b320 -> sha256:199ff20c1f25)
changed   total/sum  subject changed sha256:2115cdb6bfcf  input `scores` changed (sha256:b2e86e68b320 -> sha256:199ff20c1f25)
changed   card/render  subject changed sha256:a99ef2590dd6  upstream `total` changed in this run; upstream `top` changed in this run
Affected: summary
```

Productions are rebuilt automatically, while written documents aren't. `Affected: summary`
tells you that something the summary cites has changed, and `evidence status` shows exactly
what:

```console
$ evidence status
stale    summary  reports/summary.md
  claim `total`: `total` changed since the pin
  claim `leader`: `top` changed since the pin
  #total `total` changed since the pin
  #leader `top` changed since the pin
```

Notice the `leader` claim: it cites `top` and line 1 of `scores`, and although the table
changed, only line 2 was edited. Line 1—Alice's row—is unchanged, so it isn't reported.
Narrow citations pay off by limiting alerts to changes that actually touch what you rely on.

## Revising and Pinning Again

The summary is now out of date in two places. Rewrite it:

```sh
cat > reports/summary.md <<'EOF'
# Season summary

This page summarizes the team scores.

## Total

The team scored 32 points.

## Leader

Bob scored the most points, 12.
EOF
```

```console
$ evidence status
stale    summary  reports/summary.md
  claim `total`: the claimed range changed since it was pinned; `total` changed since the pin
  claim `leader`: the claimed range changed since it was pinned; `top` changed since the pin
  #total the claimed range changed since it was pinned
  #total `total` changed since the pin
  #leader the claimed range changed since it was pinned
  #leader `top` changed since the pin
```

Editing the text is itself a reason: the claimed range changed since it was pinned. That
works in the other direction too—if someone edits a pinned statement without touching its
sources, the claim becomes stale because nobody has checked the new wording yet.

The `leader` claim still cites Alice's row, which no longer supports it. Point it at Bob's
row (line 2) and update the note:

```toml
[[evidence]]
id = "leader"
at = "heading:## Leader"
from = ["top", "scores#lines:2"]
note = "Line 2 of the scores is Bob's row."
```

```console
$ evidence status
stale    summary  reports/summary.md
  claim `total`: the claimed range changed since it was pinned; `total` changed since the pin
  claim `leader`: the claim definition changed since it was pinned; the claimed range changed since it was pinned; `top` changed since the pin
  #total the claimed range changed since it was pinned
  #total `total` changed since the pin
  #leader the claim definition changed since it was pinned
  #leader the claimed range changed since it was pinned
  #leader `top` changed since the pin
$ evidence update --pin summary
Pinned summary  2 claim(s)
$ evidence status
Everything is up to date.
```

In short, a claim becomes stale whenever any of these occur:

- A cited source—or the selected part of a source—changes.
- The text covered by the claim changes.
- Its definition in the evidence file changes.
- It has never been pinned.

## Broken Claims

A claim is *broken* when Evidence can't resolve something it names. Rename the heading in
the summary from `## Leader` to `## Top scorer`, but forget to update the evidence file:

```console
$ evidence status
broken   summary  reports/summary.md
  claim `leader`: range heading:## Leader: heading `## Leader` not found
  #leader range heading:## Leader: heading `## Leader` not found
error[claim-broken] reports/summary.md.evid: evidence `leader`: range heading:## Leader: heading `## Leader` not found
$ evidence update --pin summary
Cannot pin summary  range heading:## Leader: heading `## Leader` not found
```

A broken claim can't be pinned, and the attempt exits with status 1. Other causes include a
reference to an ID or path that doesn't exist or a heading that now appears more than once.
Update the selector in the evidence file to `at = "heading:## Top scorer"` and pin again:

```console
$ evidence update --pin summary
Pinned summary  2 claim(s)
$ evidence status
Everything is up to date.
```

## Citing a Fixed Version

A reference normally follows the current version of its source, which is what you want when
you intend to keep up with it. Sometimes, though, you mean one specific version—"the budget
as approved in March," or here, the first total of the season, 10. Append `@sha256:...`
(or use the object form `{ ref = "total", revision = "sha256:..." }`) to cite a fixed
version:

```toml
from = "total@sha256:917df3320d778ddbaa5c5c7742bc4046bf803c36ed2b050f30844ed206783469"
```

A fixed reference never becomes stale, no matter how often its source changes. Keep two
requirements in mind:

- The revision must be the full identifier. For a file, that's `sha256:` followed by the
  full SHA-256 hash of its bytes—the twelve-digit prefixes in Evidence's output aren't
  enough.
- The version must already be stored in the project (for example, because you pinned it
  earlier). Otherwise, the claim is broken with `version sha256:… is not in the object
  store`.

## Citing Knowledge That Doesn't Exist Yet

A reference tells you when a source *changes*. It can't tell you when someone writes something
new that you would have cited. To be told about that, add a query to `from` that describes
where such knowledge would appear:

```toml
from = [
  "top",
  { query = "MATCH (c:Claim)-[:CITES]->(:Evidence {id: 'scores'}) RETURN c" },
]
```

This claim now also rests on every claim that cites `scores`. Pinning it records the ones that
exist today. When another document cites `scores`, the claim becomes `suspect`: nothing it was
checked against has changed, but there is something new to read. Revise the claim if it matters,
then pin it again. See [Queries](../../reference/guides/evid-format.md#queries-query) for other
ways to describe a space, such as a directory or your own tags.

You now have both kinds of knowledge connected into one graph. Next, you'll take a closer
look at the tool you've been using all along to inspect that graph: `evidence status`.
