# evidence completions

> An extension, installed separately with `cargo install --path crates/evidence-completions`.
> `evidence completions ARGS` runs `evidence-completions ARGS`; see [Extensions](extensions.md).

## Name

evidence-completions - Generate dynamic shell completion for Evidence

## Synopsis

```text
evidence completions (bash | zsh | fish)
```

## Description

Prints a completion script for the specified shell to standard output. The script
contains no static list of commands or options; each time you press Tab, it queries the
installed `evidence` binary through the introspection interface (see
[Introspection](setup.md#introspection)), so completions stay up to date when `evidence`
is upgraded or an extension is installed:

- The first word after `evidence` completes from `evidence --list-cmds`: all built-in
  commands and every `evidence-NAME` executable on `PATH`.
- After `evidence config`, the subcommand completes from `evidence config --list-cmds`.
- A word starting with `-` completes from `evidence COMMAND --completion-helper` (or
  `evidence --completion-helper` before a command), which lists the command's options.
- After `-C` or `--directory`, directory paths complete; after `--color`, `auto`,
  `always`, and `never` complete.
- Positional arguments to `init` and `update` complete as file paths.

Global options and their values are skipped when locating the command, so
`evidence -C work up` completes to `update`.

### Extension Hooks

For commands that are not built in (not listed by `evidence --list-cmds=builtins`), the
script does not generate completions itself. Instead, it calls a shell function named
`_evidence_NAME` if one is defined, where `NAME` is the extension's name. Define these
functions after loading the completion script:

- **Bash:** The function reads `COMP_WORDS` and `COMP_CWORD` and populates `COMPREPLY`.
- **Zsh:** The function adds candidates using `compadd`.
- **Fish:** The function prints one candidate per line.

## Options

`bash`, `zsh`, `fish`
: The target shell for which to generate the completion script. Required.

`-h`, `--help`; `-V`, `--version`
: Print help or the version.

## Configuration

None. Neither `evidence-completions` nor the generated script reads configuration; the
script queries `evidence --list-cmds` and `--completion-helper`, whose output does not
depend on configuration. Which extensions are completed depends only on `PATH`.

## Output

The completion script, printed verbatim as bundled with the program. The Bash script
defines `_evidence_complete` and registers it with `complete -F`; the Zsh script is a
`#compdef evidence` function file; and the Fish script registers `__evidence_complete`
with `complete --command evidence`.

## Exit Status

`0` on success. `2` if the shell argument is missing or not one of the supported shells.

## Examples

Load completion into the current Bash session, and persist it by adding the line to
`~/.bashrc`:

```sh
eval "$(evidence completions bash)"
```

`eval` also works with Bash 3.2 on macOS, where `source <(...)` does not load the script.

For Zsh, install the script as `_evidence` in a directory on `fpath` and initialize
completion:

```sh
mkdir -p ~/.zfunc
evidence completions zsh > ~/.zfunc/_evidence
fpath=(~/.zfunc $fpath)
autoload -Uz compinit && compinit
```

For Fish, write the output of `evidence completions fish` to
`~/.config/fish/completions/evidence.fish`.

Add completion for an extension's arguments in Bash. This hook completes the subcommands
of `evidence wiki`:

```sh
_evidence_wiki() {
    local cur="${COMP_WORDS[COMP_CWORD]}"
    COMPREPLY=($(compgen -W "init serve build check search grep show new agents skills mcp tool" -- "$cur"))
}
```

Calling the completion function directly shows the candidates Tab offers. Each line shows
the typed input followed by the candidates:

```text
evidence co           -> completions config
evidence update --of  -> --offline
evidence config       -> get list path set
evidence --color      -> auto always never
evidence wiki s       -> serve search show skills
```

`completions` appears alongside `config` because the extension is on `PATH`; the final
line comes from the custom hook.

## See Also

[Introspection](setup.md#introspection), [Extensions](extensions.md),
[Writing Extensions](../book/customizing/extensions.md),
[The Command Line](../book/getting-started/command-line.md)
