# Replay

Encryption keeps private knowledge private, but it creates a problem. Ben is allowed to
see the salary file; he got it from HR the usual way. The project's `bands` and `budget`
were derived from that same file, and he could rebuild them himself. Because the project
key never leaves Ana's working copy, however, the accepted versions in her project are
locked away from him—and re-running `bands` gives him *a* result, not necessarily *the*
accepted one.

*Replay* solves this. Alongside the locally sealed copy, Evidence publishes the accepted
version encrypted with a key derived from the exact input bytes. Anyone who holds those
bytes can open it without the project key and without running a command; anyone who
doesn't learns only that the version exists.

## The Model: The Inputs Are the Key

```mermaid
flowchart LR
  inp["exact bytes of salaries"] --> kdf["Argon2id"]
  ctx["salt, evidence ID, input IDs"] --> kdf
  kdf --> key["replay key"]
  key --> open{"decrypt replay object"}
  obj[("objects/replay/v1/")] --> open
  open --> sub["accepted bands.txt"]
```

*Figure: A replay key is derived, never stored. The same inputs give the same key.*

Evidence derives the replay key from:

- A random 16-byte salt, stored alongside the object
- The evidence ID and the IDs of its inputs
- The exact bytes of every input snapshot, files and directories alike

Those inputs are hashed together and stretched with Argon2id (64 MiB of memory, 3 passes,
4 lanes) into a key, and the object is encrypted and authenticated with
XChaCha20-Poly1305. The replay object contains the subject's snapshot and the state needed
to accept it, while leaving out run details and locator values. Object and chunk names are
digests of the ciphertext, so they reveal nothing about the content.

Keep one limitation in mind: Argon2id makes each guess expensive, but it can't protect
low-entropy inputs. If an input is a single number between 1 and 100, anyone can try all
hundred. Rely on replay only when the inputs are hard to guess.

## When a Replay Object Is Created

`evidence update` creates a replay object for a new encrypted snapshot when all of the
following hold:

- Project-wide encryption is enabled (`[store] encryption` is not `false`).
- At least one recorded input or claim reference is encrypted and has no local plaintext
  copy.
- Each input ID has exactly one recorded version, and there are at most 256 input IDs.
- The subject is inside the project, isn't a list or a list member, and isn't produced by
  a command that reads its own previous version.
- Its claims have no fixed citation to an earlier revision of the same subject.

In the running project, both `bands` (produced from `salaries`) and `budget` (whose claim
cites `salaries`) qualify. `salaries` itself doesn't—it has no inputs to derive a key
from, which is what its `local-only` reason explains:

```text
local-only  salaries  the private editable subject has no replay inputs
local-only  bands  replay needs the exact locally available bytes of salaries
local-only  budget  replay needs the exact locally available bytes of salaries
```

The lockfile and the version records both name the replay object and its inputs:

```json
"bands": {
  "replay": {
    "version": 1,
    "object": "sha256:6c0931ff3f7fdf2f19deeaef258dbef326babfc18d85cad5d7280c997db569e5",
    "inputs": [
      "salaries"
    ]
  }
}
```

The replay object therefore travels both through Git and via `evidence push`. When Ana
pushes, Evidence lists what peers can't restore on their own:

```console
$ evidence push
Sent 9 record(s) and 22 object part(s).
Local or unavailable  bands (replay needs the exact locally available bytes of salaries)
Local or unavailable  budget (replay needs the exact locally available bytes of salaries)
Local or unavailable  salaries (the private editable subject has no replay inputs)
```

## Opening a Version

When Ben clones the project, everything public is restored while the private subjects stay
missing:

```console
$ evidence clone shared ben
Cloned evidence project in /path/to/ben
Received 9 record(s).
missing-object  bands  the accepted version is unavailable from the configured peers
missing-object  budget  the accepted version is unavailable from the configured peers
note      bands needs the exact input versions for its accepted snapshot
note      budget needs the exact input versions for its accepted snapshot
restored  raw
restored  rounds
restored  scores
restored  total
```

The clone exits with status `1`, and the `note` lines explain what's missing: the exact
input versions. Ben's working copy now has the evidence files for `salaries`, `bands`, and
`budget`, but none of their subjects.

Ben places the salary file he received from HR at `notes/salaries.md` and runs
`evidence update`:

```console
$ evidence update
restored  bands
restored  budget
$ cat reports/bands.txt
1
```

Both lines show `restored`, not `changed`, because no production ran. `evidence update`
read `notes/salaries.md`, derived the key, and decrypted both replay objects. Ben now has
the exact versions Ana accepted, and `evidence status` shows the same `local-only` reasons
as hers:

```console
$ evidence status
local-only  salaries  the private editable subject has no replay inputs
local-only  bands  replay needs the exact locally available bytes of salaries
local-only  budget  replay needs the exact locally available bytes of salaries
```

## The Wrong Bytes

Eve has an older salary file that differs by a single line. In her clone, the derived key
doesn't match, so the accepted versions stay locked:

```console
$ evidence update
note      bands needs the exact input versions for its accepted snapshot
note      budget needs the exact input versions for its accepted snapshot
```

Nothing is guessed or approximated. A replay object opens only for the exact,
byte-for-byte input—or not at all—and a failed attempt reveals nothing about how close the
input was.

## Rebuilt Inputs

An input doesn't have to be copied manually. If it comes from an acquisition, running that
acquisition locally supplies the bytes, and whenever the run returns the exact bytes the
author got, the replay object opens. For sources that change over time, give the
acquisition a `reconstruct` command so every reader can fetch the same version; see
[Acquisitions and Reconstruction](../distributed/acquisitions.md).

The same mechanism works in a Git checkout that includes `.evidence/evidence.lock` and
`.evidence/objects/replay/v1/`. Anyone who keeps the exact inputs can reopen the version
at any time.
