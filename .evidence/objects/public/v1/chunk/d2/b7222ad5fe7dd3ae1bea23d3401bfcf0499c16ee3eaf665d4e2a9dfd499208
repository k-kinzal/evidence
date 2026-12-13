# Wiki conventions (shared by every evidence-wiki skill)

## A page is two files

```
wiki/terms/sbom.md        # the page (Markdown)
wiki/terms/sbom.md.evid   # its evidence file: [meta], [meta.wiki], [[evidence]]
```

Create both with the CLI, then write the Markdown:

```sh
evidence-wiki new wiki/terms/sbom.md --title "SBOM" --kind term \
  --alias "Software Bill of Materials" --category "Supply chain" \
  --description "A list of the components a piece of software is built from." \
  --author ai:claude
```

Every piece of knowledge in the project is a page, also data files: `sources/vulns.json` shows
as a table, an image as an image. Only Markdown pages are written by these skills.

Where pages go (relative to `pages` in `.evidence-wiki/wiki.toml`, usually `wiki/`):

| kind | path | id |
|------|------|----|
| article | `wiki/<topic>/<slug>.md` | from the path (`<topic>.<slug>`) |
| category | `wiki/categories/<slug>.md` | `categories.<slug>` |
| term | `wiki/terms/<slug>.md` | `terms.<slug>` |

Slugs are lowercase ASCII with `-`. For a non-ASCII title, choose an ASCII slug (romanize
or translate) and keep the real title in `--title`.

## The evidence file

```toml
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "terms.sbom"

[[evidence]]
id = "definition"
at = "heading:## Definition"                 # the part of this page the citation covers
from = ["ntia-minimum-elements#heading:## Definition"]
note = "Paraphrased from the NTIA document."

[meta]
title = "SBOM"
description = "A list of the components a piece of software is built from."
tags = ["supply-chain"]
author = "ai:claude"

[meta.wiki]
kind = "term"                                # article (default) | category | term
aliases = ["Software Bill of Materials"]     # other names; [[alias]] links here
categories = ["Supply chain"]                # category pages, by title, alias, or id
# hidden = true                              # retire a page without deleting it
```

- `at` on a page: `"heading:## Name"` (the section up to the next heading of the same level),
  `"lines:12-18"`, `"marker:name"` (between `<!-- span:name -->` and `<!-- /span:name -->`),
  or omitted for the whole subject. Prefer headings: they survive edits.
- `from` references other knowledge by path or id, optionally narrowed with shorthand
  (`"source#json:/findings/3"`, `"source#heading:## Section"`, `"source:file#lines:10-20"`) or
  object form (`{ ref = "source", path = "file", at = "json:/findings/3" }`).
- Every factual section is covered by an `[[evidence]]` entry citing the source it comes from.
  Sections that only connect pages (overviews, lists, "See also") need no `[[evidence]]` entry.
- Never write `[state]`; it is managed by `evidence`.

After writing, always:

```sh
evidence status             # parses, references and selectors resolve
```

Fix any diagnostics about the edited page, including selectors that no longer resolve.

## Links

- `[[Title]]`, `[[Title|shown text]]`, `[[Title#Section]]`. Titles and aliases match
  ignoring case, `_` versus space, and repeated spaces.
- Use the page id (`[[terms.sbom]]`) when a name is ambiguous (`evidence-wiki tool resolve
  '{"name": "…"}'` shows candidates).
- `[text](../other/page.md)` relative links also work; prefer `[[…]]`.
- `![[table page]]` embeds a table; `![[diagram.png]]` an image.
- Link the first mention of another page's title in a section, not every mention.

## Writing

- Start with a one-paragraph summary that stands alone; then sections with `##` headings.
- Diagrams: fenced `mermaid`, `dot`, or `vega-lite` blocks. A `vega-lite` spec can chart a
  table page with `"data": {"page": "<table page id>"}`.
- Keep to what the sources say. When sources disagree, say so and cite both.
- Write in the language the wiki already uses. Keep page titles in that language too.

## Finding things

```sh
evidence-wiki check --json                 # what is missing
evidence-wiki search <words> --json        # ranked pages
evidence-wiki grep "<exact text>"          # lines in all pages
evidence-wiki show <page> [--section S]    # metadata, outline, content
evidence-wiki tool links '{"page":"<id>"}' # link graph; also: evidence, resolve, browse,
                                           # list_pages, query_table, wiki_overview
evidence graph "MATCH (e:Evidence)"        # all evidence definitions
```

When the server runs, the same tools are available over MCP at `$EVIDENCE_WIKI_MCP`.
