# Evidence and Git

Many Evidence projects live inside a Git repository. The two fit together naturally: Git
versions files, Evidence versions knowledge, and an Evidence project's state is itself
made of files. Commit the right ones, and anyone who clones the repository gets not only
your evidence files, but also the accepted version of every shareable subject—restored by
an ordinary `evidence update` without running a single production.

Before you start, it helps to be clear about how the two systems relate, because they
answer different questions. Git tells you which files a commit contained; Evidence tells
you where each piece of knowledge came from and whether it still holds after its sources
change. Git doesn't know that `reports/summary.md` cites `data/scores.csv`, and Evidence
doesn't know about your Git commits. Neither replaces the other.

Git isn't a peer, either. Syncing with a peer transfers Evidence records under Evidence's
rules: acquired bytes never travel, and the receiver decides what to adopt. Committing
moves files under Git's rules. Either way, Evidence's local private state never leaves
your machine because Evidence keeps it out of Git automatically.

[Evidence in a Git Repository](evidence-in-git.md) shows which files Evidence prepares for
Git, what to commit, how a fresh checkout is restored, and how to keep private subjects
out of the repository.
