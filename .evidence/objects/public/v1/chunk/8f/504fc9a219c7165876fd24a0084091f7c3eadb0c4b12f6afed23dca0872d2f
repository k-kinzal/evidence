# Extensions

AGENTS.md places Extensions alongside the Core that keeps knowledge current and reproducible.
Extensions implement a Core contract and the Client lets applications register and call them.
This chapter defines what that placement means and what an Extension may rely on. It covers
the wiki, the peer daemon, the reconciliation controller, and shell completion.
`evidence assess` measures coverage and records evaluations of citations, as specified in
[Verification](verification.md).

The CLI exposes explicitly supplied global options to extensions through
`EVIDENCE_JSON`, `EVIDENCE_COLOR`, and `EVIDENCE_VERBOSE`. The `-C` option sets the
extension process's working directory.

## What Makes Something an Extension

An Extension builds on the Core operations that keep knowledge current, reproduce it, and record it.
It implements Core's `Extension` trait. A Rust caller registers it with a client and receives
its typed response. The CLI exposes these features through separate `evidence-NAME` programs
using the [process adapter](interfaces.md#extensions). Removing an Extension removes access
to its feature. Existing records keep their meaning.

### Boundary of the Core

Core owns evidence definitions, provenance, exact version and selection resolution,
freshness, subject schema validation, and adoption. A caller gets the same resolution of a
current or fixed citation that Core uses. The caller constructs its own reports from those
facts. Coverage counts, wiki presentation metadata, and daemon admission rules belong to the
Extensions that define them.

The evidence definition has two uses. As a portable document, it preserves the generic `[meta]`
table opaque to Core. As a Core inspection result (`evidence_definition()`), `[meta]` is
cleared so the inspection of a pair exposes only the fields Core understands (`$schema`, `id`,
`subject`, `format`, `schema`, `visibility`, `evidence`, and `commands`). An Extension that
reads presentation metadata reads it from `[meta]` in the portable definition and chooses how
to interpret it; Extension configuration lives under `[extensions.NAME]` in `config.toml`.

| Interface | What it provides |
|---|---|
| `Extension` and the Client | A typed contract implemented by the Extension and invoked in the caller's directory |
| `Project::inspect` and claim capture | Subject bytes and file paths, snapshot and storage identities, claim ranges, resolved citations and freshness |
| `Project::show` | The definition, state, and direct relationships of a pair as understood by Core |
| `Project::graph` | The knowledge graph and GQL queries over it. Core evaluates them, because what a query in `from` selects decides freshness |
| `Project::record` and public object links | Atomic adoption, retention of input versions, and access to explicitly linked opaque bytes |
| `[meta]` in `.evid` and `[extensions.NAME]` in `config.toml` | Opaque metadata in evidence files and opaque configuration keyed by Extension name; each Extension validates and interprets its own values |
| CLI introspection | Command names from `--list-cmds` and options from `--completion-helper` |

### Derived Records

An Extension submits its payload with a namespace, the Evidence IDs that own it, and the
exact input snapshot identities and storage classes. Core stores the payload by its content
identity and keeps its input versions reachable during collection. The project journal adopts
the local registration with any companion files. Unknown or confidential input storage makes
the payload confidential. A confidential payload stays local.

During record capture, each owning pair's accepted history gains the new public object link.
The record carries the namespace, content identity, and shared manifest. Sync transfers the
manifest and object parts through Ledger. A reader resolves links through the pair's applied
ancestry and verifies the content identity before passing bytes to the Extension. The
Extension decides how to decode those bytes, whether they apply, and how to replay its work.

Public object links identify the Extension namespace that owns each derived record.

| Extension | Program | Adds | Its own files |
|---|---|---|---|
| assess | `evidence-assess` | verification of coverage and citations, and `.asse` evaluation reports | `<subject>.asse` (when `--record` is requested), `schemas/asse.schema.json` |
| wiki | `evidence-wiki` | a readable presentation of the knowledge graph, and its maintenance by agents | `.evidence/wiki.toml`, `.evidence/wiki/agents.json`, `.evidence/wiki/logs/` |
| daemon | `evidence-daemon` | serving the Ledger of one project over TCP | the `[extensions.daemon]` table of the configuration, and totals of what each address has sent |
| reconcile | `evidence-reconcile`, `reconciled` | background updates for multiple registered working trees | local registry and last pass summaries under the user's state directory |
| completions | `evidence-completions` | shell completion that follows what is installed | none |

## Experimental Applications

Experimental applications consume the same evidence facts as other clients. Each owns its
presentation and the interpretation of its domain data.

| Application | Evidence from Core | Application responsibility |
|---|---|---|
| Wiki | Pairs, subject versions, citations, and freshness | Page kinds, aliases, categories, links, and presentation |
| Workbench | Subjects, graph relations, freshness, history, and operation results | Navigation, review screens, and combining Core facts with assessment results |
| Knowledge | Command inputs, subject validation, citations, pins, and immutable history | Ontology, extraction and model policy, and queries over the domain graph |

A Knowledge graph is an ordinary Evidence subject. Describing an entity or relationship in that
graph uses ordinary Evidence entries selecting that part of the subject and citing its source,
or an automated command producing the graph subject and its paired `.evid` file from declared
`from` inputs. The same dependency, schema validation, and freshness rules apply to a graph
produced by a command and to editable subjects written by hand.

## The Wiki

The knowledge graph is built for machines to follow. The wiki presents the same graph for
people to read: every pair is a page, pages link to each other, and every statement on a
page can be traced to the passages it rests on and to whether it was checked against them.
The wiki adds no knowledge and keeps nothing that the project does not already hold. Its
pages, names, links, and categories come from subjects and evidence files, and everything it
says about evidence comes from the Core's records. A page therefore never says anything about
its evidence that `evidence status` would not say, and the wiki has no state that could fall
out of step with the files. When they change, the wiki is read again.

### Pages

Every pair of the project is a **page**, except pairs whose subject path lies under a prefix
the wiki's configuration excludes. A page is identified by the pair's evidence ID, and its
address is derived from that ID (`p/ID.html`). Because the model identifies a pair by its
Ledger ID rather than its path, a page keeps its address and its links when its subject moves.

The title of a page is `meta.title` from the evidence file, or else the first level-one heading
of a Markdown subject, or else the file name. Its description, tags, and author likewise come
from `[meta]` when present. How the page shows its subject follows from the subject's format:

| Subject | The page shows |
|---|---|
| Markdown | the rendered text |
| CSV, TSV, JSON, JSON Lines, TOML | the data as a grid that can be sorted, filtered, paged, and downloaded |
| an image | the image |
| other text | the text with line numbers |
| a directory | its files, each of which can be downloaded |
| binary, or text larger than 8 MiB | a link to download it |
| absent | a notice that the subject does not exist |

The wiki reads its presentation fields from `[meta]` in the evidence definition and validates
them when it builds the wiki. `evidence-wiki new` writes a page and its evidence file together:

```sh
evidence-wiki new wiki/terms/offside-rule.md --title "Offside rule" --kind term \
  --alias "Offside" --category "Rules" \
  --description "When a player may not receive the ball." --author ai:claude
```

```toml
# wiki/terms/offside-rule.md.evid, as written by the command above
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "terms.offside-rule"

[meta]
title = "Offside rule"
description = "When a player may not receive the ball."
author = "ai:claude"
kind = "term"
aliases = ["Offside"]
categories = ["Rules"]
```

| Key | Meaning |
|---|---|
| `kind` | `article` (the default), `category`, or `term`, a page that explains a word used across several pages |
| `aliases` | other names by which the page is found and linked |
| `categories` | names of the categories the page belongs to, resolved like links |
| `hidden` | the page is left out of listings and search and is not reported as needing maintenance, but can still be linked |

The kind says what a page is for, and the format says how it is shown; the two are
independent. A page also becomes a category, whatever its declared kind, as soon as another
page names it as one.

The configuration names a **pages directory**, `wiki/` by default, where pages written for
the wiki live and where new pages are created. It separates the wiki's own articles from the
sources they rest on, such as fetched data or documents. That separation matters only for
maintenance, which looks in the pages directory for articles and outside it for sources.

### Names and Links

A page is referred to by name in links, in categories, and in every tool that takes a page.
A name is resolved in a fixed order:

1. a page whose evidence ID is exactly the name,
2. a page whose subject path is exactly the name,
3. otherwise, after **normalization**, a page whose ID, title, alias, subject path (with or
   without its extension), or file name without its extension matches, preferring a match
   earlier in this list.

Normalization ignores case, treats `_` as a space, collapses runs of whitespace, and trims
the name, so that a name can be written as it reads in running text. Among matches of the
same kind, a visible page is preferred to a hidden one and a shorter path to a longer one, and
the order of IDs settles what remains, so a name always resolves to the same page.

A name that matches no page is **missing**. A link to it is shown as missing and leads to a
search for the name, because the reader's question is still worth answering. A name that
matches several pages equally well is **ambiguous**. The link still leads to the page the
order prefers, so that reading is not interrupted, but the ambiguity is a finding of the
maintenance report until someone links by ID or renames a page. In a project where the pages
`alice` and `bob` both have the title "Player":

| Written | Leads to | Because |
|---|---|---|
| `[[bob\|Bob]]` | `bob`, shown as "Bob" | exact ID |
| `[[season_REPORT]]` | the page titled "Season Report" | its normalized title |
| `[[Offside]]` | `terms.offside-rule` | its alias |
| `[[data/scores]]` | the page of `data/scores.csv` | its path without the extension |
| `[[alice#Career]]` | `alice`, at its section "Career" | exact ID, then the section |
| `[[Player]]` | `bob` (shorter path), reported as ambiguous | two titles match equally |
| `[[Total]]` | a search for "Total", reported as a wanted page | nothing matches |
| `[[scores.csv]]` | a search, reported as a wanted page | a file name with its extension is not a name |

Links are written as `[[Name]]`, `[[Name|label]]`, `[[Name#Section]]`, or `[[#Section]]` for a
section of the same page. Ordinary Markdown links to relative paths are resolved against the
directory of the page: a path that is a subject leads to its page, and a path to another file
in the project is an attachment that the site serves. `![[Name]]` embeds a page instead of
linking to it: a table page as a grid, an image page as the image. A Vega-Lite chart can take
its data from a table page by naming it.

### Categories

Membership in a category is declared by the member, in its `categories`, because a page
knows what it is about while a category cannot know what will be written. A category page
shows its own text followed by the list of its members, subcategories first, computed from
those declarations; the list is therefore always complete. A category that pages name but
for which no page exists is **wanted**. It is still listed among the categories, and the
pages that name it link to that list. Categories of category pages form a tree.

The computed list is complete, but the category page's own text is not, unless someone keeps
it so. A category page whose text does not link to every visible member is reported as
outdated, so that the text describing a category grows with it.

### Evidence on a Page

What distinguishes the wiki from an ordinary one is that the evidence of a page is part of
what the page says. The claims of a page are its manual evidence entries, and the wiki shows
each one with its state as [The Currency of Knowledge](freshness.md#the-state-of-a-claim)
defines it, in words a reader can act on:

| State of the claim | Its marker in the text | Its evidence says |
|---|---|---|
| matched | `[n]` | Checked on *date of the pin* |
| suspect | `[n]` | Related evidence was added since it was checked |
| stale, pinned before | `[n]`, marked as a warning | Changed since it was checked on *date* |
| stale, never pinned | `[n]`, marked as a warning | Not checked yet |
| broken | `[n]`, marked as an error | The source cannot be found |

The marker of a claim is placed after the last paragraph or list item that lies inside the
claimed part, or, when none lies inside it, after the innermost one that contains its last
line, so that it follows the statement it qualifies. The end of the page lists every claim
under **Evidence**: the section the claim covers, then for each citation the passage it
selects, quoted as plain text from the version the citation resolves to, with the page and
section or lines where the passage is, and finally the claim's note. A table source is
described by its rows and columns instead of being quoted. When the pair as a whole is not
`ok`, a notice above the text names its state, as
[The State of a Pair](freshness.md#the-state-of-a-pair) defines it, with the first reasons.

The graph is shown in the other direction too. A page that other knowledge cites lists under
**Evidence for** the statements of other pages that rest on it, by page and section, which is
the set of its incoming citation edges. A page's **History** lists, newest first, when its
statements were checked against their sources and when it was generated from them, which
statements were concerned, and who recorded it.

The pages never show files, paths, or evidence files. A reader trusts a statement because of
what it rests on, and where a subject happens to be stored is not part of that; the model
already treats the path as replaceable by identifying knowledge by its ID. The visual design
of pages, including the placement of the evidence, is described in
[`experimental/evidence-wiki/DESIGN.md`](../experimental/evidence-wiki/DESIGN.md).

### Rendering and Safety

Pages are written by people and agents, and their sources are often fetched from outside the
project, so the content of a page is untrusted. The site must never become a way to run code
in the reader's browser or to tell a third party what the reader is reading. Three rules
follow, and each closes one path.

Markdown is rendered with raw HTML escaped, except a small set of formatting tags written
without attributes, such as `<b>`, `<sup>`, `<kbd>`, and `<details>`. A link may lead to a
relative path, `http`, `https`, or `mailto`; any other scheme, such as `javascript:`, is
rendered inert. External links carry no referrer. Diagrams in fenced `mermaid`, `dot` or
`graphviz`, and `vega-lite` blocks, and mathematics in `$…$`, are drawn in the browser.

Nothing is loaded from another origin. The libraries that draw diagrams, charts, and
mathematics are compiled into the binary and served by the wiki itself, under paths that name
their versions, and only on pages that use them; their versions, licenses, and checksums are
recorded in `assets/vendor/SOURCES.md` of the crate. Every page carries a Content Security
Policy that enforces this:

| Directive | Allows |
|---|---|
| `default-src` | nothing |
| `script-src` | the wiki's own scripts, and compiling WebAssembly for Graphviz |
| `style-src` | the wiki's own stylesheets, and inline styles, which the drawing libraries produce |
| `img-src` | the wiki's own images, `data:` and `blob:` |
| `font-src`, `connect-src`, `form-action` | the wiki itself |
| `base-uri`, `object-src` | nothing |
| `frame-ancestors` | the wiki itself (sent only by the server, since a page cannot declare it) |

A Markdown image with a URL of another origin is therefore written into the page but never
fetched. Files that the site serves, such as images and attachments, are sent with a policy
that sandboxes them, and HTML, XML, and Markdown files are sent as plain text, so that no file
can run script on the wiki's origin even when it is opened directly.

Confidentiality applies to the wiki as to everything derived from content. The wiki shows a
participant the content that participant holds. A static site, or a server that others can
reach, passes that content on, so the content of confidential knowledge must not be written
into a static site or served beyond its holder; its page shows the structure, which is public,
and that its content is withheld. Likewise only the files that pages show or link to are
published.

### Search and Grep

Search takes terms separated by whitespace, keeps `"quoted phrases"` together, and finds the
visible pages in which every term occurs, ignoring case, in the title, aliases, tags,
categories, path, description, headings, or text. Results are ranked: a page whose title or
ID is the whole query comes first, then one with such an alias, and otherwise terms count for
more in the title than in an alias, a tag, a category, the description, a heading, the path,
and the text, in that order. Each result carries a snippet around the first match and the
line it is on. Results can be narrowed to a category, a tag, or a path prefix.

Grep finds exact lines instead. It takes a literal string or a regular expression, ignores
case, searches every text page that is not hidden, including tables, and reports each line with its page and line
number, so that an agent can find every place a fact is stated before it changes one.

```console
$ evidence-wiki search alice bob
report                           Season Report  (wiki/report.md)
    ## Alice
scores                           Scores  (data/scores.csv)
    bob,7
$ evidence-wiki grep --regex '^bob,\d'
data/scores.csv:2: bob,7
```

### Static Site and Server

The wiki can be written out as a static site with `evidence-wiki build` or served over HTTP
with `evidence-wiki serve`. Both produce the same pages from the same HTML, and every URL is
relative, so the static site works when opened from the file system. A build writes into its
output directory, which must not be the project root, overwrites the files it writes there,
and withdraws obsolete files listed in its previous export inventory. The server adds
what a set of files cannot have:

| | Static site | Server |
|---|---|---|
| pages, listings, categories, tags, history, maintenance report | yes | yes |
| search | in the browser, over an index written with the site that holds the beginning of each page's text | over the full text, falling back to the browser's index |
| tables | grids of the rows embedded in the page | the same, and read-only SQL over all rows |
| following changes | build again | re-reads changed files, checking at most once a second and in full at least once a minute; open pages reload |
| JSON API, MCP over HTTP | no | yes |
| scheduled agents and their page | no | yes |

### The Server's Security Model

The server is meant for one machine. It listens on `127.0.0.1:4000` by default and has no
notion of users or passwords. Its defenses are aimed at the one attacker that can reach a
loopback server anyway: a web page in the reader's own browser. While it listens on the
loopback interface, it refuses every request that names a `Host` other than `localhost`,
`127.0.0.1`, or `::1`, so that a hostile domain resolved to the loopback address cannot read the wiki. Every
request that executes something, an MCP call, an SQL query, or the start of an agent, must be
a `POST` with `Content-Type: application/json`, and if it carries an `Origin`, that origin must
name the server's own host and port. A browser cannot send such a request from another origin
without first asking permission, which the server never grants, and an HTML form cannot
produce it at all. Reading stays possible by `GET`, and nothing that runs anything is reachable
that way. Request bodies are limited to 8 MiB.

| Request to a server on `127.0.0.1` | Answer |
|---|---|
| `GET /` with `Host: evil.example` | 403, unexpected Host |
| `POST /mcp` with `Content-Type: text/plain` | 403 |
| `POST /mcp` with JSON and `Origin: http://evil.example` | 403 |
| `POST /mcp` with JSON from the same origin | the JSON-RPC answer |
| `GET /mcp` | 405 |
| `POST /api/query` with `DELETE FROM t` | 400, only read-only statements are allowed |

Executing does not mean changing. SQL runs on a copy of the table's rows in an in-memory
database that accepts only read-only statements, and every MCP tool only reads. The only
requests with an effect are those that start a configured agent. Because there is no
authentication, a server told to listen on another interface serves every page to anyone who
can reach it, and the Host check, which only makes sense for loopback, no longer applies.

### Maintenance by Agents

A wiki decays unless someone tends it: links come to point at nothing, statements fall
behind their sources, and pages end up in no category. The wiki is designed so that agents do
this work, and it gives them four things: tools to read the wiki, a report of what it lacks, a
skill for each kind of finding, and a scheduler that runs them. None of these makes a
judgment. Agents edit pages and evidence files like any author, and what they judge enters
the record only by pinning through the Core, so the rule that a judgment is recorded only by
whoever made it holds for agents too.

#### Tools for Agents

The tools are offered over MCP, as JSON-RPC messages one per line on standard input and
output (`evidence-wiki mcp`) and as `POST` requests to `/mcp` on the server, where a batch of
messages is answered in order. Each tool can also be run from the shell with
`evidence-wiki tool NAME 'ARGS'`. Before a message is answered, the wiki is read again if
its files have changed, so a tool sees the files as they are.

| Tool | Answers |
|---|---|
| `wiki_overview` | where to start: counts, the home page, categories, tags, top directories |
| `search`, `grep` | ranked pages; exact lines |
| `read_page` | a page's metadata and outline, and its content, by section or in slices |
| `list_pages`, `browse` | pages filtered by category, tag, path, or kind; directories |
| `links`, `resolve` | links in both directions, categories, members; what a name means and whether it is ambiguous |
| `query_table` | one read-only SQL statement over table pages |
| `evidence` | a page's state with reasons, every claim and its sources, how the page is produced, and what cites it |
| `maintenance` | the maintenance report |

Unlike the pages, the tools give paths and IDs, because an agent has to edit the files.

#### The Maintenance Report

`evidence-wiki check` reports what the wiki lacks. Each kind of finding names the skill that
handles it, and the kinds are listed most important first, because wrong information is worse
than missing information and missing information is worse than poor organization:

| Finding | Means | Skill |
|---|---|---|
| `problems` | evidence files the Core cannot read | fixed by hand, through `/evidence-wiki` |
| `stale` | visible pages whose state is worse than `due` | `/evidence-wiki-refresh` |
| `unpaired` | Markdown files in the pages directory without an evidence file | `/evidence-wiki-page` |
| `wanted_pages` | links to names that match no page | `/evidence-wiki-page` |
| `ambiguous` | links whose name matches several pages equally well | `/evidence-wiki-link` |
| `wanted_categories` | categories named by pages but without a page | `/evidence-wiki-update-category` |
| `outdated_categories` | category pages whose text does not link to all their members | `/evidence-wiki-update-category` |
| `unused_sources` | pages outside the pages directory that nothing links to, reads, or cites | `/evidence-wiki-ingest` |
| `term_candidates` | words used on several pages that resolve to no page | `/evidence-wiki-term` |
| `unlinked_mentions` | a title or alias of another page in the text without a link to it | `/evidence-wiki-link` |
| `orphans` | Markdown pages other than the home page that nothing links to and that are in no category | `/evidence-wiki-link` |
| `uncategorized` | Markdown pages other than categories and the home page that are in no category | `/evidence-wiki-update-category` |
| `uncited` | Markdown pages in the pages directory, other than categories and the home page, with no evidence entries | `/evidence-wiki-refresh` |

A word is a term candidate when it is emphasized as `**strong**` or looks like an acronym, a
capitalized phrase, or a run of katakana or kanji, and occurs on at least `term_pages` visible
Markdown pages, 3 by default. A mention counts only for names of at least `mention_chars`
characters, 3 by default, and a Latin name only where it does not continue into a longer word.
Each list holds at most `limit` entries, 50 by default.

The report depends only on the project's files and records, so it is the same whenever it is
made from the same ones, down to the order of its entries. This is what lets an agent use it as a measure: it
reads the report, does its work, and reads it again to see that the findings it addressed are
gone and no new ones appeared. With `--json` the report is the full document, also served at
`/api/check` and by the `maintenance` tool; with `--strict` the command exits with status 1
when there is any finding, so that the report can gate a change.

#### Skills

A **skill** is a written procedure an agent follows for one kind of maintenance. The skills
are embedded in the binary and installed into `.claude/skills/` of the project, where an agent
finds them; installing keeps existing files unless asked to replace them, so a project can
adapt its skills. `/evidence-wiki` is the dispatcher: it reads the report, chooses a small
batch of the most important tasks, three by default, hands each to the skill for its finding,
and verifies the result by reading the report again. Every skill follows the same shared
conventions, and two of them follow directly from the purpose of the wiki: a statement that
cannot be backed by a source is left for a person rather than invented, and a page is never
deleted but hidden, with its name kept as an alias of the page that replaces it, so that links
to it still lead somewhere.

#### The Scheduler

The server runs the agents declared as `[[agents]]` in `.evidence/wiki.toml`. An agent is a
command, run without a shell in the project root with standard input closed. Agents run one
at a time, because they edit the same files. A run is due its interval after the agent last
started, or after the server started if it never ran; an agent without an interval runs only
when asked, from the agents page, the API, or `evidence-wiki agents run NAME`, which runs it
once in the foreground. When each agent last ran is kept in `.evidence/wiki/agents.json`, so a
restarted server does not run everything again. A changed list of agents takes effect without
a restart.

```toml
[[agents]]
name = "maintain"
run = ["claude", "-p", "/evidence-wiki", "--permission-mode", "acceptEdits"]
interval = "6h"
timeout = "1h"
```

| Key | Meaning |
|---|---|
| `name` | unique; letters, digits, `-`, `_`, `.` |
| `run` | the program and its arguments; not empty |
| `interval` | time between runs; without it, only on request |
| `timeout` | the run is killed after this long; one hour by default |
| `at_start` | also run when the server starts, if the agent never ran, is overdue, or has no interval |
| `env` | additional environment variables |
| `enabled` | `false` keeps the definition without scheduling it |

A run started by the server receives `EVIDENCE_WIKI_URL` and `EVIDENCE_WIKI_MCP`, the
addresses of the server and of its MCP endpoint, and every run receives `EVIDENCE_WIKI_AGENT`,
its own name. The output of each run is kept in `.evidence/wiki/logs/NAME/`, the latest 20
runs per agent. Records and logs describe one machine, and initializing a wiki excludes them
from version control.

#### Setting Up a Wiki

`evidence-wiki init` creates the Evidence project if there is none, then writes
`.evidence/wiki.toml`, a home page in the pages directory, the exclusion of the agents' records
and logs, and the skills. Files that already exist are kept. The configuration is shared with
the project and rejects unknown keys:

| Key | Default | Meaning |
|---|---|---|
| `lang` | `en` | the language of the pages |
| `home` | none, an overview is generated | the front page, by name |
| `pages` | `wiki` | the pages directory |
| `exclude` | none | subject path prefixes left out of the wiki |
| `[server] addr` | `127.0.0.1:4000` | where the server listens |
| `[check]` | `term_pages = 3`, `mention_chars = 3`, `limit = 50` | the thresholds of the maintenance report |
| `[[agents]]` | none | the scheduled agents |

`evidence-wiki` exits with status 0 on success, 1 when `check --strict` finds something or an
agent run fails, and 2 when it cannot run.

## The Daemon

Participants synchronize by transferring records, and [The Ledger](ledger.md#participants-and-synchronization)
defines what a transfer is. A transfer between worktrees or through a bare peer needs a shared
file system. `evidence daemon` serves the Ledger of one project over TCP instead, so that a
peer can be reached by address. It is an Extension because serving is not needed to record or
update knowledge: every participant can do both without ever reaching another.

### What the Daemon Serves

The daemon serves the project that contains its directory, a worktree or a bare peer, on the
address given by `--listen`, `127.0.0.1:7467` by default. Peers name it as a remote
`tls://HOST:PORT`, where the port defaults to 7467. It serves only the Ledger: the records of
the project and the objects in its store. It never reads or changes working files, runs
commands, merges, or resolves conflicts, because AGENTS.md leaves what to accept and how to
advance history to each receiving side. A daemon is not an authority; it is a place where
records can be fetched and, if so configured, left.

### Fetching Records

A fetch asks for the records of one branch, optionally limited to some evidence IDs together
with everything they depend on, and always closed under their ancestors, so that every record
received has its history. Rather than send the whole set, the two sides compare **ranges** of
record IDs by fingerprint. A range is the set of IDs with a given hexadecimal prefix, and its
fingerprint is a hash of its sorted IDs. Where the counts and fingerprints agree, the range is
already held; where they differ, a range of at most 64 IDs is listed and a larger one is split
into its sixteen subranges. Only the records found missing are transferred, and the content
they need is then fetched object by object. Since records and objects are identified by their
content, the receiver checks each against its ID and the received graph against itself, and
trusts neither the daemon nor the path the bytes took.

```mermaid
sequenceDiagram
    participant C as participant
    participant D as daemon
    D->>C: ready
    C->>D: scope: branch main, targets
    D->>C: ready
    loop until every range agrees or is listed
        C->>D: range with prefix p
        D->>C: count and fingerprint, and the IDs if at most 64
        Note over C: equal: already held<br/>listed: note the unknown IDs<br/>otherwise: split into p0 … pf
    end
    C->>D: record ID, for each unknown ID
    D->>C: the record
    C->>D: object key, for each object a record needs
    D->>C: the object, or missing
    Note over C: verifies IDs and the graph,<br/>then decides what to adopt
```

### Pushing Records

A daemon receives records only when its configuration says so, and only from the addresses it
names for a branch. The `[extensions.daemon]` table of the project's configuration is read once, when the
daemon starts:

```toml
[extensions.daemon]
receive = true
[extensions.daemon.write]
main = ["127.0.0.0/8"]       # addresses or networks that may push to branch main
"*" = ["192.0.2.10"]         # the fallback for every other branch
```

An offered record passes the checks in this order. A failed check ends the push with an error,
except that a record the daemon already holds is merely acknowledged:

```mermaid
flowchart TD
    offer(["a record is offered"]) --> receive{"receiving enabled?"}
    receive -- no --> ro["refused: the daemon is read-only"]
    receive -- yes --> known{"record already held?"}
    known -- no --> fetch["the record is sent and checked against its ID"]
    known -- yes --> branch
    fetch --> branch{"the sender's address may write<br/>to the record's branch?"}
    branch -- "no, record already held" --> noop["accepted, nothing added"]
    branch -- "no, record new" --> denied["refused: push to the branch is denied"]
    branch -- yes --> edges{"parents held and of the same ID,<br/>merge ancestor valid?"}
    edges -- no --> invalid["refused: invalid record"]
    edges -- yes --> objects["the objects it lacks are requested"]
    objects --> stored["record stored; reports whether it was new<br/>and whether its content is complete"]
```

The order is chosen so that the cheaper and more fundamental question is always asked first.
A daemon that does not receive reads nothing that is offered. The branch can be checked only once the record,
which names it, has been read. No content is requested for a record that may not be written or
whose place in history is invalid. A record is accepted even when the sender does not have all
of its content, because the Ledger transfers the existence and structure of a record
whose content cannot be transferred, and the record says that its content is incomplete. Like
every transfer, a push only adds. It never replaces or removes a record, so no push can rewrite
the history the daemon holds.

### Resource Limits

A daemon that others can reach must not be exhausted by them. Its limits:

| Limit | Value |
|---|---|
| sessions served at once | 32; further connections are closed |
| an idle connection | closed after 30 seconds without reading or writing |
| one message | 16 MiB; one record 4 MiB |
| everything one push session may send | `push_bytes`, 256 MiB by default |
| everything one address may ever send | `peer_bytes`, 4 GiB by default, counted across restarts |

The daemon exits with status 1 when it cannot start, for example because its directory does
not exist or its address is in use.

### Transport Authentication

A listener outside loopback requires a TLS identity. Both participants verify the peer's
certificate chain against their configured CA using TLS 1.3. Clients also verify the
server name. Each process reads its CA, certificate chain and private key from the PEM
files named by `EVIDENCE_TLS_CA`, `EVIDENCE_TLS_CERT` and `EVIDENCE_TLS_KEY`.
Use `tls://HOST[:PORT]` for such connections. A loopback listener without a TLS identity
accepts local clients using `tcp://127.0.0.1[:PORT]`.

An admitted client can fetch record headers and shared objects. Visibility policies and
dual-wrapped DEK replay keys govern access to confidential payloads. Pushes also require the
daemon's receive setting and an address rule for the offered branch.

## Reconciliation

One `reconciled` process per local state directory schedules updates for explicitly registered
working trees. The registry identifies a working tree by its canonical root. The daemon runs
the first pass at startup or registration, then waits the polling interval after each
completion. An operator can queue an earlier pass. Each working tree has at most one active
pass, and other working trees can proceed while a pass runs or fails. The control CLI can
change the registry while the daemon is stopped. Unregistering a working tree prevents future
passes and allows a pass already started to finish.

### Decisions and Records

A pass asks Core to perform an ordinary [update](updating.md). It uses the working tree's
current branch and command definitions. Each external acquisition is a command whose `run`
fetches data and whose `[commands.<name>.reproduce]` records version locators. Set
`[commands.<name>.refresh].interval` when the source needs polling. The daemon's polling
interval determines when Core next has a chance to check whether that command is due.
Derived commands, including commands that invoke an AI tool, declare their `from` inputs the
same way. Core schedules them in dependency order, checks results against declared schemas and
verification commands, and records adoptions atomically. Written knowledge uses manual evidence
entries. When they go stale, the controller reports the claims that need review. A person can
revise the subject or pin the reviewed citations through Core. Core also reports working
subject schema violations as findings for the relevant evidence ID. They require attention
even if no command is due. A command whose candidate fails its schema contributes a failed run
and retains its prior adopted version.

The command definition and its run record describe the generation method and the exact
input snapshots. Core links an adopted version to its predecessor and handles confidentiality
and [reproduction](reproduction.md) as it does for a foreground update. The reconciliation
registry is operational state. Its pass summaries are local, replaceable, and independent of
the version records. A pass reporting `current` describes Core's freshness findings at that
point in time. The basis for assessing a claim remains its citations and any evaluation report.

### Local Control

Registration authorizes unattended execution of the working tree's command, verification,
and reproduction lifecycles as the daemon user. The default uses locally held records. A
registration with `--sync` also allows Core to fetch and adopt updates from its configured
peers, whose definitions can then run. The state directory is local to the controlling user.
Core's project lock arbitrates between a pass and foreground mutations. The next scheduled
pass can retry a busy project and recover interrupted adoptions through the journal.

## Completions

`evidence completions SHELL` prints a completion script for `bash`, `zsh`, or `fish`, and exits
with status 2 for any other shell. A script contains no list of commands or options. It asks
the installed binary each time, through the description of itself that the CLI provides:

| To complete | The script asks |
|---|---|
| a command name | `evidence --list-cmds`: the built-in commands and the Extensions on the `PATH` |
| a `config` subcommand | `evidence config --list-cmds` |
| an option | `evidence COMMAND --completion-helper` |
| whether a name is an Extension | `evidence --list-cmds=builtins` |

The arguments of `-C` and `--directory` are completed as directories, those of `--color` as
`auto`, `always`, and `never`, and the targets of `init` and `update` as paths. Because nothing
is fixed in the script, completion follows whatever version and Extensions are installed,
without generating the script again.

An Extension's own arguments are not known to the CLI, so the script hands them to the
Extension. When the command being completed is an Extension `NAME`, the script calls the shell
function `_evidence_NAME` if one is defined, and offers nothing otherwise. The function
receives the shell's usual completion context and answers in the shell's own way:

| Shell | The function |
|---|---|
| Bash | adds candidates to `COMPREPLY`, reading `COMP_WORDS` and `COMP_CWORD` |
| Zsh | calls `compadd` or another completion function, reading `words` and `CURRENT` |
| Fish | prints one candidate per line |
