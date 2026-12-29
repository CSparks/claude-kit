---
id: KIT-T2563
title: Agent took a function away in one edit while its callers followed in later edits of the same batch (removed-in-use refused it, correctly).
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T11:29:28Z
updated: 2026-12-29T11:29:28Z
---

## Description
Agent took a function away in one edit while its callers followed in later edits of the same batch (removed-in-use refused it, correctly). Prevention wanted: the edits-and-builds reminder an agent gets at start should show the one-Edit form for a rename inside one file

kit-bug-shape: cap:bug:agent-took-a-function-away-in-one-edit-while-its:56caecf3
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause, read from the agents' own records of session bd9db1e2: the refused call is the FIRST edit of a batch, a block replaced by one with the item renamed or removed, and the fixes of its users are one-line edits later in the same message. Edits are judged one at a time against the file on disk, so the later ones cannot count; in the cases read they landed after the first was refused, and the agent then sent the first again, which passed. Most refused places are in the edited file itself. The old text ("Move these uses first and take the item away last, or do both in one Edit") did not say that a later edit of the same message does not count, and gave no form that works for a rename, where the users cannot move before the new name exists.

Now the refusal says: edits are judged one at a time in the order sent; in one file, one Edit covering the definition and every use; across files or uses far apart, add the new item and keep the old, move the uses, take the old away last. The start reminder's line is now "New name or signature: add new, move users, drop old (one file: or one Edit)." Test: rust/crates/hook-holder-beat/tests/removal.rs a_refusal_shows_the_order_that_passes. The check refuses exactly what it refused before.

## History
- [2026-12-29 11:29] (created) bug — Agent took a function away in one edit while its callers followed in later edits of the same batch (removed-in-use refused it, correctly).
