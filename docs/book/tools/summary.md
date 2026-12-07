# Summary

You've now seen the tools that examine a project from angles `evidence status` doesn't
cover.

`evidence graph` shows how knowledge depends on other knowledge and answers GQL queries
about it. Use it to check what depends on something before you change it, what something
rests on, and where references point to nothing.

`evidence assess coverage` counts lines. Claim coverage shows how much of a document is
backed by current claims, and usage coverage (`--used`) shows how much of a source
citations select. With `--min`, either can fail a CI job, while `--broad` flags
whole-document claims or references that inflate the numbers.

`evidence assess decision` asks a Decision API whether each citation supports its statement
without writing files, while `evidence assess verify --record` combines coverage and Decision
evaluation according to project policy and issues a minimal `<subject>.asse` evaluation report
for external re-examination. It's an observation to guide verification, not a certificate.
Because Decision evaluation sends text to the service you choose, use a local provider for
private knowledge.

`evidence wiki` presents the project as a wiki—served locally or built as a static
site—where every statement displays its evidence and whether that evidence is still
current. `evidence wiki check` lists what the wiki lacks, and the installed skills let an
agent work through that list under the same rules as everyone else.

None of these tools makes knowledge true. Together, they show you where it is thin, out of
date, or unsupported, and they leave records that others can inspect. Next,
[Customizing Evidence](../customizing/index.md) shows how to configure Evidence, choose
how knowledge is stored, and write extensions of your own like the ones in this chapter.
