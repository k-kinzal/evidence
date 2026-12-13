# Getting an Evidence Project

You usually get an Evidence project in one of two ways:

1. You take a directory that isn't yet under Evidence and turn it into a project.
2. You *clone* an existing project from a peer.

Either way, you end up with a local project ready to work in. This section starts with the
first approach so you can see what a project is made of; cloning comes at the end.

## What a Project Is

An Evidence project is an ordinary directory with a `.evidence/` directory at its root.
Evidence finds it the same way Git finds `.git/`: any command you run in that directory, or
in any subdirectory below it, operates on that project.

Two kinds of things live in a project:

- **Your files.** These include the subjects that hold the knowledge and the evidence files
  that describe them. You edit them with whatever tools you like, and Evidence never changes
  their format.
- **The `.evidence/` directory.** Here Evidence stores what it has recorded: a *record* for
  every version of every piece of knowledge, and the *objects* that hold the content of
  those versions. You never edit this directory by hand.

```mermaid
flowchart LR
    subgraph work["Your files"]
        direction TB
        subj["data/scores.csv<br/>(subject)"]
        evid["data/scores.csv.evid<br/>(evidence file)"]
    end
    subgraph store[".evidence/"]
        direction TB
        rec["records<br/>(one per recorded version)"]
        obj["objects<br/>(content of each version)"]
    end
    work -- "evidence update" --> store
    store -- "evidence switch, clone, revert" --> work
```

*Figure: A project has your files, which you edit, and `.evidence/`, which Evidence
writes. Recording copies versions into `.evidence/`, and some commands write recorded
versions back to your files.*

If you're familiar with Git, notice what's missing: there's no staging area and no commit
that covers the whole tree. Each piece of knowledge is recorded on its own, with its own
history. You'll see why that matters in [Viewing the History](viewing-history.md).

## Initializing a Project in a Directory

Create a directory for the project and initialize it:

```console
$ mkdir scores && cd scores
$ evidence init
Initialized evidence project in /home/you/scores
```

That's all it takes. `evidence init` creates an empty `.evidence/` directory and nothing
else—it doesn't even create internal files until there's something to record:

```console
$ ls -A .evidence
$
```

Running `evidence init` again in the same directory fails with
`error: /home/you/scores is already an evidence project`. Be careful with subdirectories
*inside* a project, though: running `evidence init` there succeeds and creates a separate
project. From then on, commands run inside that subdirectory operate on the inner project
rather than the outer one.

## Your First Evidence File

A piece of *knowledge* in Evidence is a subject together with the evidence file that
describes it. The subject can be any file or directory, and the evidence file is a small
TOML file. By default, it sits next to the subject with `.evid` appended to the name.

Start with the data for the whole chapter, a table of points scored by each player:

```sh
mkdir data
cat > data/scores.csv <<'EOF'
alice,3
bob,5
carol,2
EOF
```

To track this table in Evidence, give it an evidence file:

```sh
cat > data/scores.csv.evid <<'EOF'
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "scores"

[meta]
title = "Team scores"
EOF
```

Only `"$schema"` is required:

- `"$schema"` declares the v1 evidence file format (`https://evidence-cli.github.io/schemas/v1/evid.schema.json`) and enables editor validation.
- `id` is an optional stable alias (lowercase letters, digits, `.`, `_`, and `-`, starting
  with a letter or digit). When omitted, Ledger issues an opaque `ev_<32hex>` identifier
  and other evidence files can reference the subject by path.

`[meta]` holds optional descriptive metadata such as `title`, `description`, `tags`, and
`author`. Other tools, such as the [wiki](../tools/wikis.md), display them, but Core treats
`[meta]` as opaque and it never affects how the knowledge is updated.

An evidence file doesn't have to sit next to its subject. If you prefer to keep evidence
files separate, set `subject` to a path relative to the evidence file:

```toml
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "guide"
subject = "../docs/guide.md"
```

A subject can also be an entire directory, such as a generated website. See the
[Evidence File Format](../../reference/guides/evid-format.md) guide for details.

### How Evidence Finds Evidence Files

There is no `add` command. Evidence discovers knowledge by walking the whole project and
reading every file whose name ends in `.evid`. It skips:

- Hidden files and directories
- `.evidence/` itself
- The contents of a directory subject
- Anything matched by a `.evidenceignore` file (which uses `.gitignore` syntax) or by the
  [`discovery.ignore`](../customizing/configuration.md) setting

Evidence doesn't read `.gitignore`. A directory that Git ignores, such as a build output
directory, is still searched unless you also list it in `.evidenceignore`.

## Your First Status

Ask Evidence what it sees in the project:

```console
$ evidence status
local-only  scores  the private editable subject has no replay inputs
```

`evidence status` lists everything that needs your attention, and it has already flagged
something. Two facts about how Evidence stores content explain why.

First, `scores` is *editable*: you write its content yourself, and nothing in the project
produces it. Second, Evidence encrypts the stored content of editable knowledge by default,
because it can't tell where written content came from—it might contain something
confidential. Encrypted content never leaves your project. Other people can receive the
*record* that a version exists, but not the content itself. That's what `local-only` means.

For personal notes, the default is what you want. These scores are meant to be shared
publicly, so set `visibility = "public"` in the evidence file:

```sh
cat > data/scores.csv.evid <<'EOF'
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "scores"
visibility = "public"

[meta]
title = "Team scores"
EOF
```

```console
$ evidence status
Everything is up to date.
```

Setting `visibility = "public"` allows this subject's snapshots to be stored as plaintext.
Everything built solely from public inputs can also be shared publicly. See
[Storage Policy](../customizing/storage-policy.md) for how `public`, `confidential`, and
`local` work.

## Recording the First Version

"Everything is up to date" means nothing needs attention—not that anything has been
recorded. Evidence records an editable subject only when you tell it the current content is
a version worth keeping. This is called *pinning*:

```console
$ evidence update --pin scores
Pinned scores  0 claim(s)
```

(`0 claim(s)` refers to citations, which you'll meet in
[Citing Knowledge](citing-knowledge.md); this table has none.)

Evidence has now written its first record. You can inspect it with `evidence log`:

```console
$ evidence log scores
sha256:71f3ddfdb840 pin  2026-11-28T07:20:20.410325Z    +$schema +id +meta.title +visibility subject
```

The line starts with the version's identifier (a hash of the record), followed by the kind
of record (`pin`) and the timestamp. At the end is what changed: every field of the evidence
file is new (`+`), along with the subject itself. You'll learn to read this output in full
in [Viewing the History](viewing-history.md).

`.evidence/` now contains files:

```console
$ ls -A .evidence
.gitattributes
.gitignore
distributed
journal
lock
objects
private
```

You don't need to know what each entry is, though two matter right away: `objects/` holds
the stored content, and `private/` holds the project's encryption key, which is never
shared. Evidence also writes `.gitignore` and `.gitattributes` in case the project lives in
a Git repository; see [Evidence and Git](../git/index.md). If you want to know how the rest
works, [Evidence Internals](../internals/index.md) explains it.

## Cloning an Existing Project

If someone else already has the project, you don't initialize a new one—you *clone* it from
a peer, a location that holds the project's records. The simplest kind is a *bare peer*: a
project with records and objects but no working files, typically on a shared disk or a
server.

As a preview, here's what sharing the finished project from this chapter looks like. In the
directory above `scores`, create a bare peer; then, from inside `scores`, configure it as
`origin` and push to it:

```console
$ evidence init --bare hub.evidence
Initialized evidence project in /home/you/hub.evidence
$ cd scores
$ evidence config set --local remote.origin.url ../hub.evidence
Set remote.origin.url in /home/you/scores/.evidence/config.local.toml
$ evidence push origin
Sent 33 record(s) and 40 object part(s).
```

Anyone who can reach `hub.evidence` can now clone it:

```console
$ cd ..
$ evidence clone hub.evidence scores-copy
Cloned evidence project in /home/you/scores-copy
Received 33 record(s).
restored  card
restored  scores
restored  summary
restored  top
restored  total
```

`evidence clone` creates the directory, configures the peer as `origin`, fetches every
record, and writes the recorded version of every subject (`restored`). Nothing has to run to
do this: the clone gets the exact recorded content and verifies it against the identifiers.
The clone is immediately up to date:

```console
$ cd scores-copy
$ evidence status
Everything is up to date.
```

This only works because the table is stored as plaintext. If you had left `scores`
encrypted, the clone would receive the records but couldn't restore the table or anything
computed from it.

[Working with Peers](working-with-peers.md) covers peers in detail at the end of this
chapter. For now, return to your own project and start recording knowledge.
