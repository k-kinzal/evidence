# About Evidence

Much of what an organization knows lives in documents that were accurate only on the day
they were written: a triage report, a design review, a market summary, or a dataset of
expected answers. Every one of those documents depends on other material—an advisory, a
measurement, a policy, or an earlier report. When that underlying material changes, nothing
flags the documents that just fell out of date. They still look authoritative, and people
keep relying on them.

Software engineering solved this problem long ago. Build systems track dependencies,
continuous integration rebuilds and tests whatever a change touches, and version control
records every change. Evidence brings the dependency idea to knowledge: it produces and
maintains knowledge from what that knowledge rests on.

## Knowledge Carries Its Evidence

In Evidence, every piece of knowledge is a file—called the *subject*—paired with an
*evidence file* that records where the subject comes from (or with a definition that a
template renders from data). Knowledge is created in two ways, and the evidence file
captures both:

- **Generated knowledge** is produced by a command. Its evidence file declares a
  *production*: the command to run, the inputs it reads, and the subject it writes.
  Re-running the production on the same inputs reproduces the same output, so the
  production itself serves as the evidence.
- **Written knowledge** is written and updated by hand. Its evidence file declares *claims*,
  linking a specific part of the subject (such as a Markdown section) to the sources it
  relies on, down to the exact section or line range. Those citations serve as the
  evidence.

Productions read other knowledge, and claims cite other knowledge. Together, they link
everything in a project into a single dependency graph that Evidence maintains for you.

## Knowledge Stays Current

When a source changes, Evidence traces the graph to find every piece of knowledge that
depends on it. During `evidence update`, Evidence runs the affected
productions in dependency order, so each one reads up-to-date inputs. Written knowledge
can't be rebuilt by a command, so Evidence marks it as stale and pinpoints which claim is
affected and which cited source changed. After reviewing or revising the text, you *pin*
it to record the exact source versions it was confirmed against.

Evidence reports the status of declared dependencies and gives reasons when they need
review.

## Distributed, Like Git

Evidence stores its history in a *ledger*—a distributed data model in the spirit of Git.
Every participant keeps their own local records and can work without a server. Teams can
exchange records peer to peer or gather them in a shared repository, but correctness always
rests on the records themselves rather than on a central host. The ledger has no consensus
protocol; each receiver decides what to accept into its own history.

## A History That Cannot Be Rewritten

Records are addressed by their content, so identical content yields the same ID everywhere.
Anyone can verify that a received record matches its ID without trusting the sender or the
network. Once written, a record never changes. Every modification—an update, a revert, or a
removal—creates a new record pointing to its predecessor, so altering past history would
change every subsequent ID.

Histories can branch and merge. When two lines of work conflict, Evidence preserves both
sides and records a conflict instead of silently picking a winner. The eventual resolution
becomes part of the history too.

## Correctness You Can Check

Evidence doesn't claim that knowledge is true. Having citations doesn't prove a statement
is right, and no tool can guarantee truth. Instead, Evidence makes correctness auditable.
Coverage reports show which parts of a document are backed by citations and how much of a
source is actually used. Citation assessments record how each claim was evaluated in an
*assessment record*—not a certificate of truth, but a transparent log that anyone can
inspect and repeat.

## Secrets Stay Secret

Not every source is meant for every reader. Evidence tracks confidentiality directly in the
dependency graph: anything derived from confidential content remains confidential, and
anything from an unknown source is treated as confidential by default. Sharing records
never exposes encrypted content. Even when a participant can't receive a confidential
subject directly, they can still rebuild generated knowledge by acquiring the inputs with
their own access and running the same production.

## A Small Core, Open to Extension

The core stays focused on one job: maintaining knowledge and its evidence. Everything else
lives in extensions—standalone executables that build on the core. `evidence-assess`
measures coverage and evaluates citations, and `evidence-wiki` publishes a project as a
wiki that displays each page's claims and sources. You can also write your own extensions.

## Free and Open Source

Evidence is dual-licensed under the MIT License and the Apache License, Version 2.0, at
your option. See
[LICENSE-MIT](https://github.com/k-kinzal/evidence/blob/main/LICENSE-MIT) and
[LICENSE-APACHE](https://github.com/k-kinzal/evidence/blob/main/LICENSE-APACHE).
