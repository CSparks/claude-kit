---
id: KIT-T2528
title: hook design-rulings-notice in excess on UserPromptSubmit (time): at least 5 runs in 5 minutes, and half of all, passed the time budget
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T01:24:54Z
updated: 2026-12-29T01:24:54Z
---

## Description
Review the cause at once: what drives the runs, or what makes them slow, and remove it.

Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget.
Driven by: session bd9db1e2-13d0-4110-b876-1b6283c30293, main thread, no tool.
Every hook's times: hook-service --times

design-rulings-notice: 9 runs in the last 5 minutes, 5 over the time budget, 0 over the program budget, 0 programs started. Peak minute 2026-12-29T01:23:00.000Z: 3 runs, most by session bd9db1e2-13d0-4110-b876-1b6283c30293, main thread, no tool. Slowest: 79 ms at 2026-12-29T01:21:25.740Z (session bd9db1e2-13d0-4110-b876-1b6283c30293, main thread, no tool); 78 ms at 2026-12-29T01:24:53.564Z (session bd9db1e2-13d0-4110-b876-1b6283c30293, main thread, no tool); 52 ms at 2026-12-29T01:23:29.887Z (session bd9db1e2-13d0-4110-b876-1b6283c30293, main thread, no tool).

kit-bug-shape: hook-excess:time:design-rulings-notice
first seen. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Recorded times, 2026-12-29: on a prompt n137 p50 1.6 ms, p90 64 ms, max 149, 14 over 50; on a tool call 2 of 411 over. Every late run is a design message, and its time is the part "rulings" (60 to 118 ms). Cause found: the decisions of the project and its frameworks were kept in memory only while the whole database was unchanged, so any file written in any project made the next design message read and rank them all again. Now kept while that project's decision files are unchanged (test: a ticket written does not read them again). The gain is not measured live; the first message after a service start or a new decision still pays the read.

2026-12-29, correction: the cause given above is PROBABLE, not proven. Spread of the rulings part over 27 prompts: 7 under 20 ms, 1 at 40-60, 19 at 60 ms or more. The test shows a written ticket no longer drops the kept decisions; it does not show that the reading is where the 60 ms go and not the ranking. Read the part again after publish.

## History
- [2026-12-29 01:24] (created) bug — hook design-rulings-notice in excess on UserPromptSubmit (time): at least 5 runs in 5 minutes, and half of all, passed the time budget
- [2026-12-29 06:34] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session bd9db1e2-13d0-4110-b876-1b6283c30293, main thread, no tool. Every hook's times: hook-service --times
- [2026-12-29 06:47] (landed) c99e9bc8 The rulings are read again only when a decision changes, not when any file of any project does (implements KIT-T2528)
