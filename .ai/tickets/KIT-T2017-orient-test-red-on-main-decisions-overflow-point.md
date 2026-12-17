---
id: KIT-T2017
title: orient.test red on main: 'decisions overflow pointer names a q command that exists' fails because the fitter cuts the Decisions (recent)…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T17:06:29Z
updated: 2026-12-17T17:15:19Z
---

## Description
orient.test red on main: 'decisions overflow pointer names a q command that exists' fails because the fitter cuts the Decisions (recent) block to 1 row on its first pass, dropping the '+N more — q recent 30d' line the case looks for; reproduced with the fitter as of 40b81eeb (before the KIT-T2015/T2016 changes), so it predates them

kit-bug-shape: cap:bug:orient-test-red-on-main-decisions-overflow-point:237985c6
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause: the orient.test fixture's orientation is now over its byte budget (the standing-rules block grew), so the fitter shortens the recent-decisions block to one row; that rule had no command, so the cut dropped the block's own '+N more — q recent 30d' line and left only a count and the full-text pointer. Fix: the recent-decisions rule names q recent 30d, like the other list rules, so a shortened list reads '… (+N lines) — q recent 30d'. The orient.test case accepts either form: its point (KIT-T1464) is that the pointer names a q command that exists, and the literal '+N more' line can exist only when the block is not shortened. stat-cache.test's shortened-decisions pattern now includes the command. Tests: orient 46/0, orient-overflow 20/0, stat-cache exit 0.

## History
- [2026-12-17 17:06] (created) bug — orient.test red on main: 'decisions overflow pointer names a q command that exists' fails because the fitter cuts the Decisions (recent)…
- [2026-12-17 17:09] (status) todo → doing
- [2026-12-17 17:15] (status) doing → review
