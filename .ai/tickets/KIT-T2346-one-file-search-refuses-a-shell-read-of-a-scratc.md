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
updated: 2026-12-25T23:41:17Z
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

CORRECTION: the preceding_values change in f3ebe9c1 was withdrawn (it trusted a first assignment that a later part may change, or that may never run); it was never published. The false alarm is NOT fixed. The reported command was not found in the transcripts. Likely but unconfirmed cause: a program outside SAFE_COMMANDS (sed, sort, awk) makes the whole line untrusted; widening that list is shared with the write and commit gates and needs its own change with the JS mirror.

CORRECTION to the earlier note: the cause is confirmed from agent a7ca473ba41a89c6e's refused call: a program off the safe list (python) later in the line left the first-line literal unresolved for the whole line. Fixed without widening the list: the search gate trusts a value for a segment when that segment and all before it leave variables alone. Limit: the reading command itself must be on the list, so sed, awk and Get-Content through a variable still refuse. Tests: hardening_share1, hook-query-gate cd_paths (the reported line verbatim), hook-commit-gate tests pass.

## History
- [2026-12-25 21:46] (created) bug — one-file-search refuses a shell read of a scratch file outside every repo, saying it cannot resolve a variable that the first line of the…
- [2026-12-25 23:03] (status) todo → review
- [2026-12-25 23:03] (landed) f3ebe9c1 The search gate reads a path through an earlier cd or literal assignment (implements KIT-T2343, KIT-T2346)
- [2026-12-25 23:19] (status) review → todo
- [2026-12-25 23:19] (comment) remaining after 1 landed commit(s): the refused read of a scratch file named through a first-line variable: find the real command, then decide on SAFE_COMMANDS
- [2026-12-25 23:41] (status) todo → review
