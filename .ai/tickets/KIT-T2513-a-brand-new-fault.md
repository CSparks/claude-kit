---
id: KIT-T2513
title: a brand new fault
type: bug
status: superseded
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by: KIT-T2511
created: 2026-12-28T18:17:06Z
updated: 2026-12-28T18:17:57Z
---

## Description
kit-bug-shape: brand:new
first seen. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Not a fault: scripts/kit-bug-dedup.test.mjs filed this into the real store on its first two runs, before it named a fixture store (KIT-T2511 work). The test now sets the store before filing anything. Closed; no agent is needed.

## History
- [2026-12-28 18:17] (created) bug — a brand new fault
- [2026-12-28 18:17] (comment) seen again:
- [2026-12-28 18:17] (status) todo → superseded
- [2026-12-28 18:17] (status) superseded → superseded (by KIT-T2511)
