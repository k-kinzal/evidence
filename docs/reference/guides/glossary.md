# Glossary

## Name

glossary - a glossary of Evidence terms

## Description

The terms used by Evidence and its documentation, in alphabetical order. Each entry links
to the chapter that explains the concept and to related entries.

## Acquisition

A [production](#production) that writes the subject from external data, which each
[peer](#peer) must obtain for itself using its own credentials. A subject-writing
production without [inputs](#input) is an acquisition unless it sets
`acquisition = false`; one with inputs is an acquisition only when `acquisition = true`.
Another peer receives an acquisition's [record](#record) but can rebuild the content only
through [reconstruction](#reconstruction); otherwise, the version is
[local-only](#local-only). See
[Acquisitions and Reconstruction](../../book/distributed/acquisitions.md).

## Adoption

Making the result of a run, or a recorded version, the current version of a pair. Adoption
writes the subject, run record, generated claims, and their pins together through the
[journal](#journal), so the update happens either completely or not at all. A run that
fails, or fails [`[verify]`](#verify) or its `[schema]`, adopts nothing.

## Assessment record

The record that `evidence assess citation-correctness` produces of how an assessment was
performed: the claims and the versions and ranges of their citations, the provider and
model, the requests, and the results. It is stored in a `.asse` sidecar next to the
evidence file and in an archive of the original requests, so anyone can repeat the
assessment with `evidence assess replay`. An assessment record is neither a certificate
nor a proof that knowledge is correct; it is only a record of the assessment. See
[Citation Assessment](../../book/tools/citation-assessment.md).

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
[`coverage.broad_share`](config-file.md#coveragebroad_share) of a file's non-blank lines
in a file with at least [`coverage.broad_min_lines`](config-file.md#coveragebroad_min_lines)
non-blank lines. A broad range increases [coverage](#coverage) without showing which part
supports what, so it is reported separately and excluded from narrow coverage. A claim
acknowledges a broad range with `broad = "…"`. See [Coverage](../../book/tools/coverage.md).

## Claim

A statement in an [evidence file](#evidence-file) that a range of the
[subject](#subject), named by a [selector](#selector), relates to one or more
[references](#reference). Claims are written manually in `[[claims]]` or returned in the
[claims document](#claims-document) of a production with a [namespace](#namespace). For
written knowledge, the claims are the evidence: they cite the sources on which the text is
based. A claim is current while its [pin](#pin) matches, [stale](#stale) when something it
was pinned against changes, and broken when it cannot be resolved. See
[Citing Knowledge](../../book/basics/citing-knowledge.md).

## Claims document

The JSON document a claims-writing [production](#production) writes to `{claims}`:
`{"claims": [...]}`, holding the complete set of claims for its [namespace](#namespace).
It replaces the set from the previous run. See
[The Claims Document](evid-format.md#the-claims-document).

## Conflict

Concurrent versions of one [evidence ID](#evidence-id) that Evidence cannot combine
automatically—for example, when two peers record different definitions on the same branch.
A conflict is recorded as a `conflict` record whose parents are both sides;
`evidence status` lists it, `evidence resolve ID` writes conflict markers into the working
files, and `evidence resolve ID --take …` adopts a recorded side. The resolution is
recorded as well, so neither side is lost. See
[Resolving Conflicts](../../book/branching/resolving-conflicts.md).

## Coverage

How much of a [subject](#subject) is backed, measured in non-blank lines within its
[scope](#scope): lines covered by a matched claim and lines declared as
[primary information](#primary-information). `evidence assess coverage` also reports usage
coverage (how much of a source is selected by claim references) and
[requirement](#requirement) coverage. Coverage measures what is cited, not whether the
citation supports the text; that is the role of an [assessment](#assessment-record). See
[Coverage](../../book/tools/coverage.md).

## Daemon

`evidence daemon`, the extension that serves a worktree or [bare peer](#bare-peer) over
TCP at `tcp://HOST[:PORT]` (default port `7467`). It is read-only unless the served
project's configuration sets [`daemon.receive`](config-file.md#daemonreceive) and allows
the client's address in `daemon.write`. See [The Daemon](../../book/server/daemon.md).

## Definition

The written content of an [evidence file](#evidence-file): every key you declare, as
opposed to the state Evidence stores under `.evidence/`. A definition is public: it is
part of every [record](#record) and is transferred to peers even when the subject is
encrypted. A change to a definition is recorded as a `define` record. See
[Recording Knowledge](../../book/basics/recording-knowledge.md).

## Dependency

A [pair](#pair) that another pair relies on: the [inputs](#input) of its productions, the
[references](#reference) of its claims, and, for a [member](#member), the parent list.
Dependencies determine the execution order of `evidence update`, which pairs become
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

A TOML file whose name ends in `.evid` that defines one [subject](#subject): where it
lives, its [productions](#production), its [claims](#claim), and how coverage counts it.
It is usually a sidecar, `<subject>.evid`. Together with its subject, it forms a
[pair](#pair). See [Evidence File Format](evid-format.md).

## Evidence ID

The `id` of an evidence file: a stable name of lowercase letters, digits, `.`, `_`, and
`-`, unique within the project. References, command targets, and histories are keyed by
it; each evidence ID has its own history of [records](#record).

## Extension

A program named `evidence-<name>` on `PATH`, invoked by `evidence <name>` with the
remaining arguments. Extensions such as `evidence-assess`, `evidence-wiki`,
`evidence-daemon`, and `evidence-completions` add features on top of the core rather than
inside it. See [Writing Extensions](../../book/customizing/extensions.md).

## Fixed revision

A [reference](#reference) with `revision = "sha256:…"`, naming a specific
[snapshot](#snapshot) of the referenced subject instead of its current version. It never
moves, so later changes to the referenced subject do not make the claim stale. See
[`revision`](evid-format.md#revision).

## Health

The state `evidence status` reports for a [pair](#pair): `due` (an interval elapsed),
`stale` (something changed since it was recorded), `modified` (a produced subject was
changed outside Evidence), `failed` (the last attempt of a production failed), `missing`
(the subject does not exist), or `broken` (something cannot be resolved). Pairs with
health `ok` are not listed. See [Checking Status](../../book/basics/checking-status.md).

## Input

A [reference](#reference) in a production's `inputs` naming a pair the command reads. The
command receives a read-only copy of the version captured for the run through
`{input.NAME}`, and a change to the input's selected part makes the production
[stale](#stale). Inputs are also dependencies for the subject's [storage
policy](#storage-policy). See [`inputs`](evid-format.md#inputs).

## Interval

The `interval` of a production: the minimum time between runs by a plain
`evidence update`. Once the interval has elapsed since the last successful run, the pair's
[health](#health) becomes `due`. Without an interval, a production runs only when
something it depends on changes or when explicitly requested. See
[`interval`](evid-format.md#interval).

## Journal

The staging area under `.evidence/journal/` through which Evidence makes an
[adoption](#adoption) atomic: new versions of files are staged, a commit marker is
written, and only then are the files moved into place. An interrupted adoption is rolled
back if it stopped before the marker and completed by the next command if it stopped after
the marker. See [The Journal](../../book/internals/journal.md).

## Ledger

The decentralized data model underneath Evidence. It derives each [record's](#record)
identity from its content, keeps records immutable, maintains a history per evidence ID,
transfers records between [peers](#peer) by adding them, and keeps content confidential
while structure remains public. It does not interpret record meaning and does not perform
consensus: each receiving peer decides what to adopt. See
[The Ledger](../../book/internals/ledger.md).

## Local-only

Describes a version whose content other peers cannot restore or rebuild: an acquisition
without `reconstruct`, or an encrypted subject without inputs to replay it from. Its
record is still transferred with the reason; `evidence status` lists such pairs as
`local-only`. See [Acquisitions and Reconstruction](../../book/distributed/acquisitions.md).

## Locator

Values recorded after each successful run of a production indicating where its content
came from, defined in the production's `locator` table as fixed values or commands. When
the production has a `reconstruct` command, the locator values are published in its
records and referenced in `reconstruct` as `{locator.KEY}`. See
[`locator`](evid-format.md#locator).

## Lockfile

`.evidence/evidence.lock`, the shared manifest specifying how each pair's accepted version
can be restored: a plaintext object, a [replay](#replay) object, or published pins.
Committed alongside the shared objects under `.evidence/objects/`, it lets a fresh
checkout restore the accepted versions with `evidence update`. See
[Evidence in a Git Repository](../../book/git/evidence-in-git.md).

## Member

A [pair](#pair) generated for one entry of a list subject (a JSON array or JSON Lines)
whose parent declares `[members]`. Its member file names the parent (`member_of`) and the
entry's key (`member`); its definition is composed from the parent's template and the
entry's fields, and any key in the member file overrides the template. See
[Members](evid-format.md#members).

## Merge

Combining another [branch](#branch), or concurrent versions of the same branch, into the
current line. `evidence merge BRANCH` writes a `merge` record whose parents are both
sides; changes that cannot be combined become a [conflict](#conflict). See
[Basic Branching and Merging](../../book/branching/basic-branching-and-merging.md).

## Namespace

The claim-ID prefix owned by a production that writes claims. A production with
`namespace = "gen"` owns every claim ID starting with `gen.`; each run returns the
complete set, and claims in `[[claims]]` may not use IDs inside that namespace. See
[`namespace`](evid-format.md#namespace).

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

## Pair

A [subject](#subject) together with its [evidence file](#evidence-file), identified by its
[evidence ID](#evidence-id). Pairs are the unit that Evidence updates, pins, and reports.

## Peer

Another holder of a project's [records](#record): a [worktree](#worktree) or a
[bare peer](#bare-peer). Peers exchange records with `evidence push`, `evidence clone`,
and `evidence update`. A transfer only adds records; it never overwrites or deletes the
other peer's records. A peer is addressed through a [remote](#remote). See
[Working with Peers](../../book/basics/working-with-peers.md).

## Pin

The record of the versions against which a [claim](#claim) was confirmed: the subject
version, a hash of the claimed range, and the version and selected part of each reference.
`evidence update --pin` pins the claims of editable subjects; claims returned by a
production are pinned automatically. A claim that was never pinned, or whose pinned parts
changed, is [stale](#stale). See [Citing Knowledge](../../book/basics/citing-knowledge.md).

## Placeholder

A name in braces in a production or `[verify]` command, such as `{output}` or
`{input.raw}`, expanded when the command runs. Write a literal brace as `{{` or `}}`. See
[Placeholders](evid-format.md#placeholders).

## Primary information

A range declared in `[[primary]]`: content that originates in the subject itself and
requires no evidence. [Coverage](#coverage) counts it as backed but reports it separately
from matched claims. See [`[[primary]]`](evid-format.md#primary).

## Produced subject

A [subject](#subject) written by a [production](#production). Its current version is the
one the last successful run adopted; editing it by hand makes the pair `modified`, and the
next update replaces it. Contrast [editable subject](#editable-subject).

## Production

A command declared in `[[productions]]` that writes the subject, a set of claims, or both.
For generated knowledge, the production is the evidence: the command, the versions of its
inputs, and its locator values are recorded with every run. See
[Recording Knowledge](../../book/basics/recording-knowledge.md) and
[Productions](evid-format.md#productions).

## Project

A directory tree whose root contains `.evidence/`, created with `evidence init`. Commands
locate the project by searching for `.evidence/` in the current directory and its parents.
See [Getting an Evidence Project](../../book/basics/getting-a-project.md).

## Reconstruction

Rebuilding the published version of an [acquisition](#acquisition) using its `reconstruct`
command and recorded [locator](#locator) values, rather than fetching the latest content.
Reconstruction makes an acquisition reproducible on other peers. See
[Acquisitions and Reconstruction](../../book/distributed/acquisitions.md).

## Record

One immutable version in the history of an [evidence ID](#evidence-id). A record holds the
public [definition](#definition), the branch, its parents (the preceding records), its
dependencies, and how its content can be restored. It is identified by the hash of its
content, so altering any past record would change every subsequent identifier. Its kind is
`define`, `run`, `pin`, `merge`, `conflict`, `resolve`, or `revert`, and its timestamp and
author are self-reported. See [Records](../../book/internals/records.md).

## Reference

A pointer from a claim's `evidence` or a production's `inputs` to another pair: an
evidence ID, or a table with `ref` and optionally `select`, `path`, `revision`, `as`, and
`satisfies`. A reference follows the current version of its target unless it names a
[fixed revision](#fixed-revision). See [References](evid-format.md#references).

## Remote

A named [peer](#peer) configured as `remote.NAME.url` with a filesystem path or a `tcp://`
URL. See [`remote.<name>.url`](config-file.md#remotenameurl).

## Replay

Recovering an encrypted accepted file in another checkout from the exact bytes of its
recorded inputs. The replay object is encrypted with a key derived from those inputs, so
only a peer that holds them can open it. See [Replay](../../book/internals/replay.md).
`evidence assess replay` is unrelated: it resends the requests of a recorded assessment
run.

## Requirement

A range of a subject declared in `[[requirements]]`. A claim elsewhere satisfies it with a
reference that names it in `satisfies`; requirement coverage reports which requirements
are matched. See [`[[requirements]]`](evid-format.md#requirements) and
[Coverage](../../book/tools/coverage.md).

## Run

One execution of a [production](#production) by `evidence update`. A successful run
records which production ran, the versions of its inputs, and its [locator](#locator)
values, and is followed by an [adoption](#adoption); a failed run is recorded as a failed
attempt and changes nothing else. A run whose output matches the adopted version is
reported as `unchanged`. See [When a Production Runs](evid-format.md#when-a-production-runs).

## Scope

The parts of a subject that [coverage](#coverage) counts, declared in `[[scope]]`.
Without an including entry, the whole subject counts, and entries with `exclude = true`
remove parts. See [`[[scope]]`](evid-format.md#scope).

## Selector

A table naming part of a text document independently of byte offsets: `whole`, `lines`,
`heading`, `json_pointer`, or `marker`. Selectors are used by claims, references, primary
ranges, requirements, and scope entries. See [Selectors](evid-format.md#selectors).

## Snapshot

A content-addressed version of a subject, identified by `sha256:` followed by a digest of
its original content. A file's snapshot ID is the SHA-256 digest of its bytes, and a
directory's ID is derived from the IDs of its files, so identical content produces the
same ID on every peer regardless of how it is stored, split, or encrypted. See
[Objects](../../book/internals/objects.md).

## Stale

The [health](#health) of a pair when something has changed since it was last recorded: an
input, a production or claim definition, a claimed or referenced range, the pair's storage
requirements, or a claim that was never pinned. `evidence update` runs stale productions;
stale claims on editable subjects wait for review and a new [pin](#pin). See
[Checking Status](../../book/basics/checking-status.md).

## Storage policy

How a new snapshot is stored: encrypted or plaintext. It is determined per pair from its
`[storage]` table and its dependencies (inputs, claim references, and the parent list of a
member): content derived from encrypted or unknown sources is encrypted, and plaintext is
used only when every dependency is plaintext. See
[Storage Policy](../../book/customizing/storage-policy.md) and
[`[storage]`](evid-format.md#storage).

## Subject

The file or directory an evidence file describes: a report, a dataset, a page, or a
directory tree. Its path is the evidence file's path without `.evid` unless `subject`
specifies otherwise. A subject is either an [editable subject](#editable-subject) or a
[produced subject](#produced-subject).

## Upstream

The remote named by [`branch.<name>.remote`](config-file.md#branchnameremote). Records of
that branch received from other peers advance it only when they were observed through this
remote. See [Branch Management](../../book/branching/branch-management.md).

## Verify

The `[verify]` command of an evidence file, run on every new version of a produced subject
before [adoption](#adoption). A non-zero exit rejects the version. See
[`[verify]`](evid-format.md#verify).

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
