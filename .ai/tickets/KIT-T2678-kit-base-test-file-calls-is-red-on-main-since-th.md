---
id: KIT-T2678
title: kit-base test file_calls is red on main since the nine local commits 0de49240 to c00807e9 of 2026-12-31: kit-store/src/store_writes.rs…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-31T17:54:03Z
updated: 2026-12-31T17:54:03Z
---

## Description
kit-base test file_calls is red on main since the nine local commits 0de49240 to c00807e9 of 2026-12-31: kit-store/src/store_writes.rs holds 14 calls, 13 listed; kit-build/ 57, 55 listed; kit-publish/ 59, 45 listed; kit-sweep/ 49, 38 listed; kit-web/ 5, 3 listed. Each new call that opens a path directly must be looked at (own folder of the kit, or a path that came from outside) before the list is raised. Part of the review of AUDIT-rust-builds-HANDOFF.md, before a publish.

kit-bug-shape: cap:bug:kit-base-test-file-calls-is-red-on-main-since-th:48a925c4
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-31 17:54] (created) bug — kit-base test file_calls is red on main since the nine local commits 0de49240 to c00807e9 of 2026-12-31: kit-store/src/store_writes.rs…
