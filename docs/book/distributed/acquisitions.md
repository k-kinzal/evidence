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

## Which Commands Are Acquisitions

Declare `[commands.<name>.reproduce]` on a command that obtains an external source.
Commands without a `reproduce` section share their adopted snapshots normally (in
plaintext when `visibility = "public"`, or encrypted under a dual-wrapped DEK when
confidential). Commands with a `reproduce` section never copy acquired bytes between
peers; instead, each peer reacquires the source itself.

## Each Peer Runs Its Own Acquisitions

Suppose the team tracks an exchange-rate feed. A program named `fetch-report` writes the
latest report to the path given as its last argument, with the report's version on the
first line:

```toml
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "rates"

[evidence]
by = "fetch"

[commands.fetch]
run = ["fetch-report", "--latest", "{output}"]

[commands.fetch.reproduce]
locate = {}
```

Ana runs `evidence update` and gets the current report. When Ben clones the project, the
record for `rates` arrives without its content, and Ben's update runs `fetch-report` on
his machine. If the feed published a new version in between, Ben's copy holds different
data from Ana's. Neither is wrong: each is a faithful record of what that person retrieved
and when.

For data that changes, though, a team usually wants everyone to work from the *same*
version.

## Reconstructing a Published Version

To let peers retrieve the same version, populate `locate` and `run` under
`[commands.<name>.reproduce]`:

```toml
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "rates"

[evidence]
by = "fetch"

[commands.fetch]
run = ["fetch-report", "--latest", "{output}"]

[commands.fetch.reproduce]
locate.version = ["sh", "-c", "sed -n 's/^version=//p' {output}"]
run = ["fetch-report", "--version", "{locate.version}", "{output}"]
```

`locate` entries describe where the content came from. They're evaluated after each
successful `run`: a string is used as-is after placeholder expansion (excluding
`{env.NAME}`), while a list is a command whose trimmed standard output becomes the value.
Here, the locator reads the version from the first line of the result.

`reproduce.run` is the command that retrieves a specific version. It inherits the parent
command's settings (`stdout`, `stdin`, `env`, `cwd`, `timeout`) unless overridden, and can
use `{locate.KEY}` placeholders.

When `reproduce.run` and `reproduce.locate` are defined, each run record carries the
locator values. A peer that receives the record runs `reproduce.run` with those values
instead of `run`. Ana runs the acquisition:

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
sha256:721c6da473d8 define  2026-11-28T06:45:38.92153Z    +$schema +commands.fetch.reproduce.locate.version +commands.fetch.reproduce.run +commands.fetch.run +evidence.by +id
```

The `changed` line shows that Ben's project ran the retrieval itself, and the snapshot ID
(`sha256:5dfd06109ddf`) confirms that it received the exact same bytes. The `acquisition`
entry in Ana's `run` record is what carried the locator.

Be careful what you put in a locator: for public definitions, its values are published in
the record in plain text to every peer (for confidential definitions, they are sealed with
the project key). Store version numbers or time ranges there, never tokens, credentials,
or private queries.

## Acquisitions Peers Cannot Rebuild

A `[commands.<name>.reproduce]` table without `reproduce.run` (or without `locate`) gives
peers no way to retrieve the version it recorded. Its subject stays local to the project
that ran it, and both `evidence status` and `evidence push` flag it:

```text
local-only  feed  the command has no `reproduce.run` command
```

The record still travels, so peers know the version exists. If they need the same data,
add `reproduce.locate` and `reproduce.run`; if they don't, the warning is a reminder that
their copy will be their own retrieval.

## Acquired Data and Encryption

Acquired inputs may contain confidential material. Derived confidential snapshots are
encrypted under a fresh random DEK dual-wrapped for both project-key holders and holders
of the exact confidential dependency snapshots. When another peer reacquires the exact
source bytes (matching the recorded snapshot ID), those bytes can unlock downstream
confidential snapshots via the dependency-possession wrap even without the project key.

## Acquisitions and Git

Git distributes the record containing the reconstruction contract. Evidence leaves the acquired subject out of the shared snapshot store. Each receiver reconstructs the named version using its own access to the source.
