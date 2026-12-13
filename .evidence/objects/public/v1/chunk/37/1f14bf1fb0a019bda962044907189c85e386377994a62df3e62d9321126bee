# evidence wiki

> An extension, installed separately with `cargo install --path experimental/evidence-wiki --features agent-execution`.
> `evidence wiki ARGS` runs `evidence-wiki ARGS`; see [Extensions](extensions.md).

## Name

evidence-wiki - A wiki over an Evidence project

## Synopsis

```text
evidence wiki [-C <project>] init [--pages <DIR>] [--no-skills]
evidence wiki [-C <project>] serve [--addr <ADDR>] [--no-agents]
evidence wiki [-C <project>] build [(-o | --out) <DIR>]
evidence wiki [-C <project>] check [--json] [--strict]
evidence wiki [-C <project>] search [--limit <N>] [--category <C>] [--tag <T>] [--under <PATH>]
                                    [--json] <word>...
evidence wiki [-C <project>] grep [--regex] [--under <PATH>] [--limit <N>] [--json] <pattern>
evidence wiki [-C <project>] show [--section <SECTION>] [--outline] <page>
evidence wiki [-C <project>] new --title <TITLE> [--id <ID>] [--kind <KIND>] [--alias <NAME>]...
                                 [--category <C>]... [--tag <T>]... [--description <TEXT>]
                                 [--author <NAME>] [--json] <path>
evidence wiki [-C <project>] agents [list | run <name>]
evidence wiki [-C <project>] skills [list | install [--dir <DIR>] [--force]]
evidence wiki [-C <project>] mcp
evidence wiki [-C <project>] tool (--list | <name> [<json>])
```

## Description

`evidence wiki` presents an Evidence project as a wiki. It reads the project's evidence
files, subjects, pins, and snapshots, and stores nothing of its own except its
configuration (`.evidence-wiki/wiki.toml`) and the state and logs of scheduled agents
(`.evidence-wiki/agents.json` and `.evidence-wiki/logs/`). Every piece of knowledge in the project
becomes a page:

- A Markdown subject is rendered as an article.
- A CSV, TSV, JSON, JSONL, or TOML subject is rendered as a sortable data table; when
  served over HTTP, it can also be queried with SQL.
- An image subject is displayed as an image.

The evidence file provides `[meta]` fields (`title`, `description`, `tags`, and `author`).
A `[meta.wiki]` table in the evidence file adds `kind` (`article` by default, `category`,
or `term`), `aliases` (alternate names that link to the page), `categories` (category pages
referenced by title, alias, or ID), and `hidden = true` (omits the page from listings and
search). Each page displays its citations: a `[n]` marker appears after the text covered by
a citation, and the end of the page lists each referenced passage, its location, the entry's
note, and either when it was pinned or whether its source has changed since. A page cited by
other pages lists those statements under *Evidence for*.

Pages link with `[[Title]]`, `[[Title|text]]`, `[[Title#Section]]`, and relative Markdown
links. Exact IDs and exact paths come first. Normalized names are ranked by
ID, title, alias, path, and filename stem. Normalization ignores case and collapses
underscores and repeated spaces. Links to missing pages are marked as missing and navigate to
search.

Pages under the `pages` directory (default `wiki/`) are the wiki's own pages; subjects
elsewhere in the project serve as sources. The maintenance report (`check`) looks for
Markdown files without an evidence file only inside the `pages` directory and reports
sources that no page links to or cites.

### Commands

`init`
: Initialize a wiki in the project containing the `-C` directory, creating the Evidence
  project first if none exists. Writes `.evidence-wiki/wiki.toml`, creates a home page
  (`PAGES/home.md` and `PAGES/home.md.evid`)
  unless an evidence ID `home` already exists, writes `.evidence-wiki/.gitignore` ignoring
  `agents.json` and `logs/`, and installs the bundled skills into `.claude/skills/`.
  Existing files are preserved and reported as `kept`, so `init` can be run again safely.

`serve`
: Serve the wiki over HTTP until interrupted, providing the rendered pages, a JSON API
  under `/api/`, MCP at `POST /mcp`, and live reload when files change. Starts the agent
  scheduler unless `--no-agents` is specified. On a loopback address, requests whose
  `Host` header is not `localhost`, `127.0.0.1`, or `::1` are rejected with HTTP `403`.
  Endpoints that execute code or modify state (SQL queries, running agents, and MCP)
  require a `POST` request with `Content-Type: application/json` and, if an `Origin`
  header is present, a matching origin. Every page sends a Content Security Policy
  restricting which resources pages may load. Confidential subjects are withheld.
  The `/files/` endpoint serves attachments linked or shown by published pages.

`build`
: Write the wiki as a static site into a directory for hosting or viewing via `file://`.
  The static site includes pages, search, categories, tags, and the maintenance report;
  data grids embed their first 20,000 rows. SQL queries, live reload, MCP, the JSON API,
  and agents are available only through `serve`. The output directory must not be the
  project root. The public site withholds confidential subjects, including from search
  results and cited passages. It copies attachments linked or shown by public pages.

`check`
: Report maintenance findings across the wiki. Each finding names the skill that
  addresses it: `problems` (evidence files that fail to parse), `stale` (pages whose
  health needs attention, excluding hidden pages and pages whose only status is `due`), `unpaired` (Markdown files in the `pages` directory
  without an evidence file), `wanted_pages` (links to missing pages), `ambiguous` (link
  names matching multiple pages), `wanted_categories`, `outdated_categories` (category
  pages that do not list all of their members), `uncategorized`, `unused_sources`,
  `term_candidates` (words used across multiple pages without a dedicated page),
  `unlinked_mentions` (occurrences of a page's title or alias in another page without a
  link), `orphans` (pages with no incoming links or category), and `uncited` (pages in the
  configured pages directory with no evidence citations).

`search`
: Search page titles, aliases, descriptions, and body text. Every word must match;
  `"quoted phrases"` match verbatim. Results are ranked.

`grep`
: Print lines from pages that contain a literal string or match a regular expression.

`show`
: Print a page as an agent reads it: metadata, evidence health, link counts, outline,
  and content (or a single section). Content is truncated at 100,000 characters.

`new`
: Create a new page: writes the Markdown file at `path` with an initial heading (and, for
  a category, a description and a `## Pages` section) unless the file already exists,
  along with its evidence file containing `[meta]` (`title`, `description`, `tags`,
  `author`) and `[meta.wiki]`. The ID defaults to the path within the `pages` directory with `/`
  replaced by `.` and the file extension removed (for example, `wiki/terms/sbom.md`
  becomes `terms.sbom`). Refuses to proceed if the path already has an evidence definition,
  the evidence file already exists, the ID is already in use or invalid, or the path falls
  outside the project.

`agents`
: `list` (the default) prints each configured agent with its interval, last run, and
  command. `run NAME` runs the named agent immediately in the foreground from the project
  root, logging identically to a scheduled run.

`skills`
: `list` (the default) prints the bundled skills; `install` writes them to disk.

`mcp`
: Run an MCP server over standard input and output using one JSON-RPC message per line.
  The wiki is reloaded before each message.

`tool`
: Invoke a single MCP tool from the command line with a JSON object of arguments and
  print its result. Available tools: `wiki_overview`, `search`, `read_page`,
  `list_pages`, `browse`, `links`, `resolve`, `grep`, `query_table`, `evidence`, and
  `maintenance`.

### Agents

The server runs agents declared in `[[agents]]` one at a time in the project root without
invoking a shell. An agent with an `interval` becomes due one interval after its last
start—or, if it has never run, one interval after the server starts. With
`at_start = true`, it also runs when the server starts if it has never run or is already
due. An agent without an `interval` runs only on demand: from `agents.html`, via
`POST /api/agents/NAME/run`, or via `evidence wiki agents run NAME`. A run is terminated
after its `timeout` (default one hour). Standard output and standard error are written to
`.evidence-wiki/logs/NAME/TIME-SEQ.log`, retaining the 20 most recent logs, and the last run
timestamp is saved in `.evidence-wiki/agents.json` so restarting the server does not
immediately re-run every agent.

Each run receives the agent's `env`, `EVIDENCE_WIKI_AGENT` (its name), and—when started
by the server—`EVIDENCE_WIKI_URL` and `EVIDENCE_WIKI_MCP` (the server's base URL and MCP
endpoint).

## Options

`-C <project>`, `--project <project>`
: Any directory inside the project. Defaults to the current directory. Accepted before or
  after any subcommand. Both `evidence wiki -C DIR` and `evidence -C DIR wiki` select
  `DIR`.

`-h`, `--help`; `-V`, `--version`
: Print help or the version.

### init

`--pages <DIR>`
: The directory for wiki pages, relative to the project root. Written to `pages` in the
  configuration. Defaults to `wiki`.

`--no-skills`
: Do not install the bundled skills.

### serve

`--addr <ADDR>`
: The address and port to listen on, such as `127.0.0.1:4000`. Defaults to
  `[server] addr`. On a non-loopback address, the `Host` check is not applied.

`--no-agents`
: Do not start the agent scheduler.

### build

`-o <DIR>`, `--out <DIR>`
: The output directory. Defaults to `_site`.

### check

`--json`
: Print the full report as JSON.

`--strict`
: Exit with status `1` when any findings are reported.

### search

`<word>...`
: The query. Words are joined with spaces.

`--limit <N>`
: Maximum number of results. Defaults to `10`.

`--category <C>`, `--tag <T>`, `--under <PATH>`
: Restrict results to pages in category `C`, with tag `T`, or whose path starts with
  `PATH`.

`--json`
: Print JSON.

### grep

`<pattern>`
: A literal string, or with `--regex`, a regular expression.

`--regex`
: Treat `pattern` as a regular expression.

`--under <PATH>`
: Restrict matches to pages whose path starts with `PATH`.

`--limit <N>`
: Maximum number of matching lines. Defaults to `100`.

`--json`
: Print JSON.

### show

`<page>`
: A page ID, title, alias, or path.

`--section <SECTION>`
: Print only this section, matched by heading text or anchor.

`--outline`
: Print only the metadata and outline.

### new

`<path>`
: The Markdown file path, relative to the `-C` directory, such as `wiki/terms/sbom.md`.
  Missing parent directories are created automatically.

`--title <TITLE>`
: The page title. Required.

`--id <ID>`
: The evidence ID. Defaults to an ID derived from the path.

`--kind <KIND>`
: `article`, `category`, or `term`. When omitted, `[meta.wiki] kind` is not written and the
  page defaults to an article.

`--alias <NAME>`, `--category <C>`, `--tag <T>`
: An alternate name, category, or tag. Each option may be repeated.

`--description <TEXT>`
: A one-line description. For a category page, this is also written as the body text.

`--author <NAME>`
: Written to `[meta] author` in the evidence file.

`--json`
: Print the created paths and ID as JSON.

### agents run

`<name>`
: The name of the agent to run.

### skills install

`--dir <DIR>`
: The target directory. Defaults to `.claude/skills` in the project root.

`--force`
: Overwrite existing files. When omitted, existing files are preserved.

### tool

`<name>`
: The name of the tool to run.

`<json>`
: Arguments as a JSON object. Defaults to `{}`.

`--list`
: List available tools.

## HTTP routes

| Method and path | Response |
|---|---|
| `GET /`, `/index.html`, `/all.html`, `/categories.html`, `/tags.html`, `/search.html`, `/maintenance.html`, `/agents.html` | Website pages |
| `GET /p/ID.html`, `/history/ID.html` | Page or history by exact ID |
| `GET /assets/PATH`, `/files/PATH`, `/search-index.js` | Bundled asset, published attachment, or generated search index |
| `GET /api/version`, `/api/pages`, `/api/page/NAME`, `/api/check` | Version string, visible page metadata, resolved page with `text`, or maintenance report |
| `GET /api/search?q=…` | `hits`, with optional `category`, `tag`, `under`, and `limit` (default 20, capped at 200) |
| `GET /api/agents`, `/api/agents/NAME/log` | Scheduler status, or `log` with up to 64 KiB from the latest log |
| `POST /api/query` | SQL results in `columns`, `rows`, `total`, and `truncated` (up to 5,000 rows) |
| `POST /api/agents/NAME/run` | `202` with `queued`, `404` for an unknown agent, or `409` when scheduling is disabled |
| `POST /mcp` | JSON-RPC reply, or an empty `202` response for a notification |

`HEAD` serves the same routes as `GET` with no response body. `/mcp` accepts
`POST` only and advertises it in the `Allow` header. POST requests require the
same origin and `Content-Type: application/json`. A body larger than 8 MiB or an
unreadable body receives `413`. JSON route errors have an `error` field except
where MCP sends a JSON-RPC error.

Responses set a content type, `X-Content-Type-Options: nosniff`, and
`Cache-Control: no-cache`. Versioned library assets use
`Cache-Control: public, max-age=31536000, immutable`. HTML adds
`X-Frame-Options: SAMEORIGIN`, `Referrer-Policy: no-referrer`, and the Content
Security Policy. The static HTML includes the policy as a meta tag. Scripts,
fonts and network requests are restricted to the wiki origin. Inline styles,
local WebAssembly compilation, and `data:` or `blob:` images are permitted.
The server constrains attachment responses with a separate sandboxed policy.

The search box suggests visible titles and aliases. The static search index
includes up to 4,000 characters of body text per page. The live agents page
refreshes its status automatically. The generated home overview shows up to ten
recently modified visible pages with a modification time.

## Configuration

`evidence wiki` reads `.evidence-wiki/wiki.toml`; if the file does not exist, defaults apply.
Unknown keys cause an error.

`lang`
: The language of the pages, used as the HTML `lang` attribute. Defaults to `en`.

`home`
: The front page, identified by title, alias, ID, or path. When omitted, the front page
  is a generated overview. `init` sets this to `home`.

`pages`
: The directory, relative to the project root, where wiki pages are stored. Defaults to
  `wiki`. Subjects outside it are treated as sources.

`exclude`
: A list of subject path prefixes excluded from the wiki. Defaults to empty.

`[server] addr`
: The address `serve` listens on. Defaults to `127.0.0.1:4000`.

`[check] term_pages`
: Minimum number of pages on which a word must appear without a dedicated page to be
  reported as a term candidate. Defaults to `3`.

`[check] mention_chars`
: Minimum character length for a name to be reported as an unlinked mention. Defaults to
  `3`.

`[check] limit`
: Maximum number of entries per list in the check report. Defaults to `50`.

`[[agents]]`
: A scheduled command with the following keys:

  - `name`: Unique identifier using letters, digits, `-`, `_`, and `.`. Required.
  - `run`: Program and arguments, executed without a shell. Required and non-empty.
  - `interval`: Time between scheduled runs, such as `6h` or `1d`. When omitted, the
    agent runs only on demand.
  - `timeout`: Duration after which a running agent is terminated. Defaults to `1h`.
  - `at_start`: Also run when the server starts if the agent has never run or is due.
    Defaults to `false`.
  - `enabled`: Set to `false` to retain the definition without scheduling it. Defaults
    to `true`.
  - `env`: Table of additional environment variables.

The project's Evidence configuration applies as usual to the knowledge that `evidence wiki`
reads.

## Output

`init` and `skills install` print `wrote PATH` or `kept  PATH (use --force to replace)` for each file. `new`
prints `created PAGE (new|kept) and EVID`, or with `--json`, an object containing `page`,
`evid`, `id`, and `existed`.

`check` prints a summary line, `N pages (A articles, C categories, T terms, S sources); F
findings` (where `sources` counts non-Markdown pages), followed by one line per finding
type showing its count, name, skill, and explanation. With `--json`, the report contains
`summary`, `actions` (each with `count`, `finding`, `skill`, and `why`), and one list per
finding type.

`search` prints `ID  TITLE  (PATH)` and an indented snippet per hit. With `--json`, it
prints `{"query": ..., "hits": [...]}` where each hit contains `id`, `title`, `kind`,
`path`, `line`, `snippet`, `matched` (the fields that matched), and `score`.

`grep` prints `PATH:LINE: TEXT`. With `--json`, it prints `{"lines": [...]}` where each
entry contains `id`, `path`, `line`, and `text`.

`show` prints `key: value` metadata, `outline:` with one indented line per heading
(`TEXT (#ANCHOR, line N)`), `---`, and the page content.

`agents list` prints `NAME every INTERVAL LAST COMMAND`. `agents run` prints
`ok (exit N); log: PATH` or `failed (...)`.

`tool` prints the tool's result, usually as JSON. `serve` logs to standard error.

## Exit Status

`0`
: Success.

`1`
: `check --strict` reported findings, or `agents run` executed an agent that failed or
  timed out.

`2`
: An error occurred, such as an unknown page or agent, invalid configuration, an existing
  evidence file for `new`, or an address that could not be bound.

## Examples

Initialize a wiki without installing skills, then run `init` again:

```console
$ evidence wiki init --no-skills
wrote .evidence-wiki/wiki.toml
wrote wiki/home.md
wrote wiki/home.md.evid
wrote .evidence-wiki/.gitignore
next: `evidence-wiki serve`, or `claude -p /evidence-wiki` to let an agent fill the wiki
$ evidence wiki init --no-skills
kept  .evidence-wiki/wiki.toml
kept  wiki/home.md
kept  wiki/home.md.evid
kept  .evidence-wiki/.gitignore
next: `evidence-wiki serve`, or `claude -p /evidence-wiki` to let an agent fill the wiki
```

The second run leaves all existing files unchanged.

Create a category page and a term page within it:

```console
$ evidence wiki new wiki/categories/supply-chain.md --title "Supply chain" --kind category --description "Software supply chain topics."
created wiki/categories/supply-chain.md (new) and wiki/categories/supply-chain.md.evid
$ evidence wiki new wiki/terms/sbom.md --title SBOM --kind term --alias "Software Bill of Materials" --category "Supply chain" --tag supply-chain --description "An inventory of software components." --author docs --json
{
  "evid": "wiki/terms/sbom.md.evid",
  "existed": false,
  "id": "terms.sbom",
  "page": "wiki/terms/sbom.md"
}
$ cat wiki/terms/sbom.md.evid
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "terms.sbom"

[meta]
title = "SBOM"
description = "An inventory of software components."
tags = ["supply-chain"]
author = "docs"

[meta.wiki]
kind = "term"
aliases = ["Software Bill of Materials"]
categories = ["Supply chain"]
```

The ID `terms.sbom` is derived from the path inside `wiki/`.

After writing a definition in `sbom.md` that links to `[[Supply chain]]`, adding a claim
that cites a source `ntia`, and pinning it with `evidence update --pin terms.sbom`:

```console
$ evidence wiki check
4 pages (2 articles, 1 categories, 1 terms, 0 sources); 4 findings
     1  outdated_categories  /evidence-wiki-update-category  category pages that do not list all their members
     1  unlinked_mentions    /evidence-wiki-link             mentions of other pages without a link
     1  orphans              /evidence-wiki-link             pages nothing links to and in no category
     1  uncategorized        /evidence-wiki-update-category  articles in no category: add `categories` to their [meta.wiki]
details: evidence-wiki check --json
```

The category page does not yet list `SBOM`, and the source `ntia` mentions "SBOM" without
linking to it. Pass `--strict` to fail a CI job when findings exist.

Search, grep, and read one section using an alias as the page name:

```console
$ evidence wiki search components
terms.sbom                       SBOM  (wiki/terms/sbom.md)
    An SBOM lists the components of a piece of software. See Supply chain.
ntia                             NTIA minimum elements  (sources/ntia.md)
    An SBOM is a formal record of the components used to build software.
$ evidence wiki grep --regex 'comp[a-z]+'
sources/ntia.md:5: An SBOM is a formal record of the components used to build software.
wiki/terms/sbom.md:5: An SBOM lists the components of a piece of software. See [[Supply chain]].
$ evidence wiki show "Software Bill of Materials" --section Definition
id: terms.sbom
title: SBOM
kind: term
path: wiki/terms/sbom.md
aliases: Software Bill of Materials
categories: Supply chain
tags: supply-chain
description: An inventory of software components.
evidence: ok (1 claims; call `evidence` for sources)
links: 1 out, 0 in
outline:
  SBOM (#sbom, line 1)
    Definition (#definition, line 3)

---
## Definition

An SBOM lists the components of a piece of software. See [[Supply chain]].
```

Query an MCP tool for a page's evidence, as an agent would:

```console
$ evidence wiki tool evidence '{"page":"terms.sbom"}'
{
  "author": "docs",
  "cited_by": [],
  "claims": [
    {
      "health": "matched",
      "id": "definition",
      "lines": "3-5",
      "note": null,
      "pinned_at": "2026-11-28T07:06:22.399315Z",
      "reasons": [],
      "sources": [
        {
          "id": "ntia",
          "ref": "ntia#heading:## Definition",
          "revision": null,
          "title": "NTIA minimum elements"
        }
      ],
      "text": "## Definition\n\nAn SBOM lists the components of a piece of software. See [[Supply chain]]."
    }
  ],
  "content": "editable",
  "health": "ok",
  "id": "terms.sbom",
  "primary": false,
  "productions": [],
  "reasons": [],
  "title": "SBOM"
}
```

Schedule an agent by adding the following to `.evidence-wiki/wiki.toml`:

```toml
[[agents]]
name = "hello"
run = ["sh", "-c", "echo agent=$EVIDENCE_WIKI_AGENT url=$EVIDENCE_WIKI_URL mcp=$EVIDENCE_WIKI_MCP greeting=$GREETING"]
interval = "1d"
at_start = true
env = { GREETING = "hi" }
```

`serve` runs it on startup:

```console
$ evidence wiki serve --addr 127.0.0.1:52931
evidence-wiki: serving /path/to/wiki at http://127.0.0.1:52931/ (MCP: http://127.0.0.1:52931/mcp)
evidence-wiki: 1 scheduled agent(s); see http://127.0.0.1:52931/agents.html
```

```console
$ cat .evidence-wiki/logs/hello/20261128T07065157601Z-0000.log
# agent hello (start)
# run: ["sh", "-c", "echo agent=$EVIDENCE_WIKI_AGENT url=$EVIDENCE_WIKI_URL mcp=$EVIDENCE_WIKI_MCP greeting=$GREETING"]
# started: 2026-11-28T07:06:51.57601Z

agent=hello url=http://127.0.0.1:52931/ mcp=http://127.0.0.1:52931/mcp greeting=hi

# finished: 2026-11-28T07:06:51.928893Z (exit status: 0)
$ curl -s -o /dev/null -w '%{http_code}\n' -H 'Host: evil.example' http://127.0.0.1:52931/
403
$ curl -s -X POST http://127.0.0.1:52931/api/query -d '{}'
{"error":"POST needs Content-Type: application/json from the same origin"}
```

The server rejected both the request with a foreign `Host` header and the `POST` without
a JSON content type.

Run agents manually, for example from `cron`:

```console
$ evidence wiki agents run hello
ok (exit 0); log: .evidence-wiki/logs/hello/20261128T070701204118Z-0000.log
$ evidence wiki agents run broken
failed (exit 4); log: .evidence-wiki/logs/broken/20261128T070702311907Z-0000.log
$ evidence wiki agents
hello            every 24h      last 2026-11-28 07:07 UTC (ok)  sh -c echo agent=$EVIDENCE_WIKI_AGENT url=$EVIDENCE_WIKI_URL mcp=$EVIDENCE_WIKI_MCP greeting=$GREETING
broken           every -        last 2026-11-28 07:07 UTC (failed)  sh -c exit 4
```

`broken` (`run = ["sh", "-c", "exit 4"]`, no interval) failed, so `agents run broken`
exited with status `1`.

## See Also

[Wikis](../book/tools/wikis.md), [Citing Knowledge](../book/basics/citing-knowledge.md),
[Checking Status](../book/basics/checking-status.md), [evidence update](evidence-update.md)
(`--pin`), [evidence status](evidence-status.md), [evidence graph](evidence-graph.md),
[Evidence File Format](guides/evid-format.md), [Writing Extensions](../book/customizing/extensions.md)
