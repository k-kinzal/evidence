# Objects

An accepted snapshot identifies its kind and the digest of its content. A working copy stores the objects it has materialized locally. Git and peer transfer both read the same shared representation.

## Local objects and shared manifests

The local store has `blob`, `tree` and `sealed` directories. Shared data lives under `.evidence/objects/{public,confidential}/v1/`. A manifest names the chunks needed to read a file. A shared directory also references the manifests for its entries.

## The First Snapshot

On a successful pin of a public editable subject, Evidence stores the exact bytes, publishes its manifest, and records an adoption. The branch head points to that revision. The definition, manifest and head can travel together in Git.

## Production observations and adoptions

An execution observation records the definition, method, inputs and result seen by a production. Its adopting revision selects that observation. A later edit can retain the old observation in history while the current definition needs a new run. Worktree state and history are stored in the private SQLite database.

## Directories

Directory entries identify their names, kinds and digests. The kind is carried into restoration and garbage collection. A blob containing the encoding of a tree can coexist with that tree. Restoring a directory follows its tree references recursively.

## Large Files

Shared manifests describe ordered chunks and the digest of the reconstructed file. A participant can transfer missing parts separately. A materialization checks the assembled bytes before replacing the local subject.

## Encrypted Material

Confidential snapshots (unless `visibility = "local"` or managed via
`[commands.<name>.reproduce]`) are encrypted once under a fresh random DEK, dual-wrapped
for both project-key holders and holders of the exact confidential dependency snapshots.
`visibility = "local"` retains the subject on its originating worktree. Public headers
identify the path, evidence ID and graph edges. Confidential definition text and
acquisition details are sealed.

## Verification and Cleanup

`evidence gc` checks record identities, branch seeds, recovery objects, shared parts and the local store. It collects unreferenced local snapshots after successful verification. Selected revisions on other branches and their local-only typed snapshots participate in retention.
