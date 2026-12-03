---
id: KIT-T1742
title: process-failure-dispatch misses a process failure a gate files itself: the Stop gate only counts a cap or t new shell capture naming a proce
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-03T22:16:11Z
updated: 2026-12-03T22:16:11Z
---

## Description
process-failure-dispatch misses a process failure a gate files itself: the Stop gate only counts a cap or t new shell capture naming a process failure, so a failure the question-brief audit or the prose-ask gate files through fileProcessFailure never blocks a stop that dispatched no fix agent. Fix: fileProcessFailure records each filing per session; process-failure-dispatch counts a filing made this turn like a capture.

kit-bug-shape: cap:bug:process-failure-dispatch-misses-a-process-failur:dff8389c
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed: fileProcessFailure (scripts/kit-bug.mjs) records each gate filing per session in claude-kit-state/process-failure-filings.jsonl (hooks/lib/process-failure-filings.mjs); process-failure-dispatch blocks once per newest pending filing when the turn has no Agent/Task/SendMessage call, and a dispatch at a Stop settles the session's filings. Tests: process-failure-dispatch 19 passed (gate filing blocks once, other session not blocked, dispatch settles, new filing blocks again, end-to-end question-brief audit filing then Stop blocks); prose-ask-gate, question-brief-narration, question-brief-audit, kit-bug, gate-wiring pass.

## History
- [2026-12-03 22:16] (created) bug — process-failure-dispatch misses a process failure a gate files itself: the Stop gate only counts a cap or t new shell capture naming a proce
