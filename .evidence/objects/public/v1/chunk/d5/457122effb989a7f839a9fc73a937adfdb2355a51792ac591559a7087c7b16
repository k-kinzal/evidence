# evidence status

## Name

evidence-status - Show evidence that needs attention and project diagnostics

## Synopsis

```text
evidence status
```

## Description

Inspects the project and reports everything that is not current. `status` is read-only: it
acquires no lock, writes nothing, completes no interrupted adoptions, and contacts no
peers. It reads the evidence files, configuration, state recorded by earlier updates and
pins, subjects on disk, local ledger records, and the journal. To check what a peer has,
run `evidence update --dry-run`.

The report has five sections, printed in this order:

**Knowledge whose health is not `ok`.** Each piece of knowledge is printed as `HEALTH  ID  SUBJECT`,
followed by indented reasons. A reason belonging to a production starts with its name
(`tick: ...`). A claim whose health is not `matched` adds indented lines naming the claim
(`evidence CLAIM: ...`, `#CLAIM ...`) along with its reasons. Health is evaluated as of the
current time; an elapsed `interval` makes a production `due` even without changes on disk.

| Health | Meaning |
|--------|---------|
| `due` | A production's `interval` elapsed since its last run |
| `suspect` | A query of a claim selects something that was not there when the claim was pinned |
| `stale` | Something changed since it was last recorded: an input, the production definition, or a claimed or referenced range; or a claim was never pinned |
| `modified` | A produced subject differs from the adopted version; `evidence update` replaces it |
| `failed` | The last attempt of a production failed |
| `missing` | The subject does not exist |
| `broken` | Something cannot be resolved: an unknown reference, a selector that matches nothing, or an unavailable revision |

A claim is `matched` when all selectors and references resolve and match its pin, `suspect`
when only its queries select something new, `stale` when it needs a new pin, and `broken`
when something cannot be resolved. `matched` means the pinned versions still apply; it does
not certify that the statement is true.

**Diagnostics** for evidence files and configuration, formatted as
`SEVERITY[CODE] FILE[:LINE] [POINTER]: MESSAGE`, where `SEVERITY` is `error` or `warning`.
An invalid configuration file is reported here as `error[config]`, allowing `status` to
run even when other commands refuse to start.

**Distributed issues**, formatted as `CODE  ID  MESSAGE`:

| Code | Meaning |
|------|---------|
| `conflict` | The ID has unresolved concurrent versions on the current branch; see [evidence resolve](evidence-resolve.md) |
| `local-only` | The current version cannot be restored by a peer: a private editable subject without replay inputs, an acquisition without a reconstruction command, or knowledge that replays from such a subject. [evidence push](evidence-push.md) sends the record without the subject |
| `corrupt-object` | The last [evidence gc](evidence-gc.md) found an object that failed verification |

**Unreliable evidence**, formatted as `unreliable  ID#ENTRY  REASON` for an entry
[marked `unreliable`](guides/evid-format.md#unreliable-evidence-unreliable) and as
`unreliable  ID#ENTRY  rests on ID#ENTRY: REASON` for an entry that inherits the mark. When a
command reports the [lineage](guides/evid-format.md#narrowing-a-mark-through-a-command-lineage) of
its output, the affected lines follow as `(lines 2-3, 7, according to the command)`. These
entries are listed whatever their health, and leave it unchanged.

**Interrupted adoptions:** `N interrupted adoption(s) will be completed by the next
update.`

If there is nothing to report, or only unreliable evidence, `status` prints
`Everything is up to date.`

## Options

`status` takes no command-specific options or arguments; it always inspects the entire
project. `--json` selects the JSON output described under [Output](#output), and `-C DIR`
inspects the project containing `DIR`. See [Global Options](setup.md#global-options).

## Configuration

Every configuration layer is read. An invalid layer does not stop `status`; it is reported
as a `config` diagnostic and built-in defaults are used instead.

`discovery.ignore`
: Gitignore-style patterns of paths skipped when discovering evidence files. Ignored files
  are neither inspected nor reported. Defaults to `[]`.

`branch.NAME.remote`
: When set for the current branch, only versions recorded locally or received from that
  peer count as current, which determines whether an ID is reported as `conflict`. Unset
  by default.

`remote.NAME.url`
: Not read. `status` never contacts peers; it reports only on records this project has
  already received.

## Output

With `--json`, the result key is `status`:

```json
{
  "status": {
    "diagnostics": [],
    "distributed": [],
    "knowledge": [],
    "pending_adoptions": 0
  },
  "version": 1
}
```

`knowledge` lists only the knowledge whose health is not `ok`. Each entry contains `id`, `subject`,
`evid`, `origin` (`written` or `generated`), `currency` (its health), `snapshot`, `reasons`
(`code`, `currency`, `message`), and `claims`. Each claim contains `id`, `state`, `lines`,
`evidence`, `references` (`key`, `id`, `snapshot`, and the `pinned_snapshot` its pin
confirmed), `pinned_subject`, `pinned_at`, `pinned_by`, and `reasons` (`code`, `state`,
`message`). Reason codes are stable identifiers such as `never-run`, `due`,
`input-changed`, `claim-stale`, `reference-changed`, `unknown-ref`, and `run-failed`.
`diagnostics` entries contain `severity`, `code`, `file`, `line`, `pointer`, and
`message`; `distributed` entries contain `id`, `code`, and `message`. `unreliable` is present when
an entry is marked or inherits a mark. Its entries contain `id`, `entry`, `reason` (when the entry
itself is marked), and `grounds` (`id`, `entry`, and `reason` of each marked entry it rests on, and
`lines` when the lineage of a command limits the mark to them).

`commands` entries contain `name`, `reasons`, and available `succeeded_at` and
`failed_at` values. Knowledge rendered by a template carries its `derivation`. A claim can
also carry `suggestion`, `note`, and `pinned_run`. Resolved reference entries can include
`revision`. Knowledge and claim `notices` contain `code`, `message`, and optional `detail`.
Notice codes include `reference-current-diff` for a fixed revision that differs from the
current content, `reference-pending` for a pending reference, `unreliable` and `unreliable-ground`
for a marked entry and one that rests on it, and `reliability-unknown` for a revision that the
present marks do not describe. Notices leave health unchanged.

## Exit Status

`0` whenever the inspection completes, regardless of what it finds. Scripts that need to
fail on reported problems should inspect the JSON output. `2` when the command cannot run
(for example, outside a project).

## Examples

After `decisions` is regenerated from updated notes, the summary citing it becomes stale.
The `local-only` lines indicate that these subjects are private to this worktree.

```console
$ evidence status
stale    summary  summary.md
  evidence `language`: `decisions` changed since the pin
  #language `decisions` changed since the pin
local-only  notes  the private editable subject has no replay inputs
local-only  decisions  replay needs the exact locally available bytes of notes
local-only  summary  replay needs the exact locally available bytes of decisions
```

Several kinds of problems at once: a production whose interval elapsed, a claim citing a
nonexistent ID, and a produced subject edited manually.

```console
$ evidence status
due      clock  clock.txt
  tick: interval 2s elapsed since 2026-11-28T07:27:33.262339Z
broken   ghost  ghost.md
  evidence `c`: `nosuch`: unknown evidence `nosuch`; not pinned yet; run `evidence update --pin`
  #c `nosuch`: unknown evidence `nosuch`
  #c not pinned yet; run `evidence update --pin`
stale    summary  summary.md
  evidence `language`: `decisions` changed since the pin
  #language `decisions` changed since the pin
modified upper  upper.txt
  shout: subject differs from the adopted version sha256:2fe8565f0de3; `evidence update` replaces it
error[unknown-ref] ghost.md.evid: references unknown evidence `nosuch`
error[claim-broken] ghost.md.evid: evidence `c`: `nosuch`: unknown evidence `nosuch`; not pinned yet; run `evidence update --pin`
local-only  clock  the command has no `reproduce.run` command
...
```

Concurrent versions received from a peer:

```console
$ evidence status
conflict  notes  unresolved concurrent versions
```

An invalid configuration file is reported as a diagnostic rather than failing the command:

```console
$ evidence status
error[config] .evidence/config.local.toml /execution/jobs: "x" is not of type "integer"
error[config]: invalid type: found string "x", expected usize for key "default.execution.jobs" in .evidence/config.local.toml TOML file
```

## See Also

[evidence update](evidence-update.md), [evidence resolve](evidence-resolve.md),
[evidence gc](evidence-gc.md),
[Checking Status](../book/basics/checking-status.md),
[Citing Knowledge](../book/basics/citing-knowledge.md),
[Snapshot Encryption](../book/internals/encryption.md)
