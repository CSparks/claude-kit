---
id: KIT-T2388
title: store-shell-write flags a call whose only store writes came from node "$T" notes (t.mjs through a variable) followed by git add and commit…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T04:51:42Z
updated: 2026-12-26T05:00:24Z
---

## Description
store-shell-write flags a call whose only store writes came from node "$T" notes (t.mjs through a variable) followed by git add and commit of those tickets: it lists the ticket files and regenerated views as hand writes

kit-bug-shape: cap:bug:store-shell-write-flags-a-call-whose-only-store-:5fe55e6c
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed in 6a73352c, narrowed after review in 1cfe1282 (KIT-T2389). Tests: tree-changes leads (6), segments (4), hook-hand-write-detect hand_write (17).

## History
- [2026-12-26 04:51] (created) bug — store-shell-write flags a call whose only store writes came from node "$T" notes (t.mjs through a variable) followed by git add and commit…
- [2026-12-26 04:53] (landed) 6a73352c A kit verb run through a shell variable is still that verb (implements KIT-T2388)
- [2026-12-26 05:00] (status) todo → review
