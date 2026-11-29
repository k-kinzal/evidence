# Evidence Basics

If you only have time to read one chapter to get started with Evidence, this is it. It
covers the commands you'll use every day. By the end of the chapter, you'll be able to
create a project and describe your knowledge in evidence files. You'll record data you write
by hand, generate results from it with productions, and cite those results in a document.
You'll also learn how to read `evidence status`, browse history, compare versions, return to
an earlier version, and exchange records with a peer.

The whole chapter builds one small project, with each section picking up where the previous
one left off. You start with a table of team scores that you edit by hand. From it, Evidence
computes the team total and finds the top scorer, then combines both into a one-line score
card. Finally, you write a short season summary whose statements cite the total, the top
scorer, and a row of the table. When the scores change, Evidence rebuilds the computed
results automatically. Because a command can't rewrite your summary, Evidence tells you
exactly which statements to revisit.

```mermaid
flowchart BT
    scores["scores<br/>data/scores.csv<br/>(written by you)"]
    total["total<br/>reports/total.txt<br/>(produced)"]
    top["top<br/>reports/top.txt<br/>(produced)"]
    card["card<br/>reports/card.txt<br/>(produced)"]
    summary["summary<br/>reports/summary.md<br/>(written by you, with claims)"]
    scores -->|input| total
    scores -->|input| top
    total -->|input| card
    top -->|input| card
    total -->|cited by| summary
    top -->|cited by| summary
    scores -->|"line cited by"| summary
```

*Figure: The project you build in this chapter. Arrows point from knowledge to the
knowledge that depends on it.*

The project is deliberately small so you can inspect every file and every record. Real
projects differ mainly in size and the commands they run. A production might call a
compiler, a scraper, a statistics package, or a language model instead of `awk`, but
Evidence treats them all the same way.

Every command in this chapter was run as shown, and all output is real. The identifiers in
the output (`sha256:…`) are computed from the content, so your own runs will show the same
ones for identical file contents. Timestamps will differ, along with any identifier that
depends on a timestamp, such as the version IDs in `evidence log`.

This chapter assumes you've [installed Evidence](../getting-started/installing.md) and read
[What Is Evidence?](../getting-started/what-is-evidence.md). You won't need a network
connection or an account.
