# Summary

You can now shape Evidence to your projects. Configuration comes in layers: global for
you, project for everyone working on it, local for one working copy, and environment
variables on top of all three. `evidence config list --show-origin` tells you which layer
a value comes from. Put shared behavior, such as ignored directories and coverage
thresholds, in the project layer, and machine-specific settings, such as peers, in the
local layer.

The storage policy decides what can leave your project. Knowledge with no dependencies is
encrypted and stays local by default. Derived knowledge inherits the storage policy of its
dependencies, and `[storage] encryption` in an evidence file lets you mark original data
shareable or keep a result private when its command reads undeclared data.

Extensions are programs named `evidence-<name>` on your `PATH`. They read the project
through `evidence --json`, return their exit status through `evidence`, and can add their
own shell completion. Everything in [Evidence Tools](../tools/index.md) is built this way,
and anything you build fits in just as well.

The remaining chapters of the book look at Evidence alongside other systems and from the
inside. [Evidence and Git](../git/index.md) covers keeping a project in a Git repository,
and [Evidence Internals](../internals/index.md) explains the ledger, objects, and records
that everything in this book rests on.
