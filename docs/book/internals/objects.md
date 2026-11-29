# Objects

Records describe versions; *objects* hold the bytes. This section follows one project
from an empty `.evidence/` to a store with plain files, a directory, a large file, and
encrypted material, explaining each part of the layout along the way.

## The Model: Content-Addressed Storage, Twice

Evidence stores bytes in two layers.

The **local store** is a content-addressed filesystem for this working copy: files are
*blobs*, directories are *trees*, and each is named by its ID. It's where Evidence keeps
every snapshot it has seen—including encrypted ones and old versions—so it can compare,
restore, and diff without contacting anyone. It never leaves the working copy.

The **shared stores** hold the subset of snapshots that other projects can restore,
formatted for transfer and Git: each snapshot is stored as a *manifest* listing *chunks*
of at most 4 MiB. Peers exchange these objects, and you can commit them to Git.

```mermaid
flowchart LR
  subgraph local["local store (never shared)"]
    blob["objects/blob/"]
    tree["objects/tree/"]
    sealed["objects/sealed/"]
  end
  subgraph shared["shared stores"]
    plain["objects/plain/v1/"]
    replay["objects/replay/v1/"]
    pins["objects/pins/v1/"]
  end
  blob -- "plaintext snapshot" --> plain
  sealed -. "re-encrypted for replay" .-> replay
  sealed -. "encrypted pin state" .-> pins
```

*Figure: The two layers. Only the shared stores are committed to Git or sent to peers.*

The snapshot ID stays the same regardless of how the bytes are stored—chunking,
encrypting, or moving a snapshot between stores never changes its ID.

## The First Snapshot

A new project has an empty `.evidence/`:

```console
$ evidence init
Initialized evidence project in /path/to/ana
$ find .evidence -print
.evidence
```

Ana pins a small table, `data/scores.csv`, declared plaintext with
`[storage] encryption = false`, and `.evidence/` fills up:

```console
$ evidence update --pin scores
Pinned scores  0 claim(s)
$ find .evidence -type f
.evidence/distributed/records/5b/d0d18bbf350c7b0ea3a2745a21c0b6463d77dcc1410730031a9612cfcad73c
.evidence/distributed/records/7f/1a214f435336858d367116dcaa302e4d67a8dc84912c028466379700548fe2
.evidence/distributed/objects/plain/v1/chunk/50/9b51806bb59f51c2c1b3bec1802e4ef5f5fa50d5a96b787f21da7e4dfb8cb2
.evidence/distributed/objects/plain/v1/manifest/9b/883cf0b5a6571f78717ee27b9277ef8104abdb3482c77ab62eb8b416a53f1e
.evidence/distributed/local/receipts/_authored/5b/d0d18bbf350c7b0ea3a2745a21c0b6463d77dcc1410730031a9612cfcad73c
.evidence/distributed/local/receipts/_authored/7f/1a214f435336858d367116dcaa302e4d67a8dc84912c028466379700548fe2
.evidence/distributed/local/view.json
.evidence/lock
.evidence/objects/plain/v1/chunk/50/9b51806bb59f51c2c1b3bec1802e4ef5f5fa50d5a96b787f21da7e4dfb8cb2
.evidence/objects/plain/v1/manifest/9b/883cf0b5a6571f78717ee27b9277ef8104abdb3482c77ab62eb8b416a53f1e
.evidence/objects/blob/50/9b51806bb59f51c2c1b3bec1802e4ef5f5fa50d5a96b787f21da7e4dfb8cb2
.evidence/.gitignore
.evidence/private/key
.evidence/private/state/14412ca8d7530a40b452ddac0c470d6291a700a86bb767bb228f05e0979c72d1
.evidence/private/.gitignore
.evidence/.gitattributes
.evidence/evidence.lock
```

That's a lot of files for one small table, so it helps to break them down. Start by comparing the
filenames with the table's SHA-256 hash:

```console
$ shasum -a 256 data/scores.csv
509b51806bb59f51c2c1b3bec1802e4ef5f5fa50d5a96b787f21da7e4dfb8cb2  data/scores.csv
```

- `objects/blob/50/9b51…` is the file in the local store, named by its SHA-256 hash and
  fanned out into subdirectories by the first two hex digits, much like Git's
  `.git/objects/`. Unlike Git, Evidence stores the content as is, without compression.
- `objects/plain/v1/manifest/9b/883c…` and `objects/plain/v1/chunk/50/9b51…` are the
  shared copy. Because the table is smaller than 4 MiB, it fits in a single chunk whose
  name is again the file's hash. The manifest lists that chunk and is named by its own
  hash.
- `distributed/objects/plain/v1/…` holds the same manifest and chunk in the store used for
  peer exchange. Pushes and fetches read from and write to this directory.
- The two files under `records/` are version records: one for `scores`, and one for
  `total`, whose evidence file already existed. [Records](records.md) covers them in
  detail.
- `private/key` was generated on this first write, even though nothing is encrypted yet.
  `private/state/` holds this working copy's private execution state.

The remaining files—`lock`, `.gitignore`, `.gitattributes`, and `distributed/local/`—are
this working copy's bookkeeping and Git rules; see
[Evidence in a Git Repository](../git/evidence-in-git.md).

## Productions and the Lockfile

Running the update computes `total` from `scores`:

```console
$ evidence update
changed   total/sum  subject changed sha256:917df3320d77  never run; run `evidence update`
$ shasum -a 256 reports/total.txt
917df3320d778ddbaa5c5c7742bc4046bf803c36ed2b050f30844ed206783469  reports/total.txt
$ find .evidence/objects -type f
.evidence/objects/plain/v1/chunk/50/9b51806bb59f51c2c1b3bec1802e4ef5f5fa50d5a96b787f21da7e4dfb8cb2
.evidence/objects/plain/v1/chunk/91/7df3320d778ddbaa5c5c7742bc4046bf803c36ed2b050f30844ed206783469
.evidence/objects/plain/v1/manifest/9b/883cf0b5a6571f78717ee27b9277ef8104abdb3482c77ab62eb8b416a53f1e
.evidence/objects/plain/v1/manifest/07/270c4c608d1dda0936e21b840b345bdd5c35052a9591580e45160d9783c20b
.evidence/objects/blob/50/9b51806bb59f51c2c1b3bec1802e4ef5f5fa50d5a96b787f21da7e4dfb8cb2
.evidence/objects/blob/91/7df3320d778ddbaa5c5c7742bc4046bf803c36ed2b050f30844ed206783469
```

The `changed` line prints the new snapshot ID, `917df3320d77`, which is the hash of
`reports/total.txt`. Evidence added a blob, a chunk, and a manifest for it.

The lockfile, `.evidence/evidence.lock`, ties the working copy to these objects:

```json
{
  "version": 1,
  "evidence": {
    "scores": {
      "plain": {
        "object": "sha256:9b883cf0b5a6571f78717ee27b9277ef8104abdb3482c77ab62eb8b416a53f1e",
        "definition": "sha256:32e27f54f2b9afe9044bf47e2f638e6377cdc073f1d8b57639366a83593dec5e"
      }
    },
    "total": {
      "plain": {
        "object": "sha256:07270c4c608d1dda0936e21b840b345bdd5c35052a9591580e45160d9783c20b",
        "definition": "sha256:fad41e835a25cb05965449d793f02dddbe5b68d961fa3fc9e7dfadf5dd666f69"
      }
    }
  }
}
```

For each evidence ID, `plain.object` is the manifest of the accepted snapshot and
`plain.definition` is the hash of the evidence file it was accepted with. A Git checkout
needs nothing else to restore both subjects. Other kinds of entries appear below.

## Directories

A subject can be a directory. Ana adds `data/rounds/`, with one subdirectory per year:

```text
data/rounds/
└── 2026/
    ├── r1.csv
    └── r2.csv
```

Pinning it adds two trees to the local store, one per directory:

```console
$ evidence update --pin rounds
Pinned rounds  0 claim(s)
$ cat .evidence/objects/tree/e8/2d75db686122e7ee390bf4d1416976d6d648721d8550d44490124db0a4796a
cas-fs-tree 1
tree 6a59479fa6ea493069f3b3589745572e32dbfccbfe07529e8147ee17c00a7078 2026
$ cat .evidence/objects/tree/6a/59479fa6ea493069f3b3589745572e32dbfccbfe07529e8147ee17c00a7078
cas-fs-tree 1
file bac5511cd49c6e81f76af6c1cca5a2e0abf6a44afb9d85d4320876a9fc7a338d r1.csv
file a30c8f74a4b267deece896cdc901be4702850c56a78e61c1b95bdb2462dff3e0 r2.csv
```

```mermaid
flowchart TB
  root["tree e82d75db… (data/rounds)"] -- "2026" --> y["tree 6a59479f…"]
  y -- "r1.csv" --> f1["blob bac5511c…"]
  y -- "r2.csv" --> f2["blob a30c8f74…"]
```

*Figure: A directory snapshot is a tree of trees and blobs.*

A tree consists of a header and one sorted line per entry giving its kind, ID, and
name. The kinds are `file`, `exec`, `link`, and `tree`. An executable and a regular
file can share the same blob ID, but the different entry kind changes the tree ID.
A symbolic link is represented by the blob of its target text. Timestamps and other
permission bits are outside the identity. A tree's ID is the SHA-256 of this text,
and the root tree's ID is the subject's snapshot ID.

In the lockfile, a directory entry marks itself with `"directory": true`:

```json
"rounds": {
  "plain": {
    "object": "sha256:febe44294949cdbf966dc51ddf40ae3506d734f306d32e755f2a07dd472fe8b4",
    "definition": "sha256:5f8a21026a835c1a2c80ca76449f3721a8c0488c6b7a352243aac5343989433e",
    "directory": true
  }
}
```

## Large Files

Shared chunks are at most 4 MiB. Ana pins `data/raw.bin`, a 9 MiB file, and the shared
store gets three chunks:

```console
$ evidence update --pin raw
Pinned raw  0 claim(s)
```

```text
4194304 .evidence/objects/plain/v1/chunk/ce/2e0e9cf0971e462778f890ea1bdafcb937431407ac3c8e05855ab32d073640
4194304 .evidence/objects/plain/v1/chunk/e7/63dd91495b6ce6abc4d6955bb593234b104cd23c4583aa6544c21bab4e5c88
1048576 .evidence/objects/plain/v1/chunk/6e/1c5c3f4910f950a7d1b3f72043e6d782f6da4b3c2e8b3d106411f013e68e2d
```

That's two full 4 MiB chunks plus the remaining 1 MiB, each named by the hash of its bytes
and listed in order in the manifest. In the local store, the file remains a single blob
named by the hash of the whole file, so chunking doesn't change the snapshot ID.

Chunking keeps every file committed to Git under 4 MiB and lets transfers skip chunks the
receiver already has.

## Encrypted Material

Now Ana adds private data: `notes/salaries.md` (a written subject with no `[storage]`
table), `reports/bands.txt` (computed from it by a production), and `reports/budget.md`
(whose claim cites it). All three are encrypted, as [Snapshot Encryption](encryption.md)
explains, and their bytes land in different places:

```console
$ find .evidence/objects/sealed .evidence/objects/replay .evidence/objects/pins .evidence/private/lookup -type f
.evidence/objects/sealed/blob/a5/b6c007581eda160889d616d04795a28b0f5cf337d1173191e9069587bc6d68
.evidence/objects/sealed/blob/6d/b58b934c9eff82e4e2c10547d594d275fe80452019a2ab7c6583a717182786
.evidence/objects/sealed/blob/b9/97e3ada07db56edecd28228bc896ea5126def25ec46e8764b5e534fcffc6d7
.evidence/objects/replay/v1/chunk/73/797d2e51e63b49235cee6fe6c5777c473a61d53c4342a7adf348f402db3359
.evidence/objects/replay/v1/chunk/e8/12884ec12fd6decf35cc32794e126d3ef9d982d005d5c164f1fd2e3b94e889
.evidence/objects/replay/v1/manifest/6c/0931ff3f7fdf2f19deeaef258dbef326babfc18d85cad5d7280c997db569e5
.evidence/objects/replay/v1/manifest/d5/dcfcd8a9291201cb2a9ec00c323bbb2776b754f69b4309a1c9167d2f56a579
.evidence/objects/pins/v1/chunk/ce/5a541ada827cb6682bc8aa8fa876aa1db7cbcb85613425ec7605b4ab141b71
.evidence/objects/pins/v1/manifest/86/74a2446430639ab603fd64773f4aedc85552043345efe1a66519aa2c2f24ca
.evidence/private/lookup/9c857a27302551f5ce52284eec7e33fc7bbe18153d34b0547d4c4eb22312b7cb/blob/3c/cebe7843d82406dd6018fe5f2f7e69240aa052fa8ce64aef9fe78a31ef09e9
.evidence/private/lookup/9c857a27302551f5ce52284eec7e33fc7bbe18153d34b0547d4c4eb22312b7cb/blob/43/55a46b19d348dc2f57c046f8ef63d4538ebb936000f3c9ee954a27460dd865
.evidence/private/lookup/9c857a27302551f5ce52284eec7e33fc7bbe18153d34b0547d4c4eb22312b7cb/blob/38/4d095387020a3e17d0d4c24f209671a478f6ebdbaf713005b53c6194205921
```

- `objects/sealed/` is the encrypted half of the local store: one sealed blob per
  encrypted snapshot, named by the hash of its *ciphertext* so the filename reveals
  nothing about the content.
- `private/lookup/` maps each snapshot ID to its sealed object. Like everything under
  `private/`, it is never committed to Git or sent to peers.
- `objects/replay/v1/` holds a [replay](replay.md) object for `bands` and another for
  `budget`.
- `objects/pins/v1/` holds `budget`'s encrypted pin state, since its claim cites private
  content.

The lockfile now includes `replay` and `pins` entries:

```json
"bands": {
  "replay": {
    "version": 1,
    "object": "sha256:6c0931ff3f7fdf2f19deeaef258dbef326babfc18d85cad5d7280c997db569e5",
    "inputs": [
      "salaries"
    ]
  }
},
"budget": {
  "replay": {
    "version": 1,
    "object": "sha256:d5dcfcd8a9291201cb2a9ec00c323bbb2776b754f69b4309a1c9167d2f56a579",
    "inputs": [
      "salaries"
    ]
  },
  "pins": {
    "storage": "encrypted",
    "key": "sha256:d57f288ee7f0043576b4c7aed68a5491759001f41f9ba1479e602e95ff4b88d4",
    "object": "sha256:8674a2446430639ab603fd64773f4aedc85552043345efe1a66519aa2c2f24ca"
  }
}
```

`salaries` has no lockfile entry at all, because there's nothing a fresh checkout could
restore it from.

## Verification and Cleanup

Every object is verified against its filename when read, whether it came from local disk,
Git, or a peer. A truncated download or flipped bit always produces an error—corrupted
content is never accepted silently.

Old snapshots remain in the local store so `diff`, `revert`, and `resolve` can use them.
`evidence gc` verifies the store and removes objects that are no longer referenced; see
the [`evidence gc` reference](../../reference/evidence-gc.md).
