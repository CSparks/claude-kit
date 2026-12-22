---
id: KIT-T2153
title: claims-release-gate (hook-entry-run) refused 'timeout 170 node hooks/restore-tree-gates.test.mjs 2>&1 | grep ...', a test file run by…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-22T15:23:42Z
updated: 2026-12-22T15:23:42Z
---

## Description
claims-release-gate (hook-entry-run) refused 'timeout 170 node hooks/restore-tree-gates.test.mjs 2>&1 | grep ...', a test file run by name, which its own block text allows; the same test passed as 'node <path> > file 2>&1'

kit-bug-shape: cap:bug:claims-release-gate-hook-entry-run-refused-timeo:51a36618
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause, checked against runsHookEntry: the refused lines carried "${PIPESTATUS[0]}". lib/shell-substitutions.mjs models only a simple ${name}, so an array subscript makes the whole line unreadable and an unreadable line is refused. The test file name, timeout, cd, a grep pipe and a redirect all pass, so the form the block message promises already works and this ticket title is wrong. Not fixed: passing ${NAME[digits]} loosens a fail-closed reader that shell-copy-target.mjs also uses, which needs Chris. The message also says the command runs a hook when the real reason is that it could not be read. Workaround: end with echo "exit=$?". hook-entry-run.test.mjs now pins the promised forms.

Block message corrected on the coordinator order: a line refused only because it cannot be read now says so, names the part and gives echo "exit=$?". The reader accepts exactly what it did. Passing ${NAME[digits]} remains undecided, for Chris.

## History
- [2026-12-22 15:23] (created) bug — claims-release-gate (hook-entry-run) refused 'timeout 170 node hooks/restore-tree-gates.test.mjs 2>&1 | grep ...', a test file run by…
