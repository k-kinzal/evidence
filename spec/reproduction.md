# Obtaining and checking an adopted version

A version identifies a file or directory by its kind and SHA-256 digest. An authorized
recipient can check a materialized result against that identity. A citation describes the
grounds for knowledge. It does not confer access, prove a statement true, or identify the
runtime that produced a result.

## What a Record Offers

An adoption identifies the chosen definition and the available representation of its result. A recipient can inspect its dependencies before choosing whether to fetch or execute it.

## Reconstruction

A production declares acquisition explicitly with `acquisition = true`. Its number of inputs
has no bearing on this choice. An acquisition can publish a reconstruction method and the
locator values observed during the run. Each recipient must obtain the source independently.
A missing reconstruction method or unavailable credentials can leave the subject local.
Receiving a locator is not evidence of having recovered the corresponding bytes.

## How a Recipient Obtains Content

For other subjects the following decisions apply to each adoption.

| Distribution | Author's policy | Recipient action |
|---|---|---|
| Public | Explicit plaintext on the pair or a public project, with all dependencies eligible for publication | Fetch the manifest and its parts and check the typed snapshot |
| Project key | Default for confidential content | Authenticate the encrypted body with the matching project key and check the recovered snapshot |
| Input possession | Explicit `[storage] grant = "high_entropy_inputs"` | Obtain the precise input versions required by the grant and authenticate the replay body |
| Local only | Explicit `[storage] grant = "local_only"`, or no usable portable representation | Preserve the record and its reason for unavailable content |

## Replay

Replay restores the accepted bytes from a shared payload. For an input-possession grant, every declared input version must be available before the recipient can open it.

Use the project key for guessable inputs such as booleans, short notes and small enumerations.
An input-possession grant deliberately lets a recipient test whether a proposed input set opens
the payload. Its cost function cannot make a small input domain secret. The project-key mode
does not require a dependency, so it also works for a private hand-written root.

## Reproduction and Confidentiality

Subject protection and definition protection apply separately. A confidential definition
places its text, selectors, notes and acquisition metadata in an authenticated envelope.
The public header identifies the evidence ID, definition path, branch, parents, dependency
IDs and the shared objects required for transfer. File and directory names are visible to peers and relays. Use non-sensitive relative paths when recording confidential subjects.
Project-key provisioning happens outside synchronization. A relay can retain sealed records
without reading their payloads.

## What It Is to Reproduce a Version

* **Snapshot restoration** materializes accepted bytes from plain or authenticated storage.
  A successful check covers the content and kind. A restored run record describes the
  producer's observation.
* **Source reacquisition** invokes the declared reconstruction command using the accepted
  locator. The output must match the saved verification value before adoption. Changing
  source data, unavailable credentials and transient failures leave the prior adoption intact.
* **Independent execution** runs the identified production against the identified inputs and
  compares its typed output with a previous observation. Record the actual comparison and
  its result. A successful restore or a production run with different inputs provides no
  independent comparison. Executables, environment and remote services outside the declared
  input contract are unpinned runtime dependencies.

Selection and materialization use the same frozen snapshot for the lifetime of an inspection
or run. For a directory this includes every entry and its kind. Equal digests in the blob
and tree namespaces designate different subjects.

The `observation` field of pair status reports the last local observation. Its values are
`restored_plain`, `restored_project_key`, `restored_from_inputs`, `reacquired`, `executed`,
`rerun_matched` and `rerun_differed`. An absent field means this participant has no observation.
Portable replay state omits it so receiving another participant's result cannot create a local
execution comparison.


## Waiting for Content

A partial replica can hold an adoption before its objects arrive. An update retries restoration when the required objects, key or exact input versions become available. A failed restoration leaves the working subject and accepted version intact.

## Knowledge That Cannot Be Reproduced

An acquisition without a reconstruction command or an explicitly local subject can have a known version without a transferable representation. The record gives the reason, so a recipient can distinguish this case from an object that has yet to arrive.

## A Worked Example

A report cites a private source file and publishes a project-key replay. A colleague with the project key restores the report bytes and verifies the accepted digest. To compare independent executions, the colleague must also obtain the declared source version, run the identified method and compare its result.

## What Is Guaranteed

A successful identity check binds the recovered bytes and kind to an adoption. The participant records separate observations for restoration, reacquisition and re-execution.
