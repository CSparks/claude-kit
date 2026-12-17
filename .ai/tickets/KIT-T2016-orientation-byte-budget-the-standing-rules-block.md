---
id: KIT-T2016
title: orientation byte budget: the standing-rules block (5710 of 9244 usable bytes) plus the unshortenable bill-of-work, retrieval and identity…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T06:52:59Z
updated: 2026-12-17T16:30:04Z
---

## Description
orientation byte budget: the standing-rules block (5710 of 9244 usable bytes) plus the unshortenable bill-of-work, retrieval and identity blocks leave about 11 bytes of headroom in the isolated resume drill, so the In-flight agents and ORPHAN shell rows are cut to a header whenever the machine adds a stale-instructions warning or a LIVE agents block; agent-roster.test resume drill (2) and model-tag.test orient cases (2) are red on this machine for that reason, and a live session's orientation is 12.3 KB and spills to a file. Needs a ruling on what yields first: In-flight rows, the q guide, or the rules block

kit-bug-shape: cap:bug:orientation-byte-budget-the-standing-rules-block:a7d52818
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Numbers: roster drill orientation 10246 bytes in full; without the stale-instructions warning and LIVE agents block it fits at 9243 of 9244 usable bytes with the In-flight rows kept; with them the header-only pass reaches the In-flight block before the q guide. This needs a decision on what yields first, not a fix agent.

Built per KIT-D199: the q search guide is first in the yield order and becomes a pointer (header plus pointer line) on the first pass; nothing else changed order, the budget is unchanged. Drill on this machine (real environment): full orientation 10085 bytes against 9244 usable; the guide pointer saves 643 (841 to 198), leaving 9442, so 198 bytes over; the header-only pass then still reaches the In-flight block (288 to 191) before the LIVE agents block, and the two drill cases and two model-tag orient cases stay red. Cause: the out-of-date global instructions warning (220 bytes). Replay without only that warning, LIVE agents block present: 9222 of 9244, In-flight rows kept. Rerunning bootstrap clears the warning on this machine; nothing else was cut.

## History
- [2026-12-17 06:52] (created) bug — orientation byte budget: the standing-rules block (5710 of 9244 usable bytes) plus the unshortenable bill-of-work, retrieval and identity…
- [2026-12-17 06:53] (landed) 3dcd74d4 tickets: the orphan-shell red tests go to review with their causes; the orientation byte budget is filed for a ruling (i
- [2026-12-17 06:58] (landed) f9ce7d8d tickets: real-folder and quiet-machine measurements for the orphan-shell lookup and the orientation budget (implements K
- [2026-12-17 16:26] (status) todo → doing
- [2026-12-17 16:30] (status) doing → review
