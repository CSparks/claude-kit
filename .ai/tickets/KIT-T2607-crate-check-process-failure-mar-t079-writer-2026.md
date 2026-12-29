---
id: KIT-T2607
title: crate-check process failure (MAR-T079 writer, 2026-12-29 14:18): ended a turn with no cargo check after the last edit of…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T20:23:45Z
updated: 2026-12-29T21:12:58Z
---

## Description
crate-check process failure (MAR-T079 writer, 2026-12-29 14:18): ended a turn with no cargo check after the last edit of crates/marblequest, because the coordinator said to ask for no game build of its own. Prevention: a brief that reserves the shared build must say whether the writer's own cargo check is still due

kit-bug-shape: cap:bug:crate-check-process-failure-mar-t079-writer-2026:885bb211
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Done with KIT-T2606 in 0e80b862.

## History
- [2026-12-29 20:23] (created) bug — crate-check process failure (MAR-T079 writer, 2026-12-29 14:18): ended a turn with no cargo check after the last edit of…
- [2026-12-29 21:10] (landed) 0e80b862 A later passed check by any writer covers an edit, and a build left running is reported when it ends (implements KIT-T26
- [2026-12-29 21:12] (status) todo → review
