# Replay

A replay object holds a sealed accepted result. Restoring it verifies the recovered bytes.
A fresh execution makes a separate observation and can compare its result with that version.

## Dual-Wrap DEK Recovery

Every eligible confidential snapshot is encrypted once under a fresh random data
encryption key (DEK). That DEK is wrapped in up to two ways on the replay record:

- **Project-key wrap (`project_key_wrap`)**: allows any participant holding the project
  key to unwrap the DEK and open the snapshot, including confidential notes with no
  inputs.
- **Dependency-possession wrap (`inputs_wrap`)**: derives a wrapping key from a random
  salt and the exact bytes of the confidential dependency snapshots listed in `inputs`. A
  participant who possesses those exact dependency snapshots can unwrap the DEK and open
  the derived snapshot without needing the project key.

## When a Replay Object Is Created

An eligible adoption writes the sealed manifest and parts before advancing its Ledger
head. Setting `visibility = "local"` keeps the accepted snapshot strictly on the
originating worktree without writing a replay object. A command with
`[commands.<name>.reproduce]` records how another participant can reacquire the source
instead of shipping a replay object.

## Opening a Version

`evidence update` resolves the selected revision and attempts to unwrap the DEK—first
with the project key if available, and otherwise via the dependency-possession wrap using
the exact confidential input snapshots. Missing credentials or missing input snapshots
leave the protected content unavailable.

## The Wrong Bytes

Different input bytes cannot open the dependency-possession wrap. Failed authentication
leaves existing working files intact.

## Rebuilt Inputs

A participant may reacquire an external input itself via `[commands.<name>.reproduce]`.
When the reacquired digest matches the recorded snapshot ID, those bytes can unlock
downstream confidential snapshots via the dependency-possession wrap. Git and peers supply
the same manifests. Status distinguishes a restored result from a freshly observed
execution.
