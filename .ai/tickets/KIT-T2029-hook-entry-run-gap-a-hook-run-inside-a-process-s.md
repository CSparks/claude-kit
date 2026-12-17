---
id: KIT-T2029
title: hook-entry-run gap: a hook run inside a process substitution (the less-than-paren and greater-than-paren forms, bare or nested in a…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T19:02:48Z
updated: 2026-12-17T19:11:42Z
---

## Description
hook-entry-run gap: a hook run inside a process substitution (the less-than-paren and greater-than-paren forms, bare or nested in a dollar-paren substitution) is not refused; shell-substitutions.mjs reads only the dollar-paren and backtick forms; probe: cat of a process substitution that feeds agent-roster.mjs a payload passes runsHookEntry

kit-bug-shape: cap:bug:hook-entry-run-gap-a-hook-run-inside-a-process-s:d203471e
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed: shell-substitutions reads the process substitution forms (less-than-paren and greater-than-paren), bare only and outside PowerShell (inside double quotes bash keeps them as text), and the hook-entry check judges their bodies like a dollar-paren body, nested ones too. Census of two weeks of transcripts: 63,567 shell commands, 6 judged to run a hook, the same 6 as before, none added. Kit scripts check: 967 judged, 0 refused.

## History
- [2026-12-17 19:02] (created) bug — hook-entry-run gap: a hook run inside a process substitution (the less-than-paren and greater-than-paren forms, bare or nested in a…
- [2026-12-17 19:06] (status) todo → doing
- [2026-12-17 19:11] (status) doing → review
