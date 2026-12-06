# Storage Policy

A policy specifies where an accepted snapshot can be stored and who can recover its bytes.
In v1 evidence files, that policy is declared with the top-level `visibility` field:
`"public"`, `"confidential"`, or `"local"`.

## The Rule: Content Must Not Leak

The default in an encrypted project (`store.encryption = true`, the default) is encrypted
confidential storage. A public snapshot requires an explicit publication decision. All
dependencies—both automated command inputs and manual citations—participate in
confidentiality propagation checks.

## Declaring Knowledge Shareable

Set `visibility = "public"` on a definition that may be shared as plaintext. A receiving
participant can restore the accepted plaintext from the shared manifests.

```toml
"$schema" = "https://evidence-cli.github.io/schemas/v1/evid.schema.json"
id = "scores"
visibility = "public"
```

## When Private Data Flows Downstream

Confidentiality propagates along the dependency graph. If any cited or consumed dependency
is confidential or has unknown storage, requesting `visibility = "public"` on the derived
subject fails before adoption, and the project retains its existing adoption.

## Keeping Derived Knowledge Private

Set `visibility = "confidential"` or omit `visibility` (using the encrypted project
default). Each confidential snapshot is encrypted once under a fresh random data encryption
key (DEK), and that DEK is dual-wrapped for both:

- **Project-key holders**, who can unwrap the DEK directly with the project key.
- **Dependency-possession holders**, who possess the exact confidential dependency
  snapshots used to derive the result.

## What Local-Only Means in Practice

Set `visibility = "local"` to keep encrypted content strictly on its originating worktree.
Content bytes are never transferred to other peers; other participants receive the record
and its `local-only` reason for unavailable content.

## Choosing a Policy

- Use `visibility = "public"` for knowledge whose entire dependency chain is public and
  safe to share in plaintext.
- Use `visibility = "confidential"` (or omit `visibility`) for confidential knowledge that
  should remain encrypted while still being recoverable by peers with the project key or
  exact confidential dependencies.
- Use `visibility = "local"` for sensitive drafts or worktree-bound files whose content
  must never leave the originating worktree.
