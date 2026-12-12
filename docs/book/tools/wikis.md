# Wikis

Evidence files and status output are written for the people who maintain knowledge. Most
people who *read* knowledge want something else: pages to browse, links to follow, a
search box, and a clear way to tell whether a statement can be trusted. The
`evidence-wiki` extension turns any Evidence project into a wiki that you can serve
locally or build as a static site. On every page, each statement shows its evidence and
whether that evidence is still current.

## A Wiki over a Project

An ordinary wiki stores its pages in a database, and its citations are links that keep
pointing at a page even after the page changes. `evidence-wiki` stores nothing of its own:

- **Every piece of knowledge is a page.** A Markdown subject becomes an article; a table,
  such as the score CSV, becomes a data grid.
- **The evidence file describes the page.** Its `[meta]` fields (`title`, `description`,
  `tags`, and `author`) become the page's metadata, and an optional `[meta.wiki]` table
  adds aliases, categories, and the kind of page.
- **Claims become footnotes.** Each claim gets a numbered marker after the text it covers.
  The page ends with the passage quoted from each source, along with when the claim was
  checked—or a notice that its source has changed since.

```mermaid
flowchart LR
    subgraph project["Evidence project"]
        knowledge["knowledge<br/>(subjects + evidence files)"]
        recs["records<br/>(pins, versions)"]
    end
    knowledge --> wiki["evidence wiki"]
    recs --> wiki
    wiki -->|build| site["static site<br/>_site/"]
    wiki -->|serve| server["local server<br/>pages, search, API"]
```

*Figure: The wiki is a view of the project. It reads the knowledge and its records and
produces pages. Nothing is stored outside the project's files.*

Because the wiki is only a view, keeping it current takes the same work you already do.
When a source changes, any wiki page that cites it shows the claim as no longer checked,
just as `evidence status` shows it as stale. Pinning the page brings it back up to date.

## Setting Up a Wiki

Run `evidence wiki init` in the score project:

```console
$ evidence wiki init
wrote .evidence-wiki/wiki.toml
wrote wiki/home.md
wrote wiki/home.md.evid
wrote .evidence-wiki/.gitignore
wrote .claude/skills/evidence-wiki/SKILL.md
wrote .claude/skills/evidence-wiki/conventions.md
wrote .claude/skills/evidence-wiki-page/SKILL.md
wrote .claude/skills/evidence-wiki-link/SKILL.md
wrote .claude/skills/evidence-wiki-update-category/SKILL.md
wrote .claude/skills/evidence-wiki-term/SKILL.md
wrote .claude/skills/evidence-wiki-ingest/SKILL.md
wrote .claude/skills/evidence-wiki-refresh/SKILL.md
next: `evidence-wiki serve`, or `claude -p /evidence-wiki` to let an agent fill the wiki
```

`init` writes the following:

- `.evidence-wiki/wiki.toml`, the wiki's configuration. It sets the front page (`home`), the
  directory where wiki pages live (`pages`, `wiki` by default), and the server's address.
- A front page, `wiki/home.md`, with its evidence file.
- `.evidence-wiki/.gitignore`, with a rule to keep the scheduler logs and state local.

- A set of skills in `.claude/skills/` for agents that maintain the wiki. Pass
  `--no-skills` if you don't want them.

The new front page is ordinary editable knowledge. Because the wiki is meant to be shared
with the rest of the project, declare it shareable as you did for the score table in
[Getting an Evidence Project](../basics/getting-a-project.md): set `visibility = "public"`
in `wiki/home.md.evid` and pin it:

```console
$ evidence update --pin home
Pinned home  0 claim(s)
$ evidence status
Everything is up to date.
```

## Pages and Sources

The `pages` directory matters for one reason: the wiki distinguishes *pages*, which are
written for the wiki and live under `wiki/`, from *sources*, which are all the other
knowledge in the project. Both are displayed, but maintenance treats them differently—a
source that no page uses is something to write about, while a page that nothing links to is
an orphan.

Create a page with `evidence wiki new`. It creates the Markdown file (unless it already
exists) along with an evidence file containing `[meta]` and `[meta.wiki]`:

```console
$ evidence wiki new wiki/season.md --title "Season" --alias "Spring season" --category "Reports" --description "How the spring season went."
created wiki/season.md (new) and wiki/season.md.evid
$ cat wiki/season.md.evid
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "season"

[meta]
title = "Season"
description = "How the spring season went."

[meta.wiki]
aliases = ["Spring season"]
categories = ["Reports"]
```

The ID comes from the path unless you pass `--id`. Next, write the page. `[[Team scores]]`
is a wiki link that resolves by ID, title, alias, and then path, ignoring case:

```sh
cat > wiki/season.md <<'EOF'
# Season

The [[Team scores]] list the points of every player this spring.

## Total

The team scored 36 points in all.
EOF
```

A wiki page is knowledge like any other, so give the statement a citation and make the
page shareable like the front page:

```toml
visibility = "public"

[evidence]
id = "total"
at = "heading:## Total"
from = "total"
```

```console
$ evidence update --pin season
Pinned season  1 claim(s)
```

`evidence wiki show` displays a page the way an agent reads it, with its metadata,
evidence health, links, and outline:

```console
$ evidence wiki show season
id: season
title: Season
kind: article
path: wiki/season.md
aliases: Spring season
categories: Reports
description: How the spring season went.
evidence: ok (1 claims; call `evidence` for sources)
links: 1 out, 0 in
outline:
  Season (#season, line 1)
    Total (#total, line 5)

---
# Season
…
```

`evidence wiki search` searches every page, sources included:

```console
$ evidence wiki search total
total                            total.txt  (reports/total.txt)

brief                            Report brief  (reports/brief.md)
    ## Total
summary                          Spring season summary  (reports/summary.md)
    ## Total
season                           Season  (wiki/season.md)
    ## Total
card                             card.txt  (reports/card.txt)
    erin leads with a team total of 36.
```

Pieces of knowledge without a `title`, such as `total`, are listed under their filename.
Give them titles to make the wiki easier to read.

## Checking What the Wiki Lacks

`evidence wiki check` reports what the wiki is missing as a list of findings:

```console
$ evidence wiki check
8 pages (4 articles, 0 categories, 0 terms, 4 sources); 9 findings
     1  wanted_categories    /evidence-wiki-update-category  categories without a page: create the category page
     2  unused_sources       /evidence-wiki-ingest           sources no page uses: summarize them into pages with claims
     2  unlinked_mentions    /evidence-wiki-link             mentions of other pages without a link
     2  orphans              /evidence-wiki-link             pages nothing links to and in no category
     2  uncategorized        /evidence-wiki-update-category  articles in no category: add `categories` to their [meta.wiki]
details: evidence-wiki check --json
```

Each line gives a count, the kind of finding, the skill that fixes it, and what it means.
`--json` lists the individual items. Here, for example, the `Reports` category that
`season` names doesn't have a page of its own yet, the summary mentions "Season" and
"Team scores" without linking to them, and the brief and summary aren't linked from
anywhere.

The most important finding is `stale`. Change the scores again by adding Frank, and
update. The season page now cites a total that has changed:

```console
$ evidence update
unchanged top/rank  subject unchanged sha256:036783d15446  input `table` changed (sha256:2885151e8532 -> sha256:1cbd5c457fad)
changed   total/sum  subject changed sha256:a2c6c14110a3  input `scores` changed (sha256:2885151e8532 -> sha256:1cbd5c457fad)
changed   card/render  subject changed sha256:9b7e065a29d7  upstream `total` changed in this run
Affected: season, summary
$ evidence wiki check --strict
8 pages (4 articles, 0 categories, 0 terms, 4 sources); 11 findings
     2  stale                /evidence-wiki-refresh          pages whose sources changed or whose claims are not pinned: revise the text, then pin
…
```

`--strict` exits with status 1 when there are findings, so a CI job can require a clean
wiki. Fixing a stale page is the same workflow you already know: revise the text, then
pin.

## Maintenance by Agents

The skills that `init` installed are instructions for an agent such as Claude Code. Each
skill handles one kind of finding: writing missing pages, linking mentions, keeping
categories up to date, turning unused sources into pages, and revising and repinning
stale pages. `/evidence-wiki` runs `check`, picks a few tasks, and hands them off to the
other skills.

This is where the wiki's design pays off. No matter who writes a page, it's held to the
same rules: its statements are claims, the claims cite sources down to a section or a
line, and any change to a source shows up as a stale page. You can check an agent's work
the same way as anyone else's—by reading its claims and their sources. The server
described below can also run these agents on a schedule. Running agents is outside the
scope of this book; see the extension's README in `experimental/evidence-wiki/` for details.

## Publishing the Wiki

`evidence wiki build` writes the wiki as a static site:

```console
$ evidence wiki build --out _site
wrote 22 pages and 0 files to /home/you/scores/_site
$ ls _site _site/p
_site:
all.html
assets
categories.html
history
index.html
maintenance.html
p
search-index.js
search.html
tags.html

_site/p:
brief.html
card.html
home.html
scores.html
season.html
summary.html
top.html
total.html
```

Each piece of knowledge becomes a page under `p/`. The build also generates indexes of all
pages, categories, and tags, a search page, a maintenance page with the `check` report, and
a history page for each piece of knowledge under `history/`. Links between pages are
relative, so the site needs no server and any static host can serve it. On `p/season.html`,
the total carries the footnote marker `[1]`. The Evidence section at the end quotes the
cited source (`36 — total.txt`) and shows when the claim was checked, while
`[[Team scores]]` becomes a link to `scores.html`. Build the site again after changing
Frank's score, and the same section reads "Changed since it was checked on 2026-11-28",
followed by the new total.

Every page carries a Content Security Policy that allows scripts, styles, fonts, and
images only from the site itself, so Markdown images pointing to external websites aren't
shown.

`evidence wiki serve` serves the same wiki from a local server, on
`http://127.0.0.1:4000/` by default. Pass `--addr` to set another address, and
`--no-agents` to disable the scheduled agents:

```console
$ evidence wiki serve --addr 127.0.0.1:4937 --no-agents
evidence-wiki: serving /home/you/scores at http://127.0.0.1:4937/ (MCP: http://127.0.0.1:4937/mcp)
```

Besides the pages, the server exposes a JSON API (such as `/api/search?q=total`) and an
MCP endpoint at `/mcp` for agents. The extension's README describes the server-only
features. The server stays running until you stop it, so shut it down when you're done.

The [`evidence wiki`](../../reference/evidence-wiki.md) reference lists every command and
option.
