---
id: KIT-T2504
title: hand-write-detect: reading other sessions' transcripts (drop_saved_elsewhere) took 2.7 to 7.6 s for 10 files over this machine's live…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-28T02:40:21Z
updated: 2026-12-28T02:55:32Z
---

## Description
hand-write-detect: reading other sessions' transcripts (drop_saved_elsewhere) took 2.7 to 7.6 s for 10 files over this machine's live transcripts in a debug build under load, far past the check's 150 ms budget, before any KIT-T2494 change; release timing not measured

kit-bug-shape: cap:bug:hand-write-detect-reading-other-sessions-transcr:8615e0c2
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause: for each file the check followed the path of every Edit, Write and shell row of every live transcript (two disk lookups per row and file). Now each transcript's rows are read once, only those naming a changed file, and a path is followed only for those. Release, 10 files over this machine's live transcripts, machine busy: before 183-273 ms (1 min window), 364-400 (10 min), 461-565 (60 min); after 62-82, 71-101, 72-99. Budget unchanged at 150 ms; it is not guaranteed for any number of transcripts. New test in hook-hand-write-detect unhooked: 6 passed; 21.9 s and failing with the filtering off.

## History
- [2026-12-28 02:40] (created) bug — hand-write-detect: reading other sessions' transcripts (drop_saved_elsewhere) took 2.7 to 7.6 s for 10 files over this machine's live…
- [2026-12-28 02:55] (status) todo → review
