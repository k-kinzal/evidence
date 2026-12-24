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

An author can already know that a ground is weak. An entry
[marked unreliable](model.md#unreliable-evidence) records that, and Core reports every entry that
rests on it. This is a declaration to examine, like any other, and not the result of an examination.

An Extension can stage a local report and retain the versions named in it together, or
publish a [derived record](extensions.md#derived-records) under the rules for its inputs.
Local retention adds no history entry. It keeps versions accessible during collection.
Reconstructing an earlier freshness judgment also takes the corresponding definitions, pins
and knowledge selected by queries.

## What an Examination Never Changes

A report is a record of an examination, not a certificate of correctness. Finding evidence for a
statement does not show that the evidence supports it, and the answer of an evaluator does not show
that the evaluator was right. A report therefore does not change the state of any evidence entry,
is not read when currency is decided, and never pins anything. The [assessment report](extensions/assess.md#external-re-examination)
specifies which observations can be checked from snapshots and which need further project state.

The same separation applies when examining Core itself. The
[required comparisons](core-verification.md) describe what a test checks. A versioned
measurement reports which cases ran and what they observed. A new measurement leaves
the specification, accepted knowledge and review decisions intact.
