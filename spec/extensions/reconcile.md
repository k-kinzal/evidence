# Reconciliation

`evidence-reconcile` updates several working trees in the background. It is an Extension because
it only decides when an ordinary update runs. What an update does is defined in
[Updating](../updating.md).

## Registered Working Trees

One `reconciled` process per local state directory schedules updates for explicitly registered
working trees. The registry identifies a working tree by its canonical root. The daemon runs
the first pass at startup or registration, then waits the polling interval after each
completion. An operator can queue an earlier pass. Each working tree has at most one active
pass, and other working trees can proceed while a pass runs or fails. The control CLI can
change the registry while the daemon is stopped. Unregistering a working tree prevents future
passes and allows a pass already started to finish.

## Decisions and Records

A pass asks Core to perform an ordinary [update](../updating.md). It uses the working tree's
current branch and command definitions. Each external acquisition is a command whose `run`
fetches data and whose `[commands.<name>.reproduce]` records version locators. Set
`[commands.<name>.refresh].interval` when the source needs polling. The daemon's polling
interval determines when Core next has a chance to check whether that command is due.
Derived commands declare their `from` inputs the same way. Core schedules them in dependency order, checks results against declared schemas and
verification commands, and records adoptions atomically. Written knowledge uses manual evidence
entries. When they go stale, the controller reports the claims that need review. They are
resolved by revising the subject or pinning the reviewed citations through Core. Core also reports
working subject schema violations as findings for the relevant evidence ID. They require attention
even if no command is due. A command whose candidate fails its schema contributes a failed run
and retains its prior adopted version.

The command definition and its run record describe the generation method and the exact
input snapshots. Core links an adopted version to its predecessor and handles confidentiality
and [reproduction](../reproduction.md) as it does for a foreground update. The reconciliation
registry is operational state. Its pass summaries are local, replaceable, and independent of
the version records. A pass reporting `current` describes Core's freshness findings at that
point in time. The basis for assessing a claim remains its citations and any evaluation report.

## Local Control

Registration authorizes unattended execution of the working tree's command, verification,
and reproduction lifecycles as the daemon user. The default uses locally held records. A
registration with `--sync` also allows Core to fetch and adopt updates from its configured
peers, whose definitions can then run. The state directory is local to the controlling user.
Core's project lock arbitrates between a pass and foreground mutations. The next scheduled
pass can retry a busy project and recover interrupted adoptions through the journal.
