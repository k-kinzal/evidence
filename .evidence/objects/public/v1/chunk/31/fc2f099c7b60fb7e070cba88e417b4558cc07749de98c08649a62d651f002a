# Summary

You can now shape Evidence to your projects. Configuration comes in layers: global for
you, project for everyone working on it, local for one working copy, and environment
variables on top of all three. `evidence config list --show-origin` tells you which layer
a value comes from. Put shared behavior, such as ignored directories and coverage
thresholds, in the project layer, and machine-specific settings, such as peers, in the
local layer.

In an encrypted project, the default grant lets participants with the project key recover
a confidential snapshot. Set `[storage] encryption = false` on a pair to publish it as
plaintext. Every dependency must be public. An explicit `local_only` grant keeps the
content in its originating worktree.

Extensions are programs named `evidence-<name>` on your `PATH`. They read the project
through `evidence --json`, return their exit status through `evidence`, and can add their
own shell completion. Everything in [Evidence Tools](../tools/index.md) is built this way,
and anything you build fits in just as well.

The remaining chapters of the book look at Evidence alongside other systems and from the
inside. [Evidence and Git](../git/index.md) covers keeping a project in a Git repository,
and [Evidence Internals](../internals/index.md) explains the ledger, objects, and records
that everything in this book rests on.
