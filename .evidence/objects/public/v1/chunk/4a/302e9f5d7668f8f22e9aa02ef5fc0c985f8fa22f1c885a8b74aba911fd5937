# Writing Extensions

The `evidence` command has a deliberately small set of built-in commands: the ones that
record, compare, branch, and share knowledge. Everything else lives outside it as
*extensions*. `evidence assess` and `evidence wiki` from
[Evidence Tools](../tools/index.md) are extensions, and so are `evidence daemon` and
`evidence completions`. You can write a CLI extension in any language. To add a typed extension
to a Rust application, implement Core's `Extension` trait and register it with
`evidence-client`. See the README in `crates/evidence-client/` for an example.

## How Extensions Are Found

The mechanism is the same one Git uses for `git-foo` subcommands. When the first word
after `evidence` isn't a built-in command, `evidence` looks for an executable named
`evidence-<word>` on your `PATH`, runs it, and forwards every remaining argument.

```mermaid
flowchart LR
    cmd["evidence hello a b"] --> q{"hello a built-in?"}
    q -->|yes| builtin["run the built-in"]
    q -->|no| path["find evidence-hello on PATH"]
    path -->|found| run["run evidence-hello a b<br/>its exit status is evidence's"]
    path -->|not found| err["error, exit status 2"]
```

*Figure: How `evidence` dispatches a command to an extension.*

Built-in commands always take precedence: a program called `evidence-status` on your
`PATH` is never invoked by `evidence status`. An extension's exit status becomes
`evidence`'s own exit status, so scripts can treat extensions just like built-ins. Calling
an extension that doesn't exist produces an error:

```console
$ evidence nosuch
error: cannot run extension `nosuch` from PATH: No such file or directory (os error 2)
```

To see what is available, `evidence --list-cmds` prints every built-in command and every
extension found on `PATH`, one per line. `evidence --list-cmds=builtins` prints only the
built-ins:

```console
$ evidence --list-cmds=builtins
branch
clone
config
diff
gc
graph
init
log
merge
push
resolve
revert
status
switch
update
```

A file counts as an extension when its name starts with `evidence-`, the rest of the name
has no whitespace, and it is executable.

## A First Extension

Any executable works, including a shell script. Save this as `evidence-hello` in a
directory on your `PATH`, and make it executable with `chmod +x evidence-hello`:

```sh
#!/bin/sh
echo "directory: $(basename "$PWD")"
echo "arguments: $*"
```

Run it from the `reports/` directory of the score project:

```console
$ evidence hello --json one two
directory: reports
arguments: --json one two
```

The extension runs in the current directory and receives the arguments that follow its
name. Options *before* the extension name belong to `evidence` itself: `-C DIR` changes
the working directory the extension runs in, while other global options such as `--json`
aren't forwarded:

```console
$ evidence --json hello three
directory: reports
arguments: three
$ evidence -C .. hello
directory: scores
arguments:
```

Put your extension's own options after its name.

## Reading the Project

An extension receives its arguments, the current working directory, and your environment.
Evidence doesn't inject extra environment variables or special input. The simplest, most
reliable way for an extension to read a project is to invoke `evidence` with `--json`.
Built-in commands locate the project from the working directory, so they automatically
operate on the same project the user targeted. Every JSON response is an object containing
`"version": 1` and a single result key, such as `status`, `log`, or `graph`.

For a more practical example, this extension lists every piece of knowledge that needs
attention—one per line—in a format that's easy to read or pipe into other tools:

```sh
#!/bin/sh
# evidence-todo: list evidence that needs attention, one line per piece of knowledge.
evidence status --json | python3 -c '
import json, sys
for entry in json.load(sys.stdin)["status"]["knowledge"]:
    print(entry["currency"], entry["id"])
'
```

In the score project with the wiki from [Wikis](../tools/wikis.md), right after Frank's
score is added:

```console
$ evidence todo
stale summary
stale season
```

Building on the JSON output instead of human-readable text keeps your extension working
even if message wording changes. The reason codes in `evidence status --json`, described
in [Checking Status](../basics/checking-status.md#status-in-scripts), exist for this exact
purpose.

Extensions written in Rust can go further and use the `evidence` library crate from the
Evidence workspace, as `evidence-assess` and `evidence-wiki` do.

## Shell Completion

The `evidence-completions` extension prints completion scripts for Bash, Zsh, and Fish.
See [`evidence completions`](../../reference/evidence-completions.md) for installing them.
Those scripts query `evidence` dynamically for completion candidates. Command names come
from `evidence --list-cmds`, so your extension's name completes as soon as it's on your
`PATH`. Options for built-in commands come from `evidence <command> --completion-helper`:

```console
$ evidence update --completion-helper
--branch
--color
--directory
--dry-run
…
```

To complete your extension's own arguments, define a shell function named
`_evidence_<name>`. The completion script calls it whenever the command being completed
isn't a built-in. What the function does depends on the shell:

- In Bash, it sets `COMPREPLY`.
- In Zsh, it adds candidates with `compadd`.
- In Fish, it prints one candidate per line.

For example, in Bash:

```sh
_evidence_hello() {
    COMPREPLY=($(compgen -W "greet wave" -- "${COMP_WORDS[COMP_CWORD]}"))
}
```

With this function defined in a shell that has loaded the Bash completion script, completing
`evidence hello gr` offers `greet`.

## Guidelines

A few conventions make an extension feel like part of Evidence:

- **Exit with 0 on success, 1 when you find a problem, and 2 on a usage or setup error.**
  Built-in commands and bundled extensions follow this convention, and CI scripts rely on
  it.
- **Offer `--json`.** Wrap the output in an object with `"version": 1` and a single result
  key, matching the built-in commands.
- **Don't write directly into `.evidence/`.** Record knowledge through `evidence update`
  and `--pin` so everything your extension produces has proper evidence.
