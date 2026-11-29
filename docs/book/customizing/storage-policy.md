# Storage Policy

Every time Evidence records a version, it stores the content—the *snapshot*—in the
project's object store. Each snapshot is stored in one of two ways:

- **Plaintext** snapshots can be shared. Peers receive them with `evidence push` and
  `evidence clone`, and a Git checkout of the project can restore them.
- **Encrypted** snapshots are sealed with a key that never leaves the project. Peers still
  receive the *record* that the version exists, so history stays complete everywhere, but
  they can't read or restore its content. `evidence status` lists such knowledge as
  `local-only`.

This section explains how Evidence chooses between the two, how to change its choice, and
what to look out for. [Snapshot Encryption](../internals/encryption.md) describes the
mechanism underneath: the key, the algorithm, and where the files live.

## The Rule: Content Must Not Leak

The default is built around a single rule: content must not leave the project unless
Evidence knows it's safe to share, either directly or through derived knowledge. A total
computed from a confidential table can leak the table just as surely as a copy would.

Evidence therefore decides storage per pair based on its dependencies: the inputs of its
productions and the references of its claims.

```mermaid
flowchart TD
    start(["new snapshot"]) --> s{"[storage] encryption<br/>in the evidence file?"}
    s -->|true| enc["encrypted"]
    s -->|false| f{"all dependencies<br/>plaintext?"}
    f -->|yes, or none| plain["plaintext"]
    f -->|no| fail["the update fails"]
    s -->|not set| d{"any dependencies?"}
    d -->|none| enc
    d -->|"all plaintext"| plain
    d -->|"any encrypted<br/>or unknown"| enc
```

*Figure: How Evidence chooses the storage of a new snapshot.*

Three rules govern that decision:

- **Knowledge with no dependencies is encrypted by default.** This covers everything you
  write by hand without citations, such as the score table, as well as acquisitions that
  fetch data from outside. Evidence can't know where such content came from, so it assumes
  it might be private.
- **Derived knowledge inherits its storage policy.** If everything a production reads or a
  claim cites is plaintext, the result is plaintext. If any dependency is encrypted or has
  unknown storage, the result is encrypted.
- **Your evidence file can set the policy explicitly.** `[storage] encryption = false`
  requests plaintext, and `[storage] encryption = true` forces encryption.

## Declaring Knowledge Shareable

You did this on the first page of [Evidence Basics](../basics/getting-a-project.md). The
score table started out `local-only`:

```console
$ evidence status
local-only  scores  the private editable subject has no replay inputs
```

The table is meant to be shared, so its evidence file declares it plaintext:

```toml
[storage]
encryption = false
```

Everything built from it—`total`, `top`, `card`, and the summary—then inherited plaintext
storage without any settings of its own. That's why the clone at the end of that page
could restore every subject. As a rule, declare plaintext once for each piece of original
data at the root of the graph, and let everything downstream inherit it.

Before you do, ask yourself the same question the default is asking: *is this content mine
to publish?* Once pushed, a record can't be taken back from a peer that received it—Evidence
only adds records, and so do your peers.

## When Private Data Flows Downstream

Now suppose you keep private notes in the project without a `[storage]` table:

```toml
version = 1
id = "private"
```

Along with them, you define a production that counts their lines with `inputs = ["private"]`,
also without any `[storage]` setting. After you pin the notes and run `evidence update`,
both pairs are `local-only` for different reasons:

```console
$ evidence status
local-only  private  the private editable subject has no replay inputs
local-only  count  replay needs the exact locally available bytes of private
```

The notes are private by default, and the count is private because it's derived from them.
Inheritance is working as intended: even a line count can reveal something about the
notes, so it stays private too.

If you try to force the count out with `[storage] encryption = false`, Evidence refuses to
adopt the result:

```console
$ evidence update
 WARN failed id=count production=count error=`count` requests plaintext snapshots ([storage] encryption = false), but `private` is encrypted
failed    count/count    never run; run `evidence update`
          `count` requests plaintext snapshots ([storage] encryption = false), but `private` is encrypted
```

`encryption = false` is a request, not an override. To publish the count, you'd have to
publish the notes first; if that isn't acceptable, the count can't be shared.

## Keeping Derived Knowledge Private

The opposite situation is less obvious and more dangerous. Evidence follows *declared*
inputs, but a command can read anything: an environment variable, a file outside the
project, or a database. If a production reads private data it doesn't declare, Evidence
can classify the result as plaintext when every declared dependency is plaintext.

Declare everything a command reads in `inputs`. When you can't—because the data lives
outside the project—mark the result private yourself:

```toml
[storage]
encryption = true
```

When you add that setting to `total` in the score project, `evidence update` re-records
its storage and reevaluates downstream dependencies:

```console
$ evidence update
changed   total/sum  subject unchanged sha256:64aeb9975f23  the production definition changed since the last run; the subject's storage policy or evidence dependencies changed
changed   card/render  subject unchanged sha256:c3cc4f996727  upstream `total` changed in this run
Affected: summary
$ evidence status
local-only  card  the accepted subject has no portable snapshot
local-only  total  the accepted subject has no portable snapshot
```

The content of `total` is identical (`subject unchanged`), but switching it to encrypted
storage still counts as a change. Because `card` reads `total`, it's recorded again and
inherits encryption as well. Keep in mind that any plaintext versions of `total` you
already pushed remain with the peers that received them—changing the policy only affects
new snapshots.

## What Local-Only Means in Practice

Encrypted knowledge works normally inside your own project: productions read it, claims
cite it, and `evidence status` checks it. The differences only appear at the boundaries:

- `evidence push` sends its records without its content and lists the pair after the
  summary. For a pair with the ID `a`, the output includes:

  ```text
  Local or unavailable  a (the private editable subject has no replay inputs)
  ```

- A clone receives the records and reports the subject as `missing` because there's no
  portable snapshot to restore it from.

Keep `.evidence/private/` with your working copy. It holds the encryption key, and without
it your encrypted snapshots can't be read. Never copy it anywhere you wouldn't copy the
private data itself.

Encryption covers content only. The record of every version is shared openly: the text of
the evidence file, including production commands, and the IDs of its dependencies. Keep
secrets out of evidence files.

## Choosing a Policy

For most projects, the decisions come down to these:

| Situation | Policy |
|---|---|
| Original data you want to share | `[storage] encryption = false` on that pair |
| Results computed from shared data | Nothing; they inherit plaintext |
| Notes, drafts, or anything you haven't decided about | Nothing; the default keeps it local |
| Results computed from private data | Nothing; they inherit encryption |
| A command that reads private data it doesn't declare | `[storage] encryption = true` on its pair |
