# Reproduction

AGENTS.md requires that knowledge can be recreated from its evidence: a participant who
cannot receive the content of a piece of knowledge, but holds its evidence, can obtain the
same knowledge, and whether the result is the same is decided by the identity of its
content. Knowledge that cannot be recreated in this way is explicitly marked as
non-reproducible. The requirement meets confidentiality halfway. A participant who may not
be given confidential content may still have the right to it, by already holding everything
it was derived from.

This chapter defines what it is to reproduce a version, the routes by which a recipient
obtains content, how each result is verified, and which knowledge has no route at all.
Records, their transfer, the object store, and the rules that decide whether content is
confidential are defined in [The Ledger](ledger.md). Runs, adoption, and the order of work
are defined in [Updating](updating.md). This chapter relies on both and does not redefine
them.

## What It Is to Reproduce a Version

A participant who receives a record receives the structure of a version: the evidence ID,
the parents, the full text of the evidence file, and the IDs the version depends on. It does
not necessarily receive the content. The record names the version's snapshot only through
what it offers for restoring it, and the content itself may be confidential, may be too
large or too sensitive to send, or may belong to an outside source that every participant
has to ask for itself.

To **reproduce** a version is to place content in the working copy whose identity is that of
the version the record describes, without receiving the content in the clear from whoever
recorded it. Reproduction records nothing. The version already exists, and the recipient
only comes to hold it, so the history of the evidence ID gains no record. In this,
reproduction differs from producing the knowledge anew. When a recipient runs a method for
itself and adopts the result, the result is a new version with a record of its own, even if
its content happens to be identical. A recipient can always produce anew. Reproduction is
the narrower claim that the recipient holds *the* version that was recorded.

The test of reproduction is identity, and nothing else. Content whose ID differs in any bit
from the recorded snapshot is different knowledge, however close it looks, and it is never
accepted as the recorded version. A recipient therefore does not need to trust the participant
that recorded the version, the peer that relayed it, or the command that recreated it. It
only needs the ID.

## A Running Example

One project is used throughout. A table of scores is fetched from an outside source that
publishes numbered releases. A total is computed from the table. Notes are written by hand
and are private. A glossary is written by hand and is explicitly public. A report cites both
the total and the notes.

```mermaid
flowchart LR
    source[("outside source<br/>releases v1, v2, ...")]
    scores["scores<br/><i>acquired</i>"]
    total["total<br/><i>computed</i>"]
    notes["notes<br/><i>written by hand, private</i>"]
    glossary["glossary<br/><i>written by hand, public</i>"]
    report["report<br/><i>written by hand</i>"]
    source -. "fetched" .-> scores
    scores -- input --> total
    total -. citation .-> report
    notes -. citation .-> report
    style source stroke-dasharray: 4 4
```

```toml
# scores.csv.evid: the table is whatever the source's latest release is.
version = 1
id = "scores"

[[productions]]
name = "fetch"
writes = ["subject"]
run = ["sh", "-c", 'cp "../upstream/$(cat ../upstream/latest).csv" "$1"', "sh", "{output}"]
locator.release = ["cat", "../upstream/latest"]
reconstruct = ["cp", "../upstream/{locator.release}.csv", "{output}"]
```

```toml
# total.txt.evid: the total is computed from the table and from nothing else.
version = 1
id = "total"

[[productions]]
name = "sum"
writes = ["subject"]
inputs = ["scores"]
stdout = true
run = ["awk", "-F,", "{{ s += $2 }} END {{ print s }}", "{input.scores}"]
```

The glossary's evidence file declares `[storage] encryption = false`. The notes declare
nothing, and the report declares two claims, `total` on its `## Total` section and `recount`
on its `## Recount` section, which cite `total` and `notes`.

By the confidentiality rules of the Ledger, `scores` is confidential because it has no
dependencies and does not request plaintext. `total` is confidential because it depends on
`scores`. `notes` is confidential for the same reason as `scores`. `report` is confidential
because it depends on both. Only `glossary` is public. A recipient therefore cannot be handed
the content of anything except the glossary, and the rest of this chapter explains how it
obtains most of it anyway.

## Three Kinds of Knowledge

Whether a version can be reproduced, and how, depends on where its content comes from. The
model distinguishes knowledge written by hand from knowledge generated by a method, and among
generated knowledge it distinguishes an acquisition, whose data comes from outside the project.
For reproduction, what matters is the source of the bytes.

| Kind | Where the content comes from | What a recipient needs | Route | In the example |
|---|---|---|---|---|
| computable | a function of other knowledge in the graph: the inputs of a run, or the cited parts a pin was made against | the exact content of those dependencies | replay | `total`, `report` |
| acquired | an outside source, as identified by the run's locator values | access to the source, and a reconstruction command | reconstruction | `scores` |
| original | nowhere else: a person wrote it, or a method made it up without inputs | the content itself | none, unless it is public | `notes`; `glossary` is public |

Computable knowledge carries in its evidence everything that determines it. Acquired
knowledge carries only a description of where it was obtained, which is useful only to
someone who can ask the same source the same question. Original knowledge carries nothing
from which it could be recovered, so it can be shared only by sharing it.

Public knowledge of any kind is the simple case. Its content may be given to anyone, so it is
published as a plaintext snapshot, and a recipient receives it rather than reproducing it.

## What a Record Offers

Every record says how the content of its version can be obtained by someone else. It offers
one of four things, chosen when the version is recorded from the kind of knowledge and from
whether its content is confidential.

| A record offers | When | What a recipient does with it |
|---|---|---|
| a plaintext snapshot | the content is public | fetches the shared chunks and restores them |
| a replay object | the content is confidential, and is a function of dependencies at least one of which is confidential | opens it with the exact content of every dependency |
| the locator values of an acquisition | the knowledge is acquired and its definition has a reconstruction command | runs the reconstruction command with those values |
| nothing, and the reason | none of the above applies | cannot reproduce the version |

The four are mutually exclusive in what a peer receives. Acquired content in particular is
never offered as a snapshot or a replay object between peers, even when it could be. A source
is fetched individually by every reader because the source, not a copy of it, is the authority
for what it said, and because access to it may require credentials, a licence, or an agreement
that one participant cannot pass to another.

Judgments travel with content. A public subject whose pins were made entirely against public
content publishes those pins in the clear. Otherwise the pins are encrypted, and they are
readable only with the key of the participant that made them. For every other participant they
arrive inside the replay object, along with the content they were made against. A recipient
that reproduces a hand-written subject therefore also holds its judgments, and its claims are
matched exactly as they were for the author, instead of appearing never to have been judged.

## Replay

A **replay object** is the adopted content of a confidential version, together with the
portable part of its private state, encrypted under a key that is derived from the exact
content of its dependencies. The portable state comprises the runs with the versions of the
inputs they read, the pins with the versions they were made against, and the claims returned
by productions. It omits what concerns only the author's working copy: run identifiers, failed
attempts, who recorded a pin, and locator values. The record names the replay object and the
evidence IDs whose content unlocks it, its **replay inputs**.

A recipient that holds the exact content of every replay input derives the same key and opens
the object. A recipient that lacks any of them, or holds a different version of any of them,
derives a different key, and the object does not open. Holding the inputs is therefore the
whole of the entitlement, which is precisely the rule AGENTS.md states: confidential content
can be opened by whoever has the key, or by whoever has the content of its dependencies.
The project key itself is never transferred. Only the participant that recorded a version can
open it with the key, so for every other participant replay is the only way in.

Replay does not execute the method. Executing it again would be a different thing: a method
may not be deterministic, may consult the clock or the network, may take hours, and may have
effects outside its output. None of that would make the result *the* recorded version. Replay
yields the bytes the author adopted, and the key derivation guarantees that it yields them only
to someone who could have computed them. A recipient who wants to run the method for itself is
free to do so after restoration; the result is then a new version of its own, judged by
identity like any other.

The key is bound to the evidence ID and to the list of replay inputs, so a replay object
cannot be presented as the content of another ID. Opening it verifies the content twice: the
decryption is authenticated, so any changed byte fails; the decoded content of generated
knowledge must have the snapshot ID recorded as its adopted version; and each input that was
used must have the snapshot ID recorded for it.

A replay input may itself be confidential and reproduced. Restoration proceeds in dependency
order and repeats as long as something new opens. In the example, a recipient that reconstructs
`scores` can then open `total`, whose only replay input is `scores`.

A replay object is not offered for a version whose content cannot be pinned down by its
dependencies alone: a version computed from its own previous version, a version that depends
on two different versions of the same knowledge, a member or a list of members, and a version
with more than 256 dependencies. Such a version is local-only.

Because the key is derived from the inputs, the confidentiality of replayed content is never
stronger than the unpredictability of its inputs. Anyone who can guess the inputs exactly can
open the result. The derivation is deliberately slow so that guessing is expensive, but content
computed from a small, guessable input should be treated as no more secret than that input.

A fixed citation to the subject's own earlier revision prevents replay publication.
Replay input IDs can identify external prerequisites, but using the same ID for
the version being opened and the fixed prerequisite cannot bootstrap the earlier
bytes. That fixed revision can still serve as local evidence.

## Reconstruction

An acquisition's content cannot be computed from anything in the graph. What its evidence can
record is the question that was asked: after every successful run, its **locator** values are
evaluated and recorded, either as fixed values or as the trimmed output of a command. In the
example, the locator of `scores` records which release was current when it was fetched.

Locator values are public. They travel in the record in the clear, and for that reason they may
not be computed from environment variables, which may hold secrets. A locator that records an
identity, a release number, a commit, a URL with a fixed revision, makes an acquisition
reproducible in principle: anyone who can reach the source can ask it for exactly that.

A **reconstruction command** turns this into practice. It is declared with the acquisition
as `reconstruct`, runs under the same execution settings as `run`, and can expand
`{locator.KEY}` with the recorded values. Its placeholders are checked when the evidence file
is read: a reconstruction command is valid only for an acquisition that has locator values, and
it may name only locator keys the acquisition declares.

When a recipient holds a received version of an acquisition that it has not run itself, it runs
the reconstruction command with the recorded locator values in place of the ordinary command,
and keeps the recorded values rather than evaluating the locator again. In the example, a
recipient that clones after the source has published release `v2` still obtains release `v1`,
because that is what the record says was fetched. The reconstruction records no new version.
When the author later fetches `v2` and records it, the recipient's next update reconstructs `v2`.

Reconstruction reproduces a version only if the source still answers the question the same
way. Sources change, disappear, and correct themselves. A reconstructed result is therefore
subject to the same test as every other: it is the recorded version only if its identity is
the recorded identity. New acquisition records carry a salted verifier derived from that
identity with the replay key derivation function. When verification fails, the reconstructed
bytes are discarded before adoption and dependent replay remains closed. Earlier locator
records need to be refreshed at the source to obtain a verifier.

## Knowledge That Cannot Be Reproduced

A version for which the record offers nothing is **local-only**. It is marked as such in the
record, with the reason, and the mark is reported by `status` and by `push`, which lists every
evidence ID whose content it could not make available as "local or unavailable". The structure
still travels: a recipient receives the definition, the dependencies, and the history, and
knows that a version exists that it cannot obtain.

| Reason | Example |
|---|---|
| the private editable subject has no replay inputs | `notes`: written by hand, confidential, depending on nothing |
| the acquisition has no reconstruction command | an acquisition that declares no `reconstruct` |
| the accepted subject has no portable snapshot | a confidential generated subject with no inputs, or one of the versions for which no replay object is offered |
| replay needs the exact locally available bytes of an input | `report`: one of its replay inputs, `notes`, is itself local-only |

The last reason propagates along the graph. A replay object can be opened only by someone who
holds all of its inputs, so if one input is local-only, so is everything whose replay needs it,
transitively. This is not a statement that nobody can open the result. It is a statement that
the record offers no route to it. A recipient who happens to hold the exact bytes of the
local-only input, because it was given them by other means, opens the dependent replay object
like any other, as the worked example shows.

What happens to a local-only version on the recipient's side follows from its kind. A
hand-written subject is missing until a person writes it, and whatever they write is their own
version. A generated subject is produced anew by the recipient's next update, which runs the
method and records the result as a new version on top of the received one. Neither is a
reproduction, and neither is presented as one.

Record capture follows replay prerequisites transitively. If a prerequisite becomes
local-only, each affected replay record names the immediate prerequisite on which it
waits. If availability changes again, a successor records the new availability
while preserving the earlier decision in history.

## How a Recipient Obtains Content

Taken together, the routes give one procedure. It is applied to each received version, in
dependency order, as part of every update and of every clone.

```mermaid
flowchart TD
    start(["received version of a pair"]) --> same{"working copy already holds<br/>content with the recorded identity?"}
    same -- yes --> done["nothing to do"]
    same -- no --> local{"working copy holds<br/>other content of its own?"}
    local -- yes --> refuse["<b>refused</b><br/>local content is never replaced"]
    local -- no --> offer{"what does the record offer?"}
    offer -- "plaintext snapshot" --> fetch["fetch the shared chunks"]
    offer -- "replay object" --> inputs{"exact content of every<br/>replay input held?"}
    inputs -- "no" --> wait["<b>waiting</b><br/>needs the exact input versions"]
    inputs -- yes --> open["derive the key and open"]
    offer -- "locator values" --> rebuild["run the reconstruction command<br/>with the recorded values"]
    offer -- nothing --> unavailable["<b>local-only</b><br/>written by hand: missing<br/>generated: produced anew as a new version"]
    fetch --> verify{"identity equals<br/>the recorded snapshot?"}
    open --> verify
    rebuild --> verify
    verify -- yes --> restored["<b>restored</b><br/>adopted atomically, no new record"]
    verify -- no --> rejected["<b>not reproduced</b><br/>nothing is adopted"]
    restored -. "may open a dependent replay" .-> start
```

Restoration writes the subject and its private state through the journal, like every other
adoption, so a version is either fully restored or not at all. It never replaces content that
the recipient has in its working copy and that is not a version it applied, because that
content may be work the recipient has not recorded yet. Such a version is refused with the
message that the subject "has local content; refusing to replace it with a recovered version",
and it is restored once the local content has been moved away.

## Waiting for Content

A received version whose replay object cannot yet be opened is **waiting**. Its content is not
in the working copy, and no production is run for that pair, not even when an update is forced.
The reason is the same as the reason for the propagation of change in
[The Currency of Knowledge](freshness.md): the recorded version is the present version of that
knowledge, and producing something else in its place would silently replace a version that the
recipient merely cannot see yet. Generated knowledge whose inputs include a waiting version
is not generated from anything else in its place, and waits as well.

A waiting version is reported on every update as needing "the exact input versions for its
accepted snapshot", and an update that leaves a version waiting, or that leaves a version
whose objects could not be fetched from any peer, exits with status 1. A waiting version
becomes restored without any further action as soon as its inputs are present: when they are
reproduced, received, or written by hand with exactly the right content.

Content that fails its identity check is treated the same way. A shared plaintext snapshot
whose chunks do not match their IDs is rejected as corrupt, the update fails, and nothing is
written. A replay object that does not authenticate is indistinguishable from one whose inputs
are not held, and the version keeps waiting.

## Reproduction and Confidentiality

Reproduction never lets content reach a participant who would not have been entitled to it
under the confidentiality rules of the Ledger. Each route can be checked against those rules.

| Route | What travels in the clear | Who can obtain the content |
|---|---|---|
| plaintext snapshot | the content | anyone; it is offered only for content whose every dependency is public |
| replay object | that the object exists, and the IDs of its replay inputs | whoever holds the exact content of every replay input |
| reconstruction | the locator values and the reconstruction command | whoever can reach the outside source; the project grants nothing |
| local-only | the definition, the dependencies, the reason | nobody through the project; only whoever already holds the content, or exactly the content it depends on |

In particular, a recipient who is denied the content of `total` but has its own access to the
source of `scores` obtains `total` all the same. It could have computed `total` itself from what
it holds, so giving it the adopted bytes reveals nothing it did not already have. The same
holds one step further for `report`: a participant who holds `notes` and has reproduced `total`
holds everything `report` was written against.

## A Worked Example

The example project is created in a directory `alpha`, next to a directory `upstream` holding
the source's releases and a bare peer `hub`. The source's latest release is `v1`.

```console
$ evidence update
changed   scores/fetch  subject changed sha256:5b3c0b9a8466  never run; run `evidence update`
changed   total/sum  subject changed sha256:aa67a169b0bb  upstream `scores` changed in this run
Affected: report
$ evidence update --pin notes glossary report
Pinned notes  0 claim(s)
Pinned glossary  0 claim(s)
Pinned report  2 claim(s)
$ evidence status
local-only  notes  the private editable subject has no replay inputs
local-only  report  replay needs the exact locally available bytes of notes
$ evidence push
Sent 10 record(s) and 8 object part(s).
Local or unavailable  notes (the private editable subject has no replay inputs)
Local or unavailable  report (replay needs the exact locally available bytes of notes)
```

The source then publishes `v2`, with a different score for Alice, and a second participant
clones the peer into `beta`.

```console
$ evidence clone hub beta
Received 10 record(s).
missing-object  report  the accepted version is unavailable from the configured peers
note      report needs the exact input versions for its accepted snapshot
restored  glossary
restored  total
changed   scores/fetch  subject changed sha256:5b3c0b9a8466  never run; run `evidence update`
Affected: report, total
```

The clone exits with status 1, because `report` is waiting. The table reconstructed in `beta`
has the same identity as the author's, `sha256:5b3c0b9a8466…`, although the source's latest
release is now `v2`, because the reconstruction asked for `v1`. The line reporting it as
changed describes the working copy, which had no table before; no version is recorded. What each pair has become in
`beta`:

| Pair | Offered by the record | In `beta` | New record in `beta` |
|---|---|---|---|
| `glossary` | plaintext snapshot | restored | no |
| `scores` | locator `release = "v1"` | reconstructed from `v1` | no |
| `total` | replay object, inputs `scores` | restored, after `scores` | no |
| `notes` | nothing: local-only | definition only; subject missing | no |
| `report` | replay object, inputs `notes`, `total` | waiting | no |

`notes` is never shared. Suppose its author gives the text to `beta` by other means. A copy
that differs by one character does not open `report`. An exact copy does, and `report` is
restored with both of its claims pinned exactly as the author pinned them.

```console
$ evidence update          # notes.md differs from the author's by one character
note      report needs the exact input versions for its accepted snapshot
$ evidence update          # notes.md is byte for byte the author's
restored  report
```

Finally, suppose the source rewrites its release `v1` and a third participant clones
into `gamma`. The reconstruction obtains the rewritten table in staging. Its identity,
`sha256:f854e1e8ce20…`, differs from the recorded `sha256:5b3c0b9a8466…`, so the
verifier rejects it before adoption. The clone reports that the reconstruction does
not match the recorded acquisition. `scores` stays missing and its dependents
`total` and `report` keep waiting.

## What Is Guaranteed

Every content a recipient comes to hold as a recorded version has that version's identity.
Content received in the clear, opened from a replay object, or rebuilt from an outside source is
checked against the ID it is supposed to have, and nothing is adopted when it differs. A
recipient therefore never holds content under a version it is not.

Every version whose content cannot be obtained is visible as such: either it is waiting, and
says what it waits for, or it is local-only, and says why. No version is silently missing.

No route gives content to a participant who could not have obtained it otherwise: public
content goes to anyone, computable content to whoever holds its inputs, acquired content to
whoever can ask its source, and original confidential content to nobody.
