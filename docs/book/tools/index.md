# Evidence Tools

So far, you've used Evidence to keep knowledge current. `evidence status` answers one
question very well: *is everything consistent with what it rests on?* Once a project
grows, you start asking questions that status doesn't answer:

- *If this dataset changes, what is affected?* In a project with hundreds of pairs, you
  want the answer before you make the change, not from the status afterward.
- *How much of this report is actually backed by citations?* A document whose claims are
  all `ok` might still have long passages that cite nothing.
- *Do the citations support what the claims say?* Evidence guarantees that a claim was
  pinned against a particular version of its sources. It doesn't know whether the person
  who pinned it read them carefully.
- *How do other people read all this?* Evidence files and status output are for the people
  maintaining the knowledge, not for its readers.

This chapter covers the tools for answering these questions. `evidence graph` is built in:
it prints a project's graph and answers queries about it in GQL, a standard graph query
language, as described in [Querying the Graph](querying-the-graph.md). The other tools are
*extensions*—separate programs that you run as `evidence assess` and `evidence wiki`, just
like built-in commands. [Coverage](coverage.md) measures how much of a document its claims
cover, how much of a source its citations use, and which requirements are met.
[Citation Assessment](citation-assessment.md) asks an external model whether each claim's
citations support it, and keeps a record of how it asked. [Wikis](wikis.md) turns a
project into a browsable, searchable website where every statement shows its evidence.

One caveat applies to the whole chapter: none of these tools can tell you that knowledge
is *true*. Coverage counts lines, citation assessment reports a model's judgment, and a
wiki displays what the project contains. What they give you is a sharper view of where
knowledge is weak, along with records you can inspect and repeat. The examples continue
the score project as it stands at the end of [Branching](../branching/index.md): five
players, Erin in the lead with 11 points, and a total of 36.
