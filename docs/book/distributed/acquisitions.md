# Acquisitions and Reconstruction

So far, every subject in this chapter was written by someone on the team, and its
accepted bytes could be copied from peer to peer. Much knowledge doesn't start that
way—it's downloaded, queried from an API, or exported from a database. Evidence calls a
production that brings data in from outside the project an *acquisition*, and treats it
differently in one essential way: **peers never send each other the bytes an acquisition
retrieved.**

## The Model: Everyone Collects for Themselves

There are two reasons for this rule.

The first is access. The data behind an acquisition usually belongs to someone else, and
whoever ran the acquisition did so with their own credentials. Passing the result along
would hand it to people who never had access to the source. With Evidence, each
participant who wants the data runs the acquisition with their own credentials and gets
whatever the source is willing to give them.

The second is evidence. For generated knowledge, the evidence is how it was generated.
Copying someone's download proves nothing about the source, whereas running the same
retrieval does. What travels between peers is therefore the *definition* of the
acquisition—its command and settings—plus, if you provide it, enough information to
retrieve the same version again.

```mermaid
flowchart LR
  src[("external source")]
  ana["Ana"] -- "run with Ana's access" --> src
  ben["Ben"] -- "run with Ben's access" --> src
  ana -- "records: definition, locator values" --> shared[("shared")]
  shared --> ben
```

*Figure: Records travel between peers; acquired bytes do not. Each peer runs the
acquisition against the source itself.*

## Which Productions Are Acquisitions

A production that writes the subject and has no `inputs` is an acquisition by default.
That covers most downloads and queries. Two settings override this default:

- `acquisition = false` marks an inputless production that generates original content,
  such as a script that writes a fixed table. Its result can be shared like any other.
- `acquisition = true` marks a production that has inputs but also reads external data,
  such as a command that enriches a local table with an API lookup.

```toml
[[productions]]
name = "generate"
writes = ["subject"]
acquisition = false
run = ["sh", "-c", "seq 3 > {output}"]
```

An inputless production has no dependencies, so its snapshots are encrypted by default,
even with `acquisition = false`. Add `[storage] encryption = false` if its result should be
shared as plaintext (see [Snapshot Encryption](../internals/encryption.md)). Without it,
`evidence status` reports the subject as local:

```text
local-only  seed  the accepted subject has no portable snapshot
```

## Each Peer Runs Its Own Acquisitions

Suppose the team tracks an exchange-rate feed. A program named `fetch-report` writes the
latest report to the path given as its last argument, with the report's version on the
first line:

```toml
version = 1
id = "rates"

[[productions]]
name = "fetch"
writes = ["subject"]
run = ["fetch-report", "--latest", "{output}"]
```

Ana runs `evidence update` and gets the current report. When Ben clones the project, the
record for `rates` arrives without its content, and Ben's update runs `fetch-report` on
his machine. If the feed published a new version in between, Ben's copy holds different
data from Ana's. Neither is wrong: each is a faithful record of what that person retrieved
and when.

For data that changes, though, a team usually wants everyone to work from the *same*
version.

## Reconstructing a Published Version

To let peers retrieve the same version, give the acquisition a `locator` and a
`reconstruct` command:

```toml
version = 1
id = "rates"

[[productions]]
name = "fetch"
writes = ["subject"]
run = ["fetch-report", "--latest", "{output}"]
reconstruct = ["fetch-report", "--version", "{locator.version}", "{output}"]
locator.version = ["sh", "-c", "sed -n 's/^version=//p' {output}"]
```

`locator` entries describe where the content came from. They're evaluated after each
successful run: a string is used as-is after placeholder expansion, while a list is a
command whose trimmed standard output becomes the value. Here, the locator reads the
version from the first line of the result.

`reconstruct` is a second command that retrieves a specific version. It runs with the same
settings and output placeholders as `run`, and it can also use `{locator.KEY}`.

When `reconstruct` is defined, each run record carries the locator values. A peer that
receives the record runs `reconstruct` with those values instead of `run`. Ana runs the
acquisition:

```console
ana$ evidence update
changed   rates/fetch  subject changed sha256:5dfd06109ddf  never run; run `evidence update`
ana$ cat rates.txt
version=v2
rate=1.12
```

By the time Ben clones, the feed's latest version on his side is `v1`. Even so, his clone
retrieves Ana's version and gets the same snapshot ID:

```console
ben$ evidence clone ../peer work
Cloned evidence project in /path/to/work
Received 2 record(s).
changed   rates/fetch  subject changed sha256:5dfd06109ddf  never run; run `evidence update`
ben$ cat work/rates.txt
version=v2
rate=1.12
ben$ evidence -C work log rates
sha256:ef32d6d45e4e run  2026-11-28T06:45:38.92153Z    acquisition  sha256:721c6da473d8
sha256:721c6da473d8 define  2026-11-28T06:45:38.92153Z    +id +productions.fetch.locator.version +productions.fetch.name +productions.fetch.reconstruct +productions.fetch.run +productions.fetch.writes +version
```

The `changed` line shows that Ben's project ran the retrieval itself, and the snapshot ID
(`sha256:5dfd06109ddf`) confirms that it received the exact same bytes. The `acquisition`
entry in Ana's `run` record is what carried the locator.

Be careful what you put in a locator: its values are published in the record in plain
text to every peer. Store public version numbers or time ranges there, never tokens,
credentials, or private queries.

## Acquisitions Peers Cannot Rebuild

An acquisition with an `interval` or a `locator`, but no `reconstruct`, gives peers no way
to retrieve the version it recorded. Its subject stays local to the project that ran it,
and both `evidence status` and `evidence push` flag it:

```text
local-only  feed  the acquisition has no reconstruction command
```

The record still travels, so peers know the version exists. If they need the same data,
add a `reconstruct` command; if they don't, the warning is a reminder that their copy will
be their own retrieval.

## Acquired Data and Encryption

Because an acquisition has no inputs Evidence can see, its result is encrypted by default,
and anything derived from it is encrypted too. Peers can't restore that derived knowledge
as plaintext. They can, however, open it through [replay](../internals/replay.md) once
their own run of the acquisition produces the exact bytes the author's run produced. A
`reconstruct` command is what makes that reliable for data that changes over time.

## Acquisitions and Git

Git isn't a peer, and the rule above applies only to peers. If an acquisition is declared
plaintext with `[storage] encryption = false`, its accepted snapshot is published in
`.evidence/evidence.lock` like any other plaintext snapshot, and a fresh Git checkout
restores it without running the acquisition. Use that only for data you're allowed to
commit. See [Evidence in a Git Repository](../git/evidence-in-git.md).
