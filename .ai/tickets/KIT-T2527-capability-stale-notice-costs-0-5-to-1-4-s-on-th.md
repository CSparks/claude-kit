---
id: KIT-T2527
title: capability-stale-notice costs 0.5 to 1.4 s on the first prompt after any claude-kit commit: the committed capability table is read through…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T00:42:07Z
updated: 2026-12-29T00:42:07Z
---

## Description
capability-stale-notice costs 0.5 to 1.4 s on the first prompt after any claude-kit commit: the committed capability table is read through git show again because the kept text is keyed on HEAD; the start-up read-ahead covers only a service start

kit-bug-shape: cap:bug:capability-stale-notice-costs-0-5-to-1-4-s-on-th:2c5fb207
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-29 00:42] (created) bug — capability-stale-notice costs 0.5 to 1.4 s on the first prompt after any claude-kit commit: the committed capability table is read through…
