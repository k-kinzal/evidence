# The Journal

A single adoption may change a subject, its definition, a branch reference, shared objects and private SQLite rows. Evidence records that decision in a journal before publishing it.

## The Model: Stage, Commit, Apply

The writer locks the project, writes and syncs staged data, and records the intended changes. A durable commit marker authorizes publication. Readers use a shared lock so a query sees one adoption boundary.

## Interrupted After the Commit

Recovery finishes a committed operation before the next write. The same file replacements and SQLite row updates can be applied again. An interrupted branch switch therefore has one final branch and one corresponding set of working files.

## Interrupted Before the Commit

An uncommitted single transaction is discarded. A larger update may need intermediate results to compute later stages. Its outer operation saves the previous targets by renaming them into undo slots and retains the previous SQLite values. Recovery rolls back those provisional stages when the outer operation did not commit.

## Guarantees and limits

Evidence stages output on behalf of the project. Commands run by a production can have external side effects of their own. A dry run inspects available records and reports proposed work without taking a write lock, generating keys or recording receipts.
