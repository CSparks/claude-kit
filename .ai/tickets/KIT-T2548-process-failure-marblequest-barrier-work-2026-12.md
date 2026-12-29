---
id: KIT-T2548
title: Process failure (marblequest barrier work, 2026-12-29): the shared crate was broken twice by one agent: a struct field landed before the…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T07:57:35Z
updated: 2026-12-29T07:57:35Z
---

## Description
Process failure (marblequest barrier work, 2026-12-29): the shared crate was broken twice by one agent: a struct field landed before the code that fills it, and a file was deleted in the same batch as edits that a build hold refused. Root cause: a batch of edits is not all-or-nothing, a hold can refuse part of it. Prevention wanted: a refused edit also refuses the later deletes and edits of the same message.

kit-bug-shape: cap:bug:process-failure-marblequest-barrier-work-2026-12:1364d9cd
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-29 07:57] (created) bug — Process failure (marblequest barrier work, 2026-12-29): the shared crate was broken twice by one agent: a struct field landed before the…
- [2026-12-29 08:03] (landed) a2180ab0 A removal or move sent after a refused edit of its crate is refused with the batch (implements KIT-T2548)
