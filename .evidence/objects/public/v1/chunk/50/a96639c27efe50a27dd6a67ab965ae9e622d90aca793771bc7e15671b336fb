# Obtaining and checking an adopted version

A version identifies a file or directory by its kind and SHA-256 digest. An authorized
recipient can check a materialized result against that identity. A citation describes the
grounds for knowledge. It does not confer access, prove a statement true, or identify the
runtime that produced a result.

## What a Record Offers

An adoption identifies the chosen definition and the available representation of its result. A recipient can inspect its dependencies before choosing whether to fetch or execute it.

## Reconstruction

A command that acquires data from outside the project declares `[commands.<name>.reproduce]`.
Its number of inputs has no bearing on this choice. The reproduction section can declare
`locate` values observed after each successful run and an optional `run` command that reacquires
a recorded version using `{locate.KEY}` placeholders. Each recipient must obtain the external
source independently. A missing `reproduce.run` command or unavailable credentials can leave the
subject local. Receiving a locator is not evidence of having recovered the corresponding bytes.

## How a Recipient Obtains Content

For subjects without `[commands.<name>.reproduce]`, the following decisions apply to each
adoption based on `visibility` and dependency confidentiality.

| Distribution | Author's policy | Recipient action |
|---|---|---|
| Public | `visibility = "public"` (or a public project with `visibility` omitted), with all dependencies public | Fetch the plaintext manifest and its parts and check the typed snapshot |
| Confidential (DEK dual-wrap) | `visibility = "confidential"` or inherited confidentiality | Unwrap the data encryption key (DEK) with the matching project key, or derive the dependency-possession key from the exact dependency snapshots, decrypt the replay body, and check the recovered snapshot |
| Local only | `visibility = "local"`, or no usable portable representation | Preserve the record and its reason for unavailable content; never transfer content bytes |

## Replay

Replay restores the accepted bytes from a shared encrypted payload. Each confidential snapshot
(other than `visibility = "local"` and commands declaring `[commands.<name>.reproduce]`) is
encrypted once under a fresh random DEK. That DEK is wrapped in up to two independent ways:

- **Project-key wrap (`project_key_wrap`)**: wrapped under a scoped key derived from the project
  key, available whenever the author holds the project key. It does not require any dependencies,
  so it also works for private hand-written roots and for subjects whose inputs are guessable
  (such as booleans, short notes, or small enumerations).
- **Dependency-possession wrap (`inputs_wrap`)**: when the subject has between 1 and 256
  dependencies, at least one of which is confidential, and neither reads its own previous
  `{subject}` nor holds a fixed self-citation, the same DEK is also wrapped under a key derived
  with a fresh random salt from the exact streams of all dependency snapshots.

When opening a replay payload, a recipient tries the project-key wrap first if a project key is
present, and otherwise derives the dependency-possession key from the exact local dependency
snapshots. Every declared dependency version must match before the dependency-possession wrap
can open the payload. Because an input-possession wrap inherently lets a recipient test whether a
candidate input set opens the payload, its key derivation cannot hide a low-entropy input domain.

## Reproduction and Confidentiality

Subject protection and definition protection apply separately. A confidential definition
places its text, selectors, notes, and acquisition metadata in an authenticated envelope.
The public header identifies the Ledger evidence ID, definition path, branch, parents,
dependency IDs, and the shared objects required for transfer. File and directory names are
visible to peers and relays. Use non-sensitive relative paths when recording confidential
subjects. Project-key provisioning happens outside synchronization. A relay can retain sealed
records without reading their payloads.

## What It Is to Reproduce a Version

* **Snapshot restoration** materializes accepted bytes from plain or authenticated storage.
  A successful check covers the content and kind. A restored run record describes the
  producer's observation.
* **Source reacquisition** invokes `[commands.<name>.reproduce].run` using the accepted
  `locate` values (`{locate.KEY}`). The output must match the saved acquisition proof before
  adoption. Changing source data, unavailable credentials, and transient failures leave the
  prior adoption intact.
* **Independent execution** uses the recorded generation method for the adopted version.
  Editing the working definition can make the subject stale while the recorded version
  remains reproducible. The check runs that recorded command (`[commands.<name>].run`, or
  `reproduce.run` with recorded locators) against the recorded input snapshots in an isolated
  scratch workspace and compares the resulting content identity against the adopted snapshot.
  `evidence reproduce` performs this check without mutating the project and reports each piece of knowledge as
  `reproduced` (matching content identity), `mismatch` (different content identity), or
  `non_reproducible` (for editable subjects, unrecorded snapshots, commands declaring
  `reproduce` without `reproduce.run`, missing inputs, or failed execution). A successful
  restore or a command run with different inputs provides no independent comparison. Executables,
  environment, and remote services outside the declared input contract are unpinned runtime
  dependencies.

Selection and materialization use the same frozen snapshot for the lifetime of an inspection
or run. For a directory this includes every entry and its kind. Equal digests in the blob
and tree namespaces designate different subjects.

The `observation` field of knowledge status reports the last local observation. Its values are
`restored_plain`, `restored_project_key`, `restored_from_inputs`, `reacquired`, `executed`,
`rerun_matched`, and `rerun_differed`. An absent field means this participant has no observation.
Portable replay state omits it so receiving another participant's result cannot create a local
execution comparison.

## Selecting the execution to reproduce

Follow the [observation of the adopted version](updating.md#definition-revisions-and-execution-observations).
Check the command, available run IDs, typed result and storage against that version. Resolve
the recorded definition digest and path, including across branches. Neither the current
declaration nor the first run in parent order can establish which method produced the bytes.
A restored public observation can omit the participant's private run ID.

Use the recorded input names, IDs, basenames and complete versions. Check fixed revisions
and selection digests against those versions. Recover an earlier public input or previous
subject from retained chunks in scratch storage when available. A path subsequently
bound to another ID cannot change the ID passed to the command. Use the selected run's
locators for reacquisition. The absence of a necessary observation or version makes the
check `non_reproducible`.

Older observations can lack the execution manifest fields. Require corroborating historical
execution data and an agreeing method fingerprint. Ambiguous methods are unavailable.
For an older input without a basename, use the subject name of its recorded Ledger ID
when still known and `input` otherwise. Private run IDs, previous locators, undeclared
files and the execution environment need not travel with a public observation.
A comparison exercises only the context that can be rebuilt.

## Waiting for Content

A partial replica can hold an adoption before its objects arrive. An update retries restoration when the required objects, project key, or exact input versions become available. A failed restoration leaves the working subject and accepted version intact.

## Knowledge That Cannot Be Reproduced

A hand-written subject has no command to execute. An acquisition without `reproduce.run`
has no way to reacquire the adopted version. A local subject (`visibility = "local"`)
offers no content to a recipient. Its originating participant can still check an ordinary
command using the retained local execution and its inputs. The record preserves the subject's
existence and structure, so a recipient can distinguish these cases from a pending transfer.

## A Worked Example

A report cites a confidential source file and publishes a dual-wrapped replay payload. A
colleague with the project key unwraps the DEK via `project_key_wrap`, restores the report bytes,
and verifies the accepted digest. Another collaborator who does not hold the project key but
independently holds the exact confidential source snapshot unwraps the same DEK via
`inputs_wrap` and restores the report bytes. To verify independent execution of a generated
subject, either participant runs `evidence reproduce` against the recorded input snapshots and
compares the produced content identity with the adopted snapshot.

## What Is Guaranteed

A successful identity check binds the recovered bytes and kind to an adoption. The participant records separate observations for restoration, reacquisition, and re-execution.
