# Evidence in a Git Repository

Git can carry the complete evidence graph to another working copy. Each branch has one accepted revision per evidence ID. Git and peer synchronization use the same records and snapshot manifests.

## Files in `.evidence/`

| Path | Role |
| --- | --- |
| `distributed/heads/` | One selected record per branch line and evidence ID |
| `distributed/records/` | Immutable revisions, including definitions, adoption decisions and links to execution observations |
| `distributed/branches/` | Immutable creation manifests with the starting versions of a branch |
| `objects/{plain,replay,pins}/v1/` | Manifests and parts used to recover shared content and observations |
| `private/`, `distributed/local/` | Participant key, worktree state, local history, receipts and indexes |

## What Evidence Writes for Git

On the first write Evidence installs ignore rules for private state, local objects and temporary files. Attributes preserve the exact bytes of published objects and records. Git may delta-compress plaintext parts. A shared manifest remains usable if the subject is subsequently removed from the Git working tree.

## What to Commit

Commit the evidence definitions you intend to publish, the branch heads, the records and manifests they reference, and the shared object directories. Include the project configuration and generated Git rules. A definition checked into Git can be read by everyone with access to that Git repository, including when its separately published Ledger payload is sealed.

## Subjects: Commit, Restore, or Keep Out

Projects commonly track public source files alongside their definitions. Keeping the accepted snapshot lets an offline participant restore those bytes after a rename or deletion. For a private subject, keep its working file out of Git. Its storage grant determines who can recover the shared version.

## Restoring a Fresh Checkout

Run `evidence update --offline` from the checkout. Evidence reads the selected revision, checks the manifest and its parts, and restores available subjects. A private grant requires the project key or the exact inputs named by an explicit input-possession grant. A participant can keep a record whose content it cannot open.

## Git and Peers Together

Both transfers address the same record by the SHA-256 of its canonical bytes. An upstream can have additional revisions. Fetching them preserves the local adoption decision until update integrates them. An explicit acquisition carries a reconstruction contract and each receiving participant obtains the source itself.
