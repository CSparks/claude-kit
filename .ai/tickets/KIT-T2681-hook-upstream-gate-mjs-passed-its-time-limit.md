---
id: KIT-T2681
title: hook upstream-gate.mjs passed its time limit
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-31T18:51:33Z
updated: 2026-12-31T19:31:15Z
---

## Description
hook upstream-gate.mjs passed its time limit. What it said may quote a command, so it is not in this public ticket: see failures.jsonl in the hook service's folder on that machine.

kit-bug-shape: hook-error:upstream-gate.mjs:time-limit
first seen in concept. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Covered by c2265620 (KIT-T2682): the one entry in failures.jsonl, 2026-12-31 18:51:14Z, is the minute of the two refused pushes in the time log (12:51 local, both ended at 15001 ms after 8 programs). Closed with it; reopen if it shows again after the next publish.

## History
- [2026-12-31 18:51] (created) bug — hook upstream-gate.mjs passed its time limit
- [2026-12-31 19:31] (status) todo → review
