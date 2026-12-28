---
id: KIT-T2485
title: hook handback-directive in excess on UserPromptSubmit (program-starts): 5 of its last 6 runs started more programs than its budget of 0
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: [KIT-T2386]
files: []
supersedes:
superseded_by:
created: 2026-12-28T00:22:20Z
updated: 2026-12-28T00:22:20Z
---

## Description
Review the cause at once: what drives the runs, or what makes them slow, and remove it.

Limit passed (program-starts): 5 of its last 6 runs started more programs than its budget of 0.
Driven by: session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, main thread, no tool.
Every hook's times: hook-service --times

handback-directive: 6 runs in the last 5 minutes, 6 over the time budget, 5 over the program budget, 25 programs started. Peak minute 2026-12-28T00:21:00.000Z: 2 runs, most by session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, main thread, no tool. Slowest: 1582 ms at 2026-12-28T00:21:46.766Z (session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, main thread, no tool); 1415 ms at 2026-12-28T00:18:44.374Z (session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, main thread, no tool); 1265 ms at 2026-12-28T00:20:18.545Z (session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, main thread, no tool).

kit-bug-shape: hook-excess:program-starts:handback-directive
first seen. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
2026-12-28: verified in the hook times, no code change: every prompt after 01:06Z ran this hook with 0 programs (the five git starts at 00:59 were the case 4123e613 fixed). By design it may still start one git for an agent reconciled as dead or a landed run to check.

Not the same cause as the time excess. Since publish 4b502d32: one prompt (2026-12-28 15:16:48Z, session b6f017da) started 2 programs inside this hook (5.2 s); the other 20 recorded prompts started none.

## History
- [2026-12-28 00:22] (created) bug — hook handback-directive in excess on UserPromptSubmit (program-starts): 5 of its last 6 runs started more programs than its budget of 0
- [2026-12-28 00:47] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (program-starts): 5 of its last 5 runs started more programs than its budget of 0. Driven by: session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, main thread, no tool. Every hook's times: hook-service --ti
