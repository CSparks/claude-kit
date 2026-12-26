---
id: KIT-T2365
title: source-shell-write (KIT-T706) refused a commit of 8 files as 'changed since a shell call the hand-write check could not finish' although…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T01:45:02Z
updated: 2026-12-26T02:53:48Z
---

## Description
source-shell-write (KIT-T706) refused a commit of 8 files as 'changed since a shell call the hand-write check could not finish' although the agent (RDG-T228, road-generator, subagent a85e3d04dae53ecad) wrote them only with Edit and Write; the block names no shell call, and re-saving needed two no-change Edits per file (trailing-space edits are stripped to a no-op). Root cause unknown: the unfinished hand-write check marks files changed in a window it did not see.

kit-bug-shape: cap:bug:source-shell-write-kit-t706-refused-a-commit-of-:fe6cad59
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed in 8d6df32e and cb7417b4, later reshaped by KIT-T2366: a snapshot that cannot be compared finds only source changed during the call. Tests: kit-store hand_writes::files_older_than_a_call_that_cannot_be_compared_are_not_its_findings, a_call_that_cannot_be_compared_finds_nothing_in_a_file_left_as_a_tool_wrote_it (9 pass).

## History
- [2026-12-26 01:45] (created) bug — source-shell-write (KIT-T706) refused a commit of 8 files as 'changed since a shell call the hand-write check could not finish' although…
- [2026-12-26 01:53] (landed) 8d6df32e A shell call that could not be compared finds nothing by itself (implements KIT-T2365, KIT-T2354, KIT-T2363)
- [2026-12-26 02:01] (landed) cb7417b4 A backdated save or different staged bytes keep an unjudged path held (implements KIT-T2365)
- [2026-12-26 02:53] (status) todo → review
