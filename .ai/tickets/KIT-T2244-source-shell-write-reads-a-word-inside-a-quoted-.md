---
id: KIT-T2244
title: source-shell-write reads a word inside a quoted PowerShell output string as a command: a line that ran robocopy between two build output…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T07:42:05Z
updated: 2026-12-24T08:10:23Z
---

## Description
source-shell-write reads a word inside a quoted PowerShell output string as a command: a line that ran robocopy between two build output folders and printed a message starting with the word copy (copy took {0:n0} s) was refused as a hand write of took/any.rs. Same family as KIT-T2234, which covered only node test-name patterns: a tool name counts as a command wherever it stands, even inside a quoted string that is only printed. Seen 2026-12-24, runtime after 2e3fd282

kit-bug-shape: cap:bug:source-shell-write-reads-a-word-inside-a-quoted-:27e5c35e
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] A printed PowerShell string opening with a tool word passes; the same string run, piped to an interpreter or holding a copying substitution stays refused (source-shell-gate-printed-strings 47 passed; discard, patch, git-gaps and wrapped tests passed)

## Plan
1.

## Notes
Cause: the write scan judges a tool name wherever it stands, and a ( anywhere in a PowerShell segment (here the -f argument) turns off the print exemption, so 'copy took {0:n0} s' read as a copy onto took/.

Change: hooks/lib/printed-strings.mjs blanks the content of a quoted string a PowerShell line provably only prints: a statement outside every bracket with no pipe or & on either side, either a bare string (alone or as the -f format) or Write-Output, Write-Host, echo, printf over strings. Bash is unchanged (echo and printf already pass there).

Still judged as before: a string inside ( ) or a { } block (for example if ($x) { 'copy failed' }), a parenthesised Write-Host ('copy {0}' -f $n), a line holding a comment, here-string, --%, typographic quote, function, filter or alias definition.

Tests: source-shell-gate-printed-strings 47 passed; 21 quick gate test files by name passed.

Handoff if not landed: uncommitted hooks/lib/printed-strings.mjs, hooks/source-shell-gate-printed-strings.test.mjs, hooks/lib/shell-write-scan.mjs, this ticket file. Slow tests: run-20261224074815-9hft (target/t2244-slow.txt). On exit 0 commit those paths citing KIT-T2244, push, publish, status review.
### comment #1 [2026-12-24 08:27] @claude
Security review of 569a50e9, probed as text 2026-12-24 (file not edited by this session). Two PowerShell shapes that runtime 5cff44a2 refused now pass the whole gate: (1) an assignment whose string sits on the next line, then iex of the variable: a newline is read as a statement end although the = leaves it open; (2) Set-Item alias:echo iex, then echo of the string: the alias drive is not in UNREAD. Small added exposure: the one-line form of (1) passes on 5cff44a2 as well. Suggested: return the line unchanged when it holds iex, invoke-expression or alias:, or when a line ends on an open operator. Probe: C:/Users/Chris Sparks/AppData/Local/Temp/kit-audit/probe-printed.mjs (argument: the kit root).

## History
- [2026-12-24 07:42] (created) bug — source-shell-write reads a word inside a quoted PowerShell output string as a command: a line that ran robocopy between two build output…
- [2026-12-24 08:10] (comment) criterion added: A printed PowerShell string opening with a tool word passes; the same string run, piped to an interpreter or holding a copying substitution stays refused (source-shell-gate-printed-strings 47 passed; discard, patch, git-gaps and wrapped tests passed)
- [2026-12-24 08:10] (comment) ticked: A printed PowerShell string opening with a tool word passes; the same string run, piped to an interpreter or holding a copying substitution stays refused (source-shell-gate-printed-strings 47 passed; discard, patch, git-gaps and wrapped tests passed)
- [2026-12-24 08:10] (status) todo → review
- [2026-12-24 08:11] (landed) 569a50e9 A string a PowerShell line only prints names no command (implements KIT-T2244)
- [2026-12-24 08:12] (landed) aab7e421 Record the landing on the ticket (implements KIT-T2244)
- [2026-12-24 08:27] (comment) @claude: Security review of 569a50e9, probed as text 2026-12-24 (file not edited by this session). Two PowerShell shapes that run (full comment #1 in ## Notes)
