---
id: KIT-T2599
title: hook holder-beat in excess on PreToolUse (time): at least 5 runs in 5 minutes, and half of all, passed the time budget
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T20:05:24Z
updated: 2026-12-29T20:05:24Z
---

## Description
Review the cause at once: what drives the runs, or what makes them slow, and remove it.

Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget.
Driven by: session bd9db1e2-13d0-4110-b876-1b6283c30293, a65bc539baeb1c330, Write.
Every hook's times: hook-service --times

holder-beat: 8 runs in the last 5 minutes, 5 over the time budget, 0 over the program budget, 0 programs started. Peak minute 2026-12-29T20:05:00.000Z: 8 runs, most by session bd9db1e2-13d0-4110-b876-1b6283c30293, a65bc539baeb1c330, Write. Slowest: 241 ms at 2026-12-29T20:05:18.854Z (session bd9db1e2-13d0-4110-b876-1b6283c30293, a65bc539baeb1c330, Write); 130 ms at 2026-12-29T20:05:23.782Z (session bd9db1e2-13d0-4110-b876-1b6283c30293, a65bc539baeb1c330, Write); 114 ms at 2026-12-29T20:05:21.929Z (session bd9db1e2-13d0-4110-b876-1b6283c30293, a65bc539baeb1c330, Write).

kit-bug-shape: hook-excess:time:holder-beat
first seen. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Found: held_later_in_message rechecks every other file of the message on each call (quadratic) and reads the transcript each time; 100-240 ms per Write at 14:05. Not fixed.

## History
- [2026-12-29 20:05] (created) bug — hook holder-beat in excess on PreToolUse (time): at least 5 runs in 5 minutes, and half of all, passed the time budget
