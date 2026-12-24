# Glossary

## Name

glossary - a glossary of Evidence terms

## Description

The terms used by Evidence and its documentation, in alphabetical order. Each entry links
to the chapter that explains the concept and to related entries.

## Acquisition

A command that writes the subject from external data, which each
[peer](glossary.md#peer) obtains for itself (for example, using its own credentials) by
declaring `[commands.<name>.reproduce]`. Another peer receives the acquisition's
[record](#record) and reacquires the content through `reproduce.run` and recorded
[locator](#locator) values; without `reproduce.run`, the version is
[local-only](#local-only). See
[Acquisitions and Reconstruction](../../book/distributed/acquisitions.md).

## Adoption

Making the result of a run, or a recorded version, the current version of a piece of knowledge. Adoption
writes the subject and run record together through the [journal](#journal), so the update
happens either completely or not at all. A run that fails, violates `schema`, or fails
[`[commands.<name>.verify]`](#verify) adopts nothing.

## Assessment record

A TOML report (`.asse`) of an evaluation of one subject version. It identifies the subject
snapshot and definition, records any measured coverage, and links evaluator answers to exact
statement and citation excerpts by digest. You can check those excerpts using the named
snapshots. Recomputing coverage also takes the historical definitions, pins and query results.
See [Citation Assessment](../../book/tools/citation-assessment.md).

## Bare peer

A [peer](#peer) without a [worktree](#worktree), created with `evidence init --bare`. It
holds definitions, [records](#record), and transferable [snapshots](#snapshot), but no
subject files, and it runs no productions. A team typically pushes to a bare peer and
clones from it, over a filesystem path or through the [daemon](#daemon). See
[Bare Peers](../../book/server/bare-peers.md).

## Branch

A named line of [records](#record). Every project starts on `main`. A worktree is on one
branch at a time: new records belong to it, while records from other branches are
preserved without changing the worktree until you [switch](../evidence-switch.md) or
[merge](#merge). Branches can be pushed to and fetched from peers. See
[Branches in a Nutshell](../../book/branching/nutshell.md).

## Broad range

A claim range or reference selection that covers more than
[`extensions.assess.coverage.broad_share`](config-file.md#extensionsassesscoveragebroad_share) of a file's non-blank lines
in a file with at least [`extensions.assess.coverage.broad_min_lines`](config-file.md#extensionsassesscoveragebroad_min_lines)
non-blank lines. A broad range increases [coverage](#coverage) without showing which part
supports what, so it is reported separately and excluded from narrow coverage. See
[Coverage](../../book/tools/coverage.md).

## Claim

One `[evidence]` or `[[evidence]]` entry without `by`. It identifies a range of the
[subject](#subject) with `at`, or the whole subject when omitted. Its `from` holds direct
[references](#reference), queries, or both, and may be omitted only when the claim is marked [unreliable](#unreliable). A direct citation selects content. A query
watches for newly selected knowledge. A generated subject can also have claims, each with
its own [pin](#pin). See [Citing Knowledge](../../book/basics/citing-knowledge.md).

## Conflict

Concurrent versions of one [evidence ID](#evidence-id) that Evidence cannot combine
automatically—for example, when two peers record different definitions on the same branch.
A conflict is recorded as a `conflict` record whose parents are both sides;
`evidence status` lists it, `evidence resolve ID` writes conflict markers into the working
files, and `evidence resolve ID --take …` adopts a recorded side. The resolution is
recorded as well, so neither side is lost. See
[Resolving Conflicts](../../book/branching/resolving-conflicts.md).

## Coverage

How much of a [subject](#subject) is backed by matched claims, measured in non-blank lines.
`evidence assess coverage` also reports usage coverage (`--used`: how much of a source is
selected by claim references) and broad ranges (`--broad`). Coverage measures what is
cited, not whether the citation supports the text; that is the role of an
[assessment](#assessment-record). See [Coverage](../../book/tools/coverage.md).

## Daemon

`evidence daemon`, the extension that serves a worktree or [bare peer](#bare-peer) over
TCP at `tls://HOST[:PORT]` (default port `7467`). It is read-only unless the served
project's configuration sets [`extensions.daemon.receive`](config-file.md#extensionsdaemonreceive) and allows
the client's address in `extensions.daemon.write`. See [The Daemon](../../book/server/daemon.md).

## Definition

The declaration that describes a subject, its evidence entries, and its commands. It is
written in an evidence file or rendered by a [template](#template). Its adopted revisions are
kept in the knowledge's history. Confidential definitions are sealed for transfer.
[Recording Knowledge](../../book/basics/recording-knowledge.md).

## Derivation

The evidence for a definition rendered by a [template](#template): the template and its
revision, the input and the exact snapshot its items came from, the snapshot's storage class,
and the item's key. [Evidence File Format](evid-format.md#templates-each).

## Dependency

[Knowledge](#knowledge) that other knowledge relies on: the [inputs](#input) of its productions, the
[references](#reference) of its claims, and, for knowledge rendered by a [template](#template), the
template's input. Rendered knowledge also depends on its template.
Dependencies determine the execution order of `evidence update`, which knowledge becomes
[stale](#stale) when something changes, and the [storage policy](#storage-policy) of new
snapshots. `evidence graph` displays them as edges.

## Diagnostic

A problem found in an evidence file, in the project, or in the configuration, reported
with a severity (`error` or `warning`), a code, and a location. An error must be fixed
before the file can be used; a warning does not prevent the file from being used.
`evidence status` lists diagnostics. See [Diagnostics](evid-format.md#diagnostics) and
[Checking Status](../../book/basics/checking-status.md).

## Editable subject

A [subject](#subject) that no production writes. You edit it directly, its current
version is whatever the file holds, and `evidence update --pin` records it and pins its
claims. Contrast [produced subject](#produced-subject).

## Evidence file

A TOML document ending in `.evid`. An ordinary document defines one piece of
[knowledge](#knowledge), usually beside its [subject](#subject) as `<subject>.evid`.
A template with `[each]` renders a definition per input item and can have zero or many
members. The template has its own history and no subject. See
[Evidence File Format](evid-format.md).

## Evidence ID

The identifier of a piece of knowledge or template in [history](#record). An ordinary
definition can supply an explicit `id`. Ledger issues an opaque ID when it is omitted.
For a template member the template's identity and item key determine its history ID.
An alias can name the member independently of that ID. A path names its current location.

## Extension

An implementation of Core's `Extension` interface. A Rust application registers an
implementation on a client and calls it with a typed request. The CLI dispatches
`evidence <name>` to a program named `evidence-<name>` on `PATH` through a process adapter.
Extensions own the rules and reports for features such as assessment or wiki publishing.
See [Writing Extensions](../../book/customizing/extensions.md).

## Fixed revision

A [reference](#reference) with `revision = "sha256:…"`, naming a specific
[snapshot](#snapshot) of the referenced subject instead of its current version. It never
moves, so later changes to the referenced subject do not make the claim stale. See
[`revision`](evid-format.md#fixed-revisions).

## Health

The state `evidence status` reports for a piece of [knowledge](#knowledge): `due` (an interval elapsed),
`suspect` (a query of a claim selects something new),
`stale` (something changed since it was recorded), `modified` (a produced subject was
changed outside Evidence), `failed` (the last attempt of a production failed), `missing`
(the subject does not exist), or `broken` (something cannot be resolved). Knowledge with
health `ok` is not listed. See [Checking Status](../../book/basics/checking-status.md).

## Input

A [reference](#reference) in an automated evidence entry's `from` naming knowledge the
command reads. The command receives a read-only copy of the version captured for the run
through `{input}` (single input) or `{input.NAME}`, and a change to the input's selected
part makes the command [stale](#stale). Inputs are also dependencies for the subject's
[storage policy](#storage-policy). See [Automated Entries](evid-format.md#automated-entries-by).

## Interval

The `interval` in `[commands.<name>.refresh]`: the minimum time between runs by a plain
`evidence update`. Once the interval has elapsed since the last successful run, the knowledge's
[health](#health) becomes `due`. Without a refresh interval, a command runs only when
something it depends on changes or when explicitly requested. See
[`[commands.<name>.refresh]`](evid-format.md#commandsnamerefresh).

## Journal

The staging area under `.evidence/journal/` through which Evidence makes an
[adoption](#adoption) atomic: new versions of files are staged, a commit marker is
written, and only then are the files moved into place. An interrupted adoption is rolled
back if it stopped before the marker and completed by the next command if it stopped after
the marker. See [The Journal](../../book/internals/journal.md).

## Knowledge

A subject together with its [definition](#definition), under one [Evidence ID](#evidence-id).
Knowledge is what the graph connects, what is updated and pinned, and what has a history. Its
definition is written in its own [evidence file](#evidence-file) or rendered by a
[template](#template). [Recording Knowledge](../../book/basics/recording-knowledge.md).

## Ledger

The decentralized data model underneath Evidence. It derives each [record's](#record)
identity from its content, keeps records immutable, maintains a history per evidence ID,
transfers records between [peers](#peer) by adding them, and keeps content confidential
while structure remains public. It does not interpret record meaning and does not perform
consensus: each receiving peer decides what to adopt. See
[The Ledger](../../book/internals/ledger.md).

## Lineage

What a command reports about its output by writing to `{lineage}`: which parts of it rest on which
parts of its inputs. Evidence uses it to limit the reach of an [unreliable](#unreliable) mark. See
[Narrowing a Mark Through a Command](evid-format.md#narrowing-a-mark-through-a-command-lineage).

## Local-only

Describes a version whose content other peers cannot restore or rebuild: a command with
`[commands.<name>.reproduce]` but no `reproduce.run`, or a subject with
`visibility = "local"`. Its record is still transferred with the reason; `evidence status`
lists such knowledge as `local-only`. See
[Acquisitions and Reconstruction](../../book/distributed/acquisitions.md).

## Locator

Values recorded after each successful run of a command indicating where its content came
from, defined in `[commands.<name>.reproduce]` under `locate` as fixed values or commands.
When `reproduce.run` is declared, the locator values are recorded with the adoption and
referenced in `reproduce.run` as `{locate.KEY}`. See
[`[commands.<name>.reproduce]`](evid-format.md#commandsnamereproduce).

## Accepted head

A branch's shared reference to the immutable record selected for one evidence ID. Git and peer operations use the same records and recovery manifests.

## Merge

Combining another [branch](#branch), or concurrent versions of the same branch, into the
current line. `evidence merge BRANCH` writes a `merge` record whose parents are both
sides; changes that cannot be combined become a [conflict](#conflict). See
[Basic Branching and Merging](../../book/branching/basic-branching-and-merging.md).

## Object store

The content-addressed store of [snapshots](#snapshot) for a worktree, located under
`.evidence/objects` by default ([`store.path`](config-file.md#storepath)). Its local
portion (encrypted objects and plain blobs and trees) stays in the worktree; its shared
portion (plaintext objects, replay objects, and published pins) can be committed. See
[Objects](../../book/internals/objects.md).

## Origin

The name `evidence clone` assigns to the peer it cloned from, written as
`remote.origin.url` in the new worktree's local configuration layer. See
[remote](#remote).

## Peer

Another holder of a project's [records](#record): a [worktree](#worktree) or a
[bare peer](#bare-peer). Peers exchange records with `evidence push`, `evidence clone`,
and `evidence update`. A transfer only adds records; it never overwrites or deletes the
other peer's records. A peer is addressed through a [remote](#remote). See
[Working with Peers](../../book/basics/working-with-peers.md).

## Pin

The comparison point for one [claim](#claim). A pin records the claim definition digest,
the subject version and selected part, each cited version and selected part, and each
query's selection set. `evidence update --pin` records it after review. An ordinary update
leaves it in place. A new query match can make a claim `suspect` even when every cited
excerpt still matches. See [Citing Knowledge](../../book/basics/citing-knowledge.md).

## Placeholder

A name in braces in a command lifecycle (`run`, `env`, `cwd`, `stdin`, `verify`,
`reproduce`), such as `{output}`, `{input}`, `{input.raw}`, or `{locate.version}`,
expanded when the command runs. Write a literal brace as `{{` or `}}`. See
[Placeholders](evid-format.md#placeholders).

## Produced subject

A [subject](#subject) written by an automated command (`evidence.by` referencing
`[commands.<name>]`). Its current version is the one the last successful run adopted;
editing it by hand makes the knowledge `modified`, and the next update replaces it. Contrast
[editable subject](#editable-subject).

## Production

An automated command lifecycle declared in `[commands.<name>]` and bound to the subject by
`[evidence] by = "<name>"`. For generated knowledge, the command, its `from` input
versions, and any `reproduce.locate` values are recorded with every run. See
[Recording Knowledge](../../book/basics/recording-knowledge.md) and
[Commands](evid-format.md#commands).

## Project

A directory tree whose root contains `.evidence/`, created with `evidence init`. Commands
locate the project by searching for `.evidence/` in the current directory and its parents.
See [Getting an Evidence Project](../../book/basics/getting-a-project.md).

## Reconstruction

Reacquiring the recorded version of an [acquisition](#acquisition) using
`[commands.<name>.reproduce]` (`run` and `locate`) rather than fetching the latest
content. Reconstruction makes an acquisition reproducible on other peers. See
[Acquisitions and Reconstruction](../../book/distributed/acquisitions.md).

## Record

One immutable version in the history of an [evidence ID](#evidence-id). A record holds the
[definition](#definition) (sealed when it is confidential) and, for a rendered definition, its
[derivation](#derivation), as well as the branch, its parents (the preceding records), its
dependencies, and how its content can be restored. It is identified by the hash of its
content, so altering any past record would change every subsequent identifier. Its kind is
`define`, `run`, `pin`, `merge`, `conflict`, `resolve`, or `revert`, and its timestamp and
author are self-reported. See [Records](../../book/internals/records.md).

## Reference

A pointer in `evidence.from` to other knowledge: either a shorthand string
`<target>[:<path>][@sha256:...][#<selector>]` or a table `{ ref = "...", path = "...", revision = "...", at = ... }`. A reference follows the current version of its target unless
it names a [fixed revision](#fixed-revision). See [References](evid-format.md#references).

## Remote

A named [peer](#peer) configured as `remote.NAME.url` with a filesystem path, a `tls://` URL or a loopback `tcp://`
URL. See [`remote.<name>.url`](config-file.md#remotenameurl).

## Replay

Restoring an accepted confidential snapshot by unwrapping its data encryption key (DEK)
with either the project key or the exact confidential dependency snapshots. See
[Replay](../../book/internals/replay.md).

## Run

One execution of a command (`[commands.<name>]`) by `evidence update`. A successful run
records which command ran, the versions of its inputs, and its [locator](#locator) values,
and is followed by an [adoption](#adoption); a failed run is recorded as a failed attempt
and changes nothing else. A run whose output matches the adopted version is reported as
`unchanged`. See [When a Command Runs](evid-format.md#when-a-command-runs).

## Selector

A shorthand string (`lines:40-58`, `heading:## Impact`, `json:/a/0`, `jsonl:`, `yaml:`,
`toml:`, `xpath:`, `css:`, `csv:`, `tsv:`, `text:`, `marker:`) or single-key table naming
part of a text document independently of byte offsets. Selectors are used in `at` on
manual evidence entries and on references. See [Selectors](evid-format.md#selectors).

## Snapshot

A content-addressed version of a subject, identified by `sha256:` followed by a digest of
its original content. A file's snapshot ID is the SHA-256 digest of its bytes, and a
directory's ID is derived from the IDs of its files, so identical content produces the
same ID on every peer regardless of how it is stored, split, or encrypted. See
[Objects](../../book/internals/objects.md).

## Stale

The [health](#health) of a piece of knowledge when something has changed since it was last recorded: an
input, a production or claim definition, a claimed or referenced range, its storage
requirements, or a claim that was never pinned. `evidence update` runs stale productions;
stale claims on editable subjects wait for review and a new [pin](#pin). See
[Checking Status](../../book/basics/checking-status.md).

## Storage policy

How a new snapshot is stored: encrypted or plaintext. It is determined per piece of knowledge from its
`visibility` field (`"public"`, `"confidential"`, or `"local"`), `store.encryption`, and
its dependencies: content derived from confidential or unknown sources is encrypted, and
plaintext is used only when every dependency is plaintext. See
[Storage Policy](../../book/customizing/storage-policy.md) and
[`visibility`](evid-format.md#visibility).

## Subject

The file or directory an evidence file describes: a report, a dataset, a page, or a
directory tree. Its path is the evidence file's path without `.evid` unless `subject`
specifies otherwise. A subject is either an [editable subject](#editable-subject) or a
[produced subject](#produced-subject).

## Template

An evidence document with an `[each]` table. It renders one [definition](#definition) per keyed
item of its input and records each definition in the Ledger, so no evidence file is written for
them. A template has an Evidence ID and a history of its own definitions, but no subject.
[Evidence File Format](evid-format.md#templates-each).

## Unreliable

An [evidence entry](#claim) whose author declares, with a reason, that it cannot be relied on, such
as a value that rests only on someone's judgment. Entries that rest on the marked range inherit the
mark. It is independent of [health](#health): a claim can be matched and unreliable. See
[Unreliable Evidence](evid-format.md#unreliable-evidence-unreliable).

## Upstream

The remote named by [`branch.<name>.remote`](config-file.md#branchnameremote). Records of
that branch received from other peers advance it only when they were observed through this
remote. See [Branch Management](../../book/branching/branch-management.md).

## Verify

The `[commands.<name>.verify]` check of an evidence file, run on every candidate version
of a produced subject before [adoption](#adoption). A non-zero exit rejects the version.
See [`[commands.<name>.verify]`](evid-format.md#commandsnameverify).

## Version

The ID of a [record](#record), printed by `evidence log` in shortened form and written
`ID@VERSION` in commands such as `evidence diff` and `evidence revert`—for example,
`triage@sha256:7bb308ea5095`. See [Viewing the History](../../book/basics/viewing-history.md).

## Worktree

A [project](#project) with working files: subjects and evidence files on disk, in which
productions run and commands update files. Contrast [bare peer](#bare-peer).

## See Also

[Evidence File Format](evid-format.md), [Configuration File](config-file.md),
[What Is Evidence?](../../book/getting-started/what-is-evidence.md)
