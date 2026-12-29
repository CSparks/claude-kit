---
id: KIT-T2531
title: process failure (marblequest, power items agent, 2026-12-29 04:49Z): a shared struct's field was renamed in easel.rs before its user in…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T05:14:22Z
updated: 2026-12-29T05:14:22Z
---

## Description
process failure (marblequest, power items agent, 2026-12-29 04:49Z): a shared struct's field was renamed in easel.rs before its user in view/mod.rs was sent; two arriving messages dropped the rest of the parallel batch, and the crate stayed broken for five other agents. Root cause: a batch of parallel edits is not atomic when a message interrupts it, and the edits were ordered definition first. Prevention wanted: when a message interrupts a batch, the harness note or the crate-check names the unsent edits of the half edited crate; writers order edits so each one compiles alone

kit-bug-shape: cap:bug:process-failure-marblequest-power-items-agent-20:d6c5349d
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Findings and fix (2026-12-28 evening; log times UTC).

The telling existed: broken-crate-notice (every tool call) tells the writer named in the mark, once per mark. It acted both times: the items writer at 04:50:17, the overworld writer at 05:03:06 and 05:15:34. What it lacked: it did not say which of the writer's edits had not landed, it said nothing again after a later refusal, it named only the first error, and a failed `builds --run` check made no mark at all (fixed under KIT-T2466).

What drops the batches: the harness answers every unsent call with "This call has not run, because a message for you came first" when a message arrives. Seen 04:49:09, 04:52:55 and 05:14:11; the last two messages were the coordinator's own notes that the game did not compile. A note to a writer who is mid-fix cuts the fix in half. No hook sees a dropped call; only the transcript holds it.

Changed: the notice lists the further errors and the writer's refused or dropped edits of that crate (read from the end of its transcript), and speaks again after a later refusal; the notice and the refused-edit note give the order (add the new name, move users, drop the old); the build rules every writer starts from carry it in one short line. No waiting rule changed. The declared batch is not built.

## History
- [2026-12-29 05:14] (created) bug — process failure (marblequest, power items agent, 2026-12-29 04:49Z): a shared struct's field was renamed in easel.rs before its user in…
