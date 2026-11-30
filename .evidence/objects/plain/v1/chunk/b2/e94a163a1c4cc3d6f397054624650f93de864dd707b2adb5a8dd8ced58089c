# Summary

You now know how Evidence keeps its records. The ledger is a set of immutable records,
each identified by the SHA-256 of its bytes and linked to its parents, with a separate
history per evidence ID. Objects hold snapshot bytes in a content-addressed store, and
shared objects are chunked for Git and peers. The journal makes multi-file adoptions
atomic. Encryption is determined per snapshot from the dependency graph, so derived
knowledge never leaks what its sources keep private, and replay lets anyone holding the
exact inputs reopen an encrypted version without the project key.

Those are the guarantees the rest of the book relies on: transfers only add, tampering is
detected, the receiver decides what to adopt, and structure is public while content can
stay confidential. For the exact syntax of every command and file, turn to the
[Reference](../../reference/setup.md).
