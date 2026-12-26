---
id: KIT-T2385
title: hook landed-notice in excess on UserPromptSubmit (program-starts): 5 of its last 6 runs started more programs than its budget of 30
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T04:05:18Z
updated: 2026-12-26T04:38:54Z
---

## Description
Review the cause at once: what drives the runs, or what makes them slow, and remove it.

Limit passed (program-starts): 5 of its last 6 runs started more programs than its budget of 30.
Driven by: session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool.
Every hook's times: hook-service --times

landed-notice: 6 runs in the last 5 minutes, 5 over the time budget, 5 over the program budget, 540 programs started. Peak minute 2026-12-26T04:02:00.000Z: 3 runs, most by session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool. Slowest: 15001 ms at 2026-12-26T04:05:00.740Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool); 15001 ms at 2026-12-26T04:02:01.470Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool); 15000 ms at 2026-12-26T04:04:21.873Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool).

kit-bug-shape: hook-excess:program-starts:landed-notice
first seen. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause: the held-writer notice added for KIT-T2378 (8f84ef01) read the drift of every written checkout on each prompt. Fixed 0b7a8fcf: git is asked only when a let-go agent was not looked at before, one status of its checkouts. Tests: hook-framework-drift-stop tests/unowned.rs (3), hook-landed-notice tests/unowned_at_prompt.rs (1). Program starts per run after publish: not measured.

## History
- [2026-12-26 04:05] (created) bug — hook landed-notice in excess on UserPromptSubmit (program-starts): 5 of its last 6 runs started more programs than its budget of 30
- [2026-12-26 04:20] (landed) 0b7a8fcf The held-writer notice asks git only about an agent newly let go (implements KIT-T2385)
- [2026-12-26 04:20] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (program-starts): 5 of its last 6 runs started more programs than its budget of 30. Driven by: session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool. Every hook's times: hook-service --t
- [2026-12-26 04:38] (status) todo → review
