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

## History
- [2026-12-29 07:46] (created) bug — process failure: a writer removed a constant in one Edit and its last use in the next; a build that ran between the two found the crate…
