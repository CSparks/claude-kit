---
id: KIT-T2547
title: process failure: a writer removed a constant in one Edit and its last use in the next; a build that ran between the two found the crate…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T07:46:15Z
updated: 2026-12-29T07:46:15Z
---

## Description
process failure: a writer removed a constant in one Edit and its last use in the next; a build that ran between the two found the crate broken for a minute. The rule 'add new, move users, drop old' was known. Prevention wanted: pre-write check that an Edit deleting a const/fn/struct whose name is still used in the crate is refused, naming the remaining uses.

kit-bug-shape: cap:bug:process-failure-a-writer-removed-a-constant-in-o:4070cb9d
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Built (2026-12-29, cf0fc489): the edit hook refuses an Edit or Write that takes away a top-level const, static, fn, struct, enum, type or trait while the crate still names it (the same file as the edit leaves it; every file of the crate for a public one), listing the places. An item redeclared, brought in by use, or now declared in another file passes. Methods and nested items are not judged; shell overwrites are not covered. Tests: hook-holder-beat removal 3, batch_over 2, wait 15. Live after the next publish.

## History
- [2026-12-29 07:46] (created) bug — process failure: a writer removed a constant in one Edit and its last use in the next; a build that ran between the two found the crate…
- [2026-12-29 08:28] (landed) cf0fc489 An edit that takes away an item the crate still names is refused with the places (implements KIT-T2547)
