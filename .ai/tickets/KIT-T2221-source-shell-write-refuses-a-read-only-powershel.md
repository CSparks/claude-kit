---
id: KIT-T2221
title: source-shell-write refuses a read-only PowerShell status check: the line held git status --short and git stash list, each piped to…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-23T23:43:47Z
updated: 2026-12-24T05:14:57Z
---

## Description
source-shell-write refuses a read-only PowerShell status check: the line held git status --short and git stash list, each piped to Measure-Object inside a double-quoted string subexpression, beside Get-CimInstance and Test-Path reads. The gate reported ambiguous quoting with the trigger "a git discard". git stash list discards nothing. Seen 2026-12-23 from a marblequest session

kit-bug-shape: cap:bug:source-shell-write-refuses-a-read-only-powershel:695f7015
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] A status line labelled git status: that counts stash entries passes in both shells; stash push and the discards counted beside it stay refused (source-shell-gate-status-label 52 passed; discard 44, discard-live 75, discard-sweeps 75, discard-sweeps-live 80 passed)

## Plan
1.

## Notes
Cause: not git stash list. The blind git search (hooks/lib/git-discards.mjs, discardsBlind) read the label inside the quoted string, "changed files in git status: ", as a call of the unknown subcommand "status:". A PowerShell line with a pipe and $( ) in a string reaches that search through code-fed-hits.mjs. Smallest refused form: Set-Location D:\dev\marblequest; "in git status: $((ls | Measure-Object).Count)". Second, smaller fault: (git stash list).Count and (git stash show).Count were refused because the ) stayed glued to the action word.

Change: a "status:" word is read as status only on a line whose every git word leads status or a stash list or show; list) and show) count as list and show. Before/after comparison over 12 git calls, 4 forms, both shells: the only verdicts that flipped from refused to passed are stash list and stash show.

Existing gaps, unchanged: (git checkout -- src/a.rs).Count, (git restore src/a.rs).Count and (git reset --hard).Count pass in both shells, before and after. stash pop, apply, drop, clear counted through a pipe pass, before and after (the module does not judge them).

Handoff (not committed, not pushed, not published):
- Uncommitted, this writer's: hooks/lib/git-discards.mjs, hooks/source-shell-gate-status-label.test.mjs.
- Passed: status-label 52/52, stash-remedy all, discard 44/44, discard-live 75/75.
- Still running when the writer ended: run-20261224045815-bhi5 (discard-sweeps, target/t2221-sweeps.txt) and run-20261224050136-of4n (discard-sweeps-live, target/t2221-sweeps-live.txt).
- Next, when both end with exit 0: git add and commit those two paths and this ticket file only (message citing KIT-T2221, with a -F file), push, npm run publish:runtime, then move the ticket to review.

## History
- [2026-12-23 23:43] (created) bug — source-shell-write refuses a read-only PowerShell status check: the line held git status --short and git stash list, each piped to…
- [2026-12-24 05:14] (comment) criterion added: A status line labelled git status: that counts stash entries passes in both shells; stash push and the discards counted beside it stay refused (source-shell-gate-status-label 52 passed; discard 44, discard-live 75, discard-sweeps 75, discard-sweeps-live 80 passed)
- [2026-12-24 05:14] (comment) ticked: A status line labelled git status: that counts stash entries passes in both shells; stash push and the discards counted beside it stay refused (source-shell-gate-status-label 52 passed; discard 44, discard-live 75, discard-sweeps 75, discard-sweeps-live 80 passed)
- [2026-12-24 05:14] (status) todo → review
- [2026-12-24 05:16] (landed) 5cff44a2 A status line labelled "git status:" counting stashes is read as the reads it runs (implements KIT-T2221)
