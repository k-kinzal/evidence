# Guides

The command pages in this reference describe what each command does. The guides describe
the parts of Evidence that every command shares: the files you write and the terminology
the documentation uses. Each guide is exhaustive. When a command page mentions a key or
term, the corresponding guide provides all of its rules.

## What You Write, and Where It Goes

Evidence uses two kinds of files, and it helps to keep their roles distinct.

An **evidence file** (`<subject>.evid`) describes one subject. It declares what the subject
is, which command produces it, which inputs that command reads, and which parts of other
subjects its claims cite. Evidence files belong to the knowledge itself. They are
committed and reviewed alongside their subjects, and they travel to every peer: the
definition in an evidence file is public even when the subject's content is encrypted.
Changing an evidence file records a new version in that evidence ID's history, just like
any other change.

A **configuration file** (`config.toml`) controls how Evidence runs on one machine or in
one worktree: your name, how many jobs run in parallel, which peers exist, whether new
snapshots are encrypted, and whether a daemon accepts pushes. Configuration does not
change what a subject is, and it has no history. The same project can run with a
different configuration in every worktree.

In short, an evidence file answers questions about knowledge ("Where does this report come
from?" or "What does this section cite?"), while a configuration file answers questions
about the environment ("Which peer should I push to?" or "Why did this command time out?").

## The Guides

[Evidence File Format](evid-format.md) is the complete reference for `.evid` files. It
covers every top-level key (`"$schema"`, `id`, `subject`, `format`, `schema`,
`visibility`) and table (`[evidence]` / `[[evidence]]`, `[commands.<name>]`, `[each]`, `[meta]`);
when a command runs and how verification, reproduction, and refresh schedules work; how
citations are pinned and when they become stale; the shorthand and object forms of
references and selectors; every placeholder; and every diagnostic code that
`evidence status` can report. Read it alongside
[Recording Knowledge](../../book/basics/recording-knowledge.md) and
[Citing Knowledge](../../book/basics/citing-knowledge.md), which introduce the same
material by example.

[Configuration File](config-file.md) is the complete reference for configuration. It
explains the global, project, and local layers and the environment variables that
override them, how `evidence config` reads and writes values, how to determine where a
value comes from, and how values are validated. Each variable has an entry covering its
type, default, effect, interactions with other settings, and the commands that read it.
The tour in [Evidence Configuration](../../book/customizing/configuration.md) covers the
settings most users change.

[Glossary](glossary.md) defines the terms used throughout this documentation, from
*acquisition* to *worktree*. Several words have narrower meanings in Evidence than in
everyday use. A *claim* relates a range to its evidence but asserts nothing about
correctness. A *record* is an immutable version in one evidence ID's history, not a log
line. An *assessment record* is a record of how an assessment was made, not a certificate.
Whenever a page uses one of these words, it uses the glossary's definition.

## Conventions

The guides follow the layout of the command pages: a *Name*, a *Synopsis* showing the
whole shape of the file at once, a *Description*, one section per key or variable, and
*See Also*. In a synopsis, `|` separates alternative values, `<…>` stands for a value
you supply, and `…` means "more of the same."

Every example in the guides was run with the `evidence` binary. Output appears as printed
by the binary, except that long digests are shortened and scratch directories are
replaced with short example paths such as `/work/triage`. Messages quoted under a key are
the diagnostics reported when that key is invalid, so you can search a guide for the text
of an error.

The JSON Schemas `schemas/evid.schema.json`, `schemas/asse.schema.json`,
`schemas/config.schema.json`, and `schemas/lineage.schema.json` in the Evidence repository are generated from the same types
that `evidence` and `evidence-assess` read. Point a TOML editor that supports JSON Schema at
them to get completion and validation while you type.
