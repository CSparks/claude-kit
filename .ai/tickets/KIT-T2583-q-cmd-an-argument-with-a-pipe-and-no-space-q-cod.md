---
id: KIT-T2583
title: q.cmd: an argument with a pipe and no space, q code '(a)|b' typed in PowerShell, ends in: 'b' is not recognized as an internal or external…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T18:11:46Z
updated: 2026-12-29T18:11:46Z
---

## Description
q.cmd: an argument with a pipe and no space, q code '(a)|b' typed in PowerShell, ends in: 'b' is not recognized as an internal or external command. PowerShell passes it to a .cmd without quotes and cmd.exe reads the pipe. The launcher before 3a737e07 does the same, so do the other .cmd launchers. sh and cmd.exe with quotes are right.

kit-bug-shape: cap:bug:q-cmd-an-argument-with-a-pipe-and-no-space-q-cod:be6f34e0
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-29 18:11] (created) bug — q.cmd: an argument with a pipe and no space, q code '(a)|b' typed in PowerShell, ends in: 'b' is not recognized as an internal or external…
- [2026-12-29 18:21] (comment) @claude: bin/q.ps1, which PowerShell runs before q.cmd, hands the words on unchanged; cases in scripts/bin-runtime.test.mjs. t.cm (full comment #1 in ## Notes)
### comment #1 [2026-12-29 18:21] @claude
bin/q.ps1, which PowerShell runs before q.cmd, hands the words on unchanged; cases in scripts/bin-runtime.test.mjs. t.cmd, cap.cmd and the other launchers keep the fault until their own program lands. On a PC whose PowerShell refuses scripts, q.ps1 does not run and q must be typed q.cmd.
