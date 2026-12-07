# Completions

`evidence completions SHELL` prints a completion script for `bash`, `zsh`, or `fish`, and exits
with status 2 for any other shell. A script contains no list of commands or options. It asks
the installed binary each time, through the description of itself that the CLI provides:

| To complete | The script asks |
|---|---|
| a command name | `evidence --list-cmds`: the built-in commands and the Extensions on the `PATH` |
| a `config` subcommand | `evidence config --list-cmds` |
| an option | `evidence COMMAND --completion-helper` |
| whether a name is an Extension | `evidence --list-cmds=builtins` |

The arguments of `-C` and `--directory` are completed as directories, those of `--color` as
`auto`, `always`, and `never`, and the targets of `init` and `update` as paths. Because nothing
is fixed in the script, completion follows whatever version and Extensions are installed,
without generating the script again.

An Extension's own arguments are not known to the CLI, so the script hands them to the
Extension. When the command being completed is an Extension `NAME`, the script calls the shell
function `_evidence_NAME` if one is defined, and offers nothing otherwise. The function
receives the shell's usual completion context and answers in the shell's own way:

| Shell | The function |
|---|---|
| Bash | adds candidates to `COMPREPLY`, reading `COMP_WORDS` and `COMP_CWORD` |
| Zsh | calls `compadd` or another completion function, reading `words` and `CURRENT` |
| Fish | prints one candidate per line |
