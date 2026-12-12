# Snapshot Encryption

Some knowledge isn't meant to leave the people who hold it—salaries, interview notes, or
customer data. Evidence lets that knowledge live alongside public knowledge in the same
project, cite it, and compute from it while keeping its content protected from unauthorized
readers. It achieves this by choosing plaintext or encrypted storage for every new snapshot
and propagating confidentiality along the dependency graph.

## The Model: Confidentiality Flows Downstream

A subject can be published as plaintext only when all of its dependencies are known and
public. An encrypted project (`store.encryption = true`, the default) defaults to
confidential storage. Each confidential snapshot (unless `visibility = "local"` or managed
via `[commands.<name>.reproduce]`) is encrypted once under a fresh random data encryption
key (DEK), dual-wrapped for both project-key holders and holders of the exact confidential
dependency snapshots.

## How the Storage Is Chosen

| Knowledge `visibility` | Result in an encrypted project |
| --- | --- |
| Omitted or `"confidential"` | The snapshot is encrypted under a dual-wrapped DEK (project key + dependency-possession key). |
| `"local"` | The snapshot is encrypted locally and never transferred to other peers (`local-only`). |
| `"public"`, with all dependencies public | The version is stored and shared as plaintext. |
| `"public"`, with a confidential or unresolved dependency | Adoption fails with a storage conflict. |

## The Running Project

Suppose `scores` declares `visibility = "public"` and `total` computes a sum from `scores`.
To publish the sum as plaintext as well, set `visibility = "public"` on `total`. Its
Ledger record will then name a public snapshot. Leaving `visibility` omitted (or setting
`visibility = "confidential"`) keeps the result encrypted.

## Asking for Plaintext

`visibility = "public"` is a request, not an override. Suppose someone decides that the
count of salary bands is harmless and sets `visibility = "public"` on `bands`. The next
update refuses:

```console
$ evidence update
failed    bands/count    the command definition changed since the last run; input `salaries` changed (sha256:384d09538702 -> sha256:cc8d46417c0f)
          `bands` requests public snapshots (visibility = "public"), but `salaries` is encrypted
```

The update refuses to publish content derived from a confidential input. To share `bands`
publicly, you have to share its input first—a decision that belongs on `salaries`, not
`bands`.

## Asking for Encryption

`visibility = "confidential"` encrypts a subject even when everything it depends on is
public. You need this when a command reads more than it declares. Evidence follows
declared `evidence.from` inputs and citations, but a command can read any file or call any
service. If it reads private data that isn't a declared input, Evidence can't know.
Declare everything a command reads in `from`, and set `visibility = "confidential"` (or
`visibility = "local"`) when it also reads private data from outside the project.

## Turning Encryption Off for a Project

To store new snapshots as plaintext throughout a project, set this in
`.evidence/config.toml` or a local configuration layer:

```toml
[store]
encryption = false
```

Use this setting for a project whose content can be public. Eligible snapshots are stored
unencrypted and published in `.evidence/objects/public/v1/` for Git checkouts and peers.
A definition that requests `visibility = "confidential"` or depends on confidential or
unresolved content cannot adopt a new version with this setting.

## Where Encrypted Snapshots Live

The worktree's key and private state are under `.evidence/private/`. Local sealed objects
live under `.evidence/objects/sealed/`. Shared confidential manifests and parts live under
`.evidence/objects/confidential/v1/`. A reader with either the project key or the exact
confidential dependency snapshots unwraps the DEK and authenticates the payload before
materializing its typed snapshot.

## What Stays Public

A peer can see evidence IDs, branch lines, parents, dependency edges, and the
project-relative definition path. Choose filenames with that visibility in mind. A
confidential definition's selectors, notes, command, and acquisition details are encrypted
in its envelope. Publishing the working `.evid` file separately, for example through Git,
also publishes its contents.
