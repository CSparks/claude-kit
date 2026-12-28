---
id: KIT-T2394
title: hook landed-notice in excess on UserPromptSubmit (time): at least 5 runs in 5 minutes, and half of all, passed the time budget
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T05:47:27Z
updated: 2026-12-26T05:47:27Z
---

## Description
Review the cause at once: what drives the runs, or what makes them slow, and remove it.

Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget.
Driven by: session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool.
Every hook's times: hook-service --times

landed-notice: 9 runs in the last 5 minutes, 6 over the time budget, 0 over the program budget, 0 programs started. Peak minute 2026-12-26T05:42:00.000Z: 3 runs, most by session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool. Slowest: 15002 ms at 2026-12-26T05:42:21.530Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool); 15002 ms at 2026-12-26T05:42:36.619Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool); 15001 ms at 2026-12-26T05:43:31.195Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool).

kit-bug-shape: hook-excess:time:landed-notice
first seen. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Lead, not proven, 2026-12-28: 91 prompts since 27 Dec 20:00Z, median 1183 ms, p90 3407, max 9924; most started no program of their own. From runtime 9b80a318 on, times.jsonl names an event's programs: at 00:50:01Z the check took 2651 ms while the event's programs came to 0.2 s, so the time is in the check's own reading. Two parts to time apart: unowned_notice (hook-framework-drift-stop, its budget is raised to 2000 ms for sessions whose agents wrote files) and the transcript digest shared with other checks. Agent a5fc3d6b edits hook-framework-drift-stop now.

## History
- [2026-12-26 05:47] (created) bug — hook landed-notice in excess on UserPromptSubmit (time): at least 5 runs in 5 minutes, and half of all, passed the time budget
- [2026-12-26 07:07] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool. Every hook's times: hook-service --times 
