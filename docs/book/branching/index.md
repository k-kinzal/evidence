# Branching

Sooner or later, you'll want to try something out without disturbing the knowledge other
people rely on. Maybe you want to replace an old data source, spend a week rewriting a
document, or see how a data correction ripples through every downstream result and report
before anyone else sees it. A *branch* gives you a separate line of work for that: you
record versions on the branch, switch back and forth, and *merge* the branch when it's
ready.

If you're familiar with Git branches, much of this chapter will feel right at home:
`evidence branch`, `evidence switch`, and `evidence merge` work much like their Git
counterparts. Underneath, however, the model differs in one key way. While Git merges
whole trees of files, Evidence merges each piece of knowledge independently—and within
each piece, it merges every part independently, handling the subject and each field of the
evidence file on its own. Two people who change different knowledge never conflict, and
neither do two people who edit different fields of the same evidence file. When a conflict
does happen, it's isolated to one specific part, and Evidence tells you which.

Branches also interact with the graph in a way Git has no counterpart for. On a branch,
productions rebuild and claims go stale just as they do on `main`. That means a branch
lets you see the full consequences of a change—every rebuilt result and every claim that
needs another look—before you merge it.

This chapter continues the score project from [Evidence Basics](../basics/index.md). It
starts with the underlying model in [Branches in a Nutshell](nutshell.md), because a few
minutes understanding what a branch *is* in Evidence will make the commands click. Next,
you'll walk through making a score correction on a branch and merging it back in
[Basic Branching and Merging](basic-branching-and-merging.md). After that, you'll
deliberately make two branches disagree on the same sentence and the same field, then
settle both conflicts in [Resolving Conflicts](resolving-conflicts.md). Finally,
[Branch Management](branch-management.md) covers listing, deleting, and sharing branches.
