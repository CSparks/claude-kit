---
id: KIT-T2247
title: pre-write and tree-liveness are ended at their 15000 ms limit under load and the write lands unchecked (compat-run prints 'passed its…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: [KIT-T2238, KIT-T1945]
files: []
supersedes:
superseded_by:
created: 2026-12-24T08:06:52Z
updated: 2026-12-24T08:06:52Z
---

## Description
pre-write and tree-liveness are ended at their 15000 ms limit under load and the write lands unchecked (compat-run prints 'passed its 15000 ms limit and was ended' as hook_success), so the quality gates are silently skipped; seen 2026-12-23 23:48-23:49 on three Edit/Write calls of one agent in the claude-kit checkout (found while fixing KIT-T2238)

kit-bug-shape: cap:bug:pre-write-and-tree-liveness-are-ended-at-their-1:3736d6df
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-24 08:06] (created) bug — pre-write and tree-liveness are ended at their 15000 ms limit under load and the write lands unchecked (compat-run prints 'passed its…
- [2026-12-24 08:12] (landed) ce47bfc5 Ticket: the landing line, the residuals and the links (implements KIT-T2238, KIT-T2247)
