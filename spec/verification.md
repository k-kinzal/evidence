# Verification

AGENTS.md is explicit about how far evidence goes. Having evidence does not make knowledge
correct, so evidence does not prove correctness. Correctness is treated as something to be verified
continuously. This chapter defines what remains to be examined when knowledge is current, what
Core provides for examining it, and what an examination never changes. How an examination is
carried out and reported is defined by the [Extension](extensions.md) that performs it.

## What Currency Leaves Open

[The Currency of Knowledge](freshness.md) decides whether the judgments a piece of knowledge
rests on still apply. That decision says nothing about two things.

The first is the text that no judgment covers. A document can be completely current and still
consist mostly of statements that cite nothing. Because every evidence entry names the part it is
about, the parts that rest on nothing can be found mechanically.

The second is whether a judgment was any good. A matched claim rests on exactly what was
judged, but the judgment itself may have been wrong. Evidence cannot decide this. It can name
exactly what was judged, so that the judgment can be evaluated again.

## What Core Provides

Core resolves the present or fixed subject, each evidence entry's range, each cited part, and
their snapshot identities and storage classes. It also supplies each entry's freshness and the
identity of the normalized definition without `[meta]`. With these, a report can name exactly
what it examined.

A report can be kept as a file beside the subject or as a
[derived record](extensions.md#derived-records). Core stages a file through the project journal and
retains the examined subject and cited snapshots in the local object store, without adding records
to the history of the subject. The project's retention and confidentiality rules apply to both.

## What an Examination Never Changes

A report is a record of an examination, not a certificate of correctness. Finding evidence for a
statement does not show that the evidence supports it, and the answer of an evaluator does not show
that the evaluator was right. A report therefore does not change the state of any evidence entry,
is not read when currency is decided, and never pins anything. Its worth lies in what it names:
anyone who holds the same versions can repeat the examination and compare the result.
