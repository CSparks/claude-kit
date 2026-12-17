---
id: KIT-T2029
title: hook-entry-run gap: a hook run inside a process substitution (the less-than-paren and greater-than-paren forms, bare or nested in a…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T19:02:48Z
updated: 2026-12-17T19:02:48Z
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

## History
- [2026-12-17 19:02] (created) bug — hook-entry-run gap: a hook run inside a process substitution (the less-than-paren and greater-than-paren forms, bare or nested in a…
