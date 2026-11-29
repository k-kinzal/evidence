# Snapshot Encryption

Some knowledge isn't meant to leave the people who hold it—salaries, interview notes, or
customer data. Evidence lets that knowledge live alongside public knowledge in the same
project, cite it, and compute from it while keeping its content out of Git and away from
peers. It achieves this by choosing plaintext or encrypted storage for every new snapshot
and propagating that choice along the dependency graph.

## The Model: Confidentiality Flows Downstream

The rule is simple: content must not leak, either directly or through derived knowledge.
If `bands.txt` is computed from a private salary file, publishing `bands.txt` leaks part
of those salaries. Therefore, a snapshot is always encrypted whenever any of its
dependencies is encrypted—and it's also encrypted by default when it has no dependencies,
unless you explicitly declare it plaintext.

```mermaid
flowchart LR
  scores["scores<br>[storage] encryption = false"] --> total["total<br>plaintext (inherited)"]
  salaries["salaries<br>no setting: encrypted"] --> bands["bands<br>encrypted (inherited)"]
  salaries --> budget["budget (claim cites salaries)<br>encrypted (inherited)"]
```

*Figure: The running project. Plaintext and encryption both propagate along
dependencies.*

The dependencies that count are the ones Evidence knows about:

- The recorded inputs of a subject's productions
- The references of its claims
- For a list member, the list it belongs to

## How the Storage Is Chosen

For each new snapshot, `evidence update` combines the subject's `[storage] encryption`
setting with what its dependencies are:

| `[storage] encryption` | Dependencies | Snapshot |
|------------------------|--------------|----------|
| omitted | at least one, all plaintext | plaintext |
| omitted | none | encrypted |
| omitted | any encrypted, or of unknown storage | encrypted |
| `true` | any | encrypted |
| `false` | none, or all plaintext | plaintext |
| `false` | any encrypted, or of unknown storage | the update fails |

Look closely at the second row: a subject with no dependencies is encrypted by default
because Evidence can't tell where its content came from. That covers every written subject
without citations as well as every acquisition. Since a written file is often the exact
kind of material that should stay private, Evidence errs on the side of caution. To share
one, declare it plaintext explicitly:

```toml
version = 1
id = "scores"

[storage]
encryption = false
```

## The Running Project

In the project from [Objects](objects.md), `scores` sets `encryption = false`, and
`total`—computed solely from `scores`—inherits plaintext. Both appear in the lockfile as
`plain` entries and can be restored by any peer or Git checkout.

`salaries` has no `[storage]` setting. `bands` counts its salary bands with a production,
and `budget` has a claim citing it. After pinning and updating, `evidence status` reports
all three as `local-only`:

```console
$ evidence status
local-only  salaries  the private editable subject has no replay inputs
local-only  bands  replay needs the exact locally available bytes of salaries
local-only  budget  replay needs the exact locally available bytes of salaries
```

`local-only` means peers receive the version records without their content, though the
reasons differ. `salaries` has no shared copy at all, whereas `bands` and `budget` each
have a [replay](replay.md) object that can only be opened by someone holding the exact
bytes of `salaries`.

## Asking for Plaintext

`encryption = false` is a request, not an override. Suppose someone decides that the count
of salary bands is harmless and adds `encryption = false` to `bands`. The next update
refuses:

```console
$ evidence update
failed    bands/count    the production definition changed since the last run; input `salaries` changed (sha256:384d09538702 -> sha256:cc8d46417c0f)
          `bands` requests plaintext snapshots ([storage] encryption = false), but `salaries` is encrypted
```

The update refuses to publish content derived from a private input. To share `bands`, you
have to share its input first—a decision that belongs on `salaries`, not `bands`.

## Asking for Encryption

`encryption = true` encrypts a subject even when everything it depends on is plaintext.
You need this when a command reads more than it declares. Evidence follows declared
`inputs` and claim references, but a production's command can read any file or call any
service. If it reads private data that isn't an input, Evidence can't know. Declare
everything a command reads in `inputs`, and set `encryption = true` when it also reads
private data from outside the project.

## Turning Encryption Off for a Project

To store new snapshots as plaintext throughout a project, set this in
`.evidence/config.toml` or a local configuration layer:

```toml
[store]
encryption = false
```

This overrides every `[storage]` setting, with an important trade-off: snapshots are
stored unencrypted in the local object store only. They aren't published to
`.evidence/objects/plain/v1/` or as replay objects, so Git checkouts and peers can't
restore them, and `evidence status` lists them as `local-only`. Use this setting only for
a project that never leaves one machine.

## Where Encrypted Snapshots Live

| Path | Contents |
|------|----------|
| `.evidence/private/key` | The project's random 32-byte key |
| `.evidence/objects/sealed/` | Encrypted objects, named by the SHA-256 of their ciphertext |
| `.evidence/private/lookup/` | The index from snapshot IDs to sealed objects |

Objects are encrypted and authenticated with XChaCha20-Poly1305. The key is created the
first time Evidence writes to the project, and `.evidence/private/` is owner-only:

```console
$ ls -la .evidence/private
drwx------@  6 ab  wheel  192 11月 28 16:08 .
drwxr-xr-x@ 14 ab  wheel  448 11月 28 16:20 ..
-rw-------@  1 ab  wheel    2 11月 28 16:08 .gitignore
-rw-------@  1 ab  wheel   32 11月 28 16:08 key
drwxr-xr-x@  3 ab  wheel   96 11月 28 16:08 lookup
drwxr-xr-x@  8 ab  wheel  256 11月 28 16:08 state
```

All of these paths are Git-ignored and never sent to a peer. That means the key exists in
only one place, so back it up alongside your working copy. Without it, a project with
encrypted snapshots refuses to open:

```console
$ evidence status
error: encrypted snapshots exist but .evidence/private/key is missing
```

## What Stays Public

Encryption covers only snapshot *content*. A version's structure travels openly in its
record:

- The evidence file's text, including production commands and claim selectors
- The IDs of the subject's dependencies
- The reason a version is `local-only`
- An acquisition's locator values

A peer that clones the running project knows that `salaries` exists, that `bands` counts
lines in it with `grep`, and that `budget` cites it under the heading `# Budget`—but it
doesn't know any salaries. Keep secrets out of evidence files and locator values.
