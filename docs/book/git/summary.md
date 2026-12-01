# Summary

You can now keep an Evidence project in Git. The first time Evidence writes to a project,
it creates `.evidence/.gitignore` and `.evidence/.gitattributes`, keeping local state, the
local object store, and the project key out of Git while making sure shared objects are
stored byte for byte. Commit your evidence files, the selected Ledger heads, the shared object stores,
and the version records. A fresh checkout then restores every shareable subject
with `evidence update`, while encrypted subjects remain only with the people who hold
them—unless you commit the working files yourself.

The last chapter, [Evidence Internals](../internals/index.md), looks underneath all of
this at the ledger: how records, objects, and the journal work, and how encryption follows
the dependency graph.
