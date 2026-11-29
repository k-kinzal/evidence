# The Command Line

Evidence is built for the command line. The `evidence` CLI provides every built-in
operation, and extensions plug into the same interface—so commands like `evidence assess`
and `evidence wiki` feel just like `evidence update`. Because the CLI exposes every feature
consistently across platforms, this book uses the command line throughout.

You should be comfortable opening a terminal and running commands in a Unix-like shell such
as Bash or Zsh. Examples in this book use standard shell tools like `cat`, here-documents,
`grep`, and `sh`.

Commands that operate on a project automatically locate it by walking upward from the
current working directory until they find a `.evidence/` directory—just like Git looks for
`.git/`. To target a project in another directory without changing your shell's working
directory, pass `-C`:

```sh
evidence -C path/to/project status
```

All built-in commands also accept `--json` for machine-readable output, making it
straightforward to integrate Evidence into scripts and automation.
