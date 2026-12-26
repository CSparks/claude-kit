---
id: KIT-T2371
title: hook framework-drift-stop in excess on Stop (program-starts): 5 of its last 5 runs started more programs than its budget of 0
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T02:23:05Z
updated: 2026-12-26T02:23:05Z
---

## Description
Review the cause at once: what drives the runs, or what makes them slow, and remove it.

Limit passed (program-starts): 5 of its last 5 runs started more programs than its budget of 0.
Driven by: session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool.
Every hook's times: hook-service --times

framework-drift-stop: 5 runs in the last 5 minutes, 5 over the time budget, 5 over the program budget, 456 programs started. Peak minute 2026-12-26T02:19:00.000Z: 2 runs, most by session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool. Slowest: 15005 ms at 2026-12-26T02:22:47.657Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool); 15002 ms at 2026-12-26T02:20:34.669Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool); 15002 ms at 2026-12-26T02:19:48.380Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool).

kit-bug-shape: hook-excess:program-starts:framework-drift-stop
first seen. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
For the writer on the slow hooks, read from hook-service --times on runtime cfb62ef9 (running totals, 2026-12-25): framework-drift-stop 176 runs, median 13.65 s, p90 15.0 s, max 15.0 s, 9167 programs started, 110 over budget. Not a quiet-machine measurement.

## History
- [2026-12-26 02:23] (created) bug — hook framework-drift-stop in excess on Stop (program-starts): 5 of its last 5 runs started more programs than its budget of 0
- [2026-12-26 02:49] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (program-starts): 5 of its last 6 runs started more programs than its budget of 30. Driven by: session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool. Every hook's times: hook-service --t
- [2026-12-26 04:38] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (program-starts): 5 of its last 5 runs started more programs than its budget of 30. Driven by: session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool. Every hook's times: hook-service --t
