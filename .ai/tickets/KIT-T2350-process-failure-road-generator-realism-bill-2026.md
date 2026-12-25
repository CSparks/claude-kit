---
id: KIT-T2350
title: Process failure (road-generator realism bill 2026-12-25): 24 h of session work passed since the last UAT handoff with nothing landed.
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-25T22:54:13Z
updated: 2026-12-25T23:28:06Z
---

## Description
Process failure (road-generator realism bill 2026-12-25): 24 h of session work passed since the last UAT handoff with nothing landed. Root cause: the coordinator started seven large writers at once on one shared build folder and gave each a wide scope, so all reached the test stage together and none landed. Prevention: at dispatch, when the UAT limit is within a few hours, one narrow piece is named as the next handoff and its builds go first; the dispatch gate or orient could show the hours left and ask which running piece is the next handoff

kit-bug-shape: cap:bug:process-failure-road-generator-realism-bill-2026:2d61743f
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Built: a writer dispatch with 4 h or less left before the UAT limit (or past it) gets one context line with the hours left and the question which running piece is the next handoff; nothing is refused; readers and an excluded uat-day check get nothing. Test: hook-dispatch-guard handoff_due (red first); budget, parity and faults pass.

## History
- [2026-12-25 22:54] (created) bug — Process failure (road-generator realism bill 2026-12-25): 24 h of session work passed since the last UAT handoff with nothing landed.
- [2026-12-25 23:28] (status) todo → review
