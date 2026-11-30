# Customizing Evidence

Evidence works without any configuration. You've used it for three chapters with no
settings except your name. Eventually, though, you'll want it to behave differently in
some project or on some machine, and this chapter covers the three ways to make that
happen.

The first is *configuration*: settings such as how many productions run at once, how long
a command can take, which directories to ignore, and where peers live. Settings come in
layers. Some apply to you on every project, some are shared by everyone on one project,
and some belong to a single working copy. Knowing which layer a setting belongs in matters
more than memorizing the settings themselves, so [Evidence Configuration](configuration.md)
starts there.

The second is the *storage policy*: whether each piece of knowledge is encrypted and kept
in your project or stored as plaintext that peers and Git checkouts can restore. You met
it on the first page of [Evidence Basics](../basics/index.md), where the score table had
to be declared shareable. [Storage Policy](storage-policy.md) explains the rules from your
perspective: what the default protects you from, how the choice propagates along the graph,
and what happens when you get it wrong.

The third is *extensions*. Evidence keeps its core small. Coverage, assessment, and the
wiki from [Evidence Tools](../tools/index.md) are all separate programs that `evidence`
runs for you, and you can add your own in any language. [Writing Extensions](extensions.md)
shows how the CLI finds them, how they read the project, and how they integrate with shell
completion.
