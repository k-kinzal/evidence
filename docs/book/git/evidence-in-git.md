# Evidence in a Git Repository

This section puts a small project under Git, works through what belongs in the repository,
and verifies the setup by restoring a fresh checkout. The project contains the team's
score table, a total computed from it, and private review notes:

```text
team/
├── data/scores.csv          shared table (plaintext)
├── data/scores.csv.evid
├── reports/total.txt        produced from scores
├── reports/total.txt.evid
├── notes/reviews.md         private, hand-written
└── notes/reviews.md.evid
```

`scores.csv.evid` sets `[storage] encryption = false`, so both the table and the total
computed from it are stored as plaintext. `reviews.md.evid` omits `[storage]`, so the
review notes are encrypted (see [Snapshot Encryption](../internals/encryption.md) for how
that works).

## The Model: Three Kinds of Files in `.evidence/`

`.evidence/` holds three categories of files, and each relates to Git differently.

- **Shared state** is what another checkout needs to restore accepted versions: the
  lockfile (`.evidence/evidence.lock`) and the shared object stores it points into. This
  belongs in Git.
- **History** consists of the version records (`.evidence/distributed/records/`) and the
  objects they share. Commit this if you want the repository to carry each subject's
  version history.
- **Local state** is everything specific to one working copy: the local object store,
  run history, caches, the project lock, the encryption key, and the record of which
  version this copy has applied. This must never go into Git, and Evidence ignores it for
  you.

```mermaid
flowchart TB
  subgraph git["committed to Git"]
    evid["*.evid"]
    lock[".evidence/evidence.lock"]
    shared[".evidence/objects/plain/v1/<br>.evidence/objects/replay/v1/<br>.evidence/objects/pins/v1/"]
    rec[".evidence/distributed/records/<br>.evidence/distributed/objects/"]
  end
  subgraph local["Git-ignored"]
    store[".evidence/objects/blob/ tree/ sealed/"]
    priv[".evidence/private/ (key, private state)"]
    misc["history/, cache/, tmp/, journal/, lock,<br>config.local.toml, distributed/local/"]
  end
```

*Figure: What a Git repository holds, and what stays in each working copy.*

## What Evidence Writes for Git

`evidence init` creates an empty `.evidence/`:

```console
$ evidence init
Initialized evidence project in /path/to/team
$ ls -A .evidence
```

The first command that writes to the project adds the rest, including two files for Git:

```console
$ evidence update --pin scores reviews
Pinned scores  0 claim(s)
Pinned reviews  0 claim(s)
$ evidence update
changed   total/sum  subject changed sha256:917df3320d77  never run; run `evidence update`
$ ls -A .evidence
.gitattributes
.gitignore
cache
distributed
evidence.lock
history
journal
lock
objects
private
tmp
```

`.evidence/.gitignore` lists the local state:

```text
/tmp/
/cache/
/private/
/journal/
/objects/tmp/
/objects/blob/
/objects/tree/
/objects/sealed/
/history/
/lock
/config.local.toml
/distributed/local/
```

`.evidence/private/`, which holds the project's encryption key and private execution
state, gets a second line of defense: its own `.gitignore` containing `*` and owner-only
permissions:

```console
$ cat .evidence/private/.gitignore
*
$ ls -ld .evidence/private
drwx------@ 6 ab  wheel  192 11月 28 16:09 .evidence/private
```

`.evidence/.gitattributes` tells Git to treat the shared objects as opaque bytes:

```text
objects/plain/v1/** binary -filter -ident
objects/replay/v1/** binary -filter -ident -delta
objects/pins/v1/** binary -filter -ident -delta
distributed/records/** binary -filter -ident -delta
distributed/objects/** binary -filter -ident -delta
```

This matters more than it looks. Every one of these files is named after the SHA-256 hash
of its content, and Evidence verifies that hash on every read. If Git converted line
endings, ran a clean or smudge filter, or expanded keywords, the bytes would change and
Evidence would reject the file. `binary -filter -ident` disables all three. `-delta` also
stops Git from trying to delta-compress encrypted chunks against each other, which wastes
CPU time without saving space.

Commit both files.

## What to Commit

| Path | Commit? | Why |
|------|---------|-----|
| `*.evid` | Yes | The definitions themselves |
| `.evidence/config.toml` | Yes, if present | Project-wide settings |
| `.evidence/.gitignore`, `.evidence/.gitattributes` | Yes | The rules above |
| `.evidence/evidence.lock` | Yes | Names the accepted version of each shareable subject |
| `.evidence/objects/plain/v1/` | Yes | Plaintext snapshots named in the lockfile |
| `.evidence/objects/replay/v1/` | Yes | [Replay](../internals/replay.md) objects |
| `.evidence/objects/pins/v1/` | Yes | Encrypted pins |
| `.evidence/distributed/records/`, `.evidence/distributed/objects/` | Optional | Version records and the objects they share |
| Subjects | Your choice | See below |

Shared objects are split into chunks of at most 4 MiB, so no single file committed to Git
exceeds that size, no matter how large the subject is. That keeps your repository within
the per-file size limits enforced by many Git hosts, though overall repository size limits
still apply.

## Subjects: Commit, Restore, or Keep Out

Subjects are ordinary files, and Evidence never adds them to an ignore file. How you
handle them in Git is up to you:

- A **shareable subject**—one with a `plain` or `replay` entry in the lockfile—can be
  left out of Git entirely, because a fresh checkout restores it. Committing it does no
  harm and lets people read it directly on your Git host.
- A **private subject**, such as `notes/reviews.md`, has no shared copy. If it needs to
  stay private, exclude it from Git with your own `.gitignore` entry. Encrypting its
  snapshots doesn't stop `git add` from committing the working file itself.

Be careful when you first add an existing project to Git: `git add -A` will happily stage
`notes/reviews.md`, so always review what you stage.

## Restoring a Fresh Checkout

To see what a colleague receives, imagine a fresh checkout containing only the committed
files—the evidence files, `.evidence/.gitignore`, `.evidence/.gitattributes`, the
lockfile, the shared object stores, and the records—without any of the subjects. Before
updating, `evidence status` reports every subject as missing:

```console
$ evidence status
missing  scores  data/scores.csv
  subject file does not exist
missing  reviews  notes/reviews.md
  subject file does not exist
missing  total  reports/total.txt
  sum: never run; run `evidence update`
warning[missing-subject] data/scores.csv.evid: subject data/scores.csv does not exist yet
warning[missing-subject] notes/reviews.md.evid: subject notes/reviews.md does not exist yet
local-only  reviews  the private editable subject has no replay inputs
```

An ordinary update restores what it can:

```console
$ evidence update
restored  scores
restored  total
$ cat reports/total.txt
10
```

`restored` means the bytes came from the committed objects, so `total` didn't have to run.
Only the private subject remains missing:

```console
$ evidence status
missing  reviews  notes/reviews.md
  subject file does not exist
warning[missing-subject] notes/reviews.md.evid: subject notes/reviews.md does not exist yet
local-only  reviews  the private editable subject has no replay inputs
```

The checkout knows the review notes exist and why it can't restore them.

The records are optional for this. A checkout without `.evidence/distributed/` restores
the same subjects from the lockfile alone:

```console
$ evidence update
restored  scores
restored  total
```

Commit the records if you want the repository to carry each subject's history for
`evidence log`; leave them out if Git's own history is enough for you.

## Git and Peers Together

You can share a project through Git, through peers, or both, with one important difference
to keep in mind. Peers never transfer bytes retrieved by an acquisition; each peer runs
the acquisition itself. The lockfile, however, publishes every plaintext snapshot,
including an acquisition's result if its evidence file sets
`[storage] encryption = false`. That means a plaintext acquisition travels through Git
even though it wouldn't travel to a peer. Only declare an acquisition plaintext if you're
allowed to commit its data. See
[Acquisitions and Reconstruction](../distributed/acquisitions.md).
