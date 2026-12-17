---
id: KIT-T2058
title: orient lines with no block header ride in the block above them and are cut with it: the UAT handoff line (hooks/orient.mjs pushes…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T22:12:02Z
updated: 2026-12-17T22:12:02Z
---

## Description
orient lines with no block header ride in the block above them and are cut with it: the UAT handoff line (hooks/orient.mjs pushes orientLine bare, right after the q search guide, which the fitter cuts first) and the broker lines (hooks/lib/orient/agents.mjs pushes '', ...brokerLines bare); any orientation over budget, e.g. every pits-compression start, loses an overdue UAT notice; uat-day.test 'orient shows the overdue line with the hours' fails on main and already failed at e8fb9cbb, before the rules-apart commits

kit-bug-shape: cap:bug:orient-lines-with-no-block-header-ride-in-the-bl:14d56478
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-17 22:12] (created) bug — orient lines with no block header ride in the block above them and are cut with it: the UAT handoff line (hooks/orient.mjs pushes…
