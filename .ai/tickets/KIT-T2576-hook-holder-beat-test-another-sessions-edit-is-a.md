---
id: KIT-T2576
title: hook-holder-beat test another_sessions_edit_is_answered_while_many_edits_wait (tests/wait.rs:312) fails while a marblequest build loads…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T16:38:06Z
updated: 2026-12-29T16:43:13Z
---

## Description
hook-holder-beat test another_sessions_edit_is_answered_while_many_edits_wait (tests/wait.rs:312) fails while a marblequest build loads the machine: holder-beat's own work in a debug build passes its 100 ms budget by 23-59 ms (486/453, 496/437, 685/662); the path reads no claims or marks. Seen 2026-12-29 10:2x-10:36, after it passed twice the same morning

kit-bug-shape: cap:bug:hook-holder-beat-test-another-sessions-edit-is-a:732a0350
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Load, not a slowdown: with this night's additions on the path switched off for one run (the message-mark ask and the second claim read), the same machine gave 630 ms against a 453 ms budget, worse than with them (486/453). The test now asserts that the wait is added to the run's budget (at least the 600 ms the build was held), which load does not move; the check's own time stays held by the single-edit budget tests. wait.rs 15 passed.

## History
- [2026-12-29 16:38] (created) bug — hook-holder-beat test another_sessions_edit_is_answered_while_many_edits_wait (tests/wait.rs:312) fails while a marblequest build loads…
- [2026-12-29 16:43] (status) todo → review
