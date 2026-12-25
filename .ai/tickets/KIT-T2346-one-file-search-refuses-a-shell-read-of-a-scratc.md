---
id: KIT-T2346
title: one-file-search refuses a shell read of a scratch file outside every repo, saying it cannot resolve a variable that the first line of the…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-25T21:46:13Z
updated: 2026-12-25T23:03:32Z
---

## Description
one-file-search refuses a shell read of a scratch file outside every repo, saying it cannot resolve a variable that the first line of the same command set to a literal path; a similar read of another scratch file passed later. Same family as KIT-T2343 (paths resolved without the earlier part of the command: cd, literal assignment)

kit-bug-shape: cap:bug:one-file-search-refuses-a-shell-read-of-a-scratc:6e5087c0
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
The search gate now expands every provable literal assignment before the segment (preceding_values), whatever stands between. Test: kit-shell hardening_share1 a_literal_assignment_names_the_file_read_later_whatever_stands_between (red first, on a for loop). The original command of the report was not found, so the loop shape is the reproduced one.

## History
- [2026-12-25 21:46] (created) bug — one-file-search refuses a shell read of a scratch file outside every repo, saying it cannot resolve a variable that the first line of the…
- [2026-12-25 23:03] (status) todo → review
