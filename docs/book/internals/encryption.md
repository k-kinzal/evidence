# Snapshot Encryption

Some knowledge isn't meant to leave the people who hold it—salaries, interview notes, or
customer data. Evidence lets that knowledge live alongside public knowledge in the same
project, cite it, and compute from it while keeping its content out of Git and away from
peers. It achieves this by choosing plaintext or encrypted storage for every new snapshot
and propagating that choice along the dependency graph.

## The Model: Confidentiality Flows Downstream

A subject can be published as plaintext only when its dependencies are known and public. A confidential project defaults to encryption. The recovery grant determines which participants can open a protected version.

## How the Storage Is Chosen

| Pair setting | Result in a confidential project |
| --- | --- |
| Omitted or `encryption = true` | The snapshot is encrypted. |
| `encryption = false`, with eligible dependencies | The version may be published as plaintext. |
| `encryption = false`, with a confidential or unresolved dependency | Adoption fails with a storage conflict. |

## The Running Project

Suppose `scores` explicitly publishes plaintext and `total` computes a sum from `scores`. To publish the sum as well, set `encryption = false` on `total`. Its Ledger record will then name a public snapshot. Leaving the setting out keeps the result encrypted for its grant holders.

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

Use this setting for a project whose content can be public. Eligible snapshots are stored
unencrypted and published in `.evidence/objects/public/v1/` for Git checkouts and peers.
A definition that requires encryption or depends on confidential or unresolved content
cannot adopt a new version with this setting.

## Where Encrypted Snapshots Live

The worktree's key and private state are under `.evidence/private/`. Local sealed objects live under `.evidence/objects/sealed/`. Shared recovery manifests and parts live under `.evidence/objects/confidential/v1/`. A key holder authenticates the body before materializing its typed snapshot.

## What Stays Public

A peer can see evidence IDs, branch lines, parents, dependency edges and the project-relative definition path. Choose filenames with that visibility in mind. A confidential definition's selectors, notes, command and acquisition details are encrypted in its envelope. Publishing the working definition separately, for example through Git, also publishes its contents.
