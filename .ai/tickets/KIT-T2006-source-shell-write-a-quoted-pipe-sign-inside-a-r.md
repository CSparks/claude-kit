---
id: KIT-T2006
title: source-shell-write: a quoted pipe sign inside a reader's argument (a grep -E pattern such as FAIL or not ok joined by a pipe) beside an…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-16T23:02:25Z
updated: 2026-12-16T23:30:22Z
---

## Description
source-shell-write: a quoted pipe sign inside a reader's argument (a grep -E pattern such as FAIL or not ok joined by a pipe) beside an interpreter run in a for loop still reads as a stdin feed, and the blind write search refuses a redirect into target/; seen 2026-12-16 running hook test files in a loop. Residual of KIT-T1999, whose fix covers kit verb prose and a lone inline interpreter program only

kit-bug-shape: cap:bug:source-shell-write-a-quoted-pipe-sign-inside-a-r:27a45bf9
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Stopped 2026-12-16: another writer holds hooks/lib/inert-spans.mjs (uncommitted edits adding a third inert form, an interpreter running a script file on a line where nothing is fed). With that working tree the loop without a substitution already passes; the refused command still fails because echo carries a command substitution inside double quotes, which the lexer marks as unreadable, so the whole line falls to the closed path (target/t2006/probe.mjs). The remaining fix is the lexer or splitter reading a double-quoted substitution, to be taken once the other writer lands.

Landed: a substitution inside double quotes whose body is a plain reader program (name-character words and single-quoted text, no pipe, redirect, second quote, parenthesis, backtick, semicolon, newline or variable lead) no longer marks the line unreadable for the splitter and the inert-span reader; the incident line and loop lists such as code pass; the pipe, copy, redirect, heredoc and piped-interpreter shapes stay refused. Test: source-shell-gate-quoted-reader, 31 passed. The earlier note about waiting on another writer is superseded: that writer committed its work.

## History
- [2026-12-16 23:02] (created) bug — source-shell-write: a quoted pipe sign inside a reader's argument (a grep -E pattern such as FAIL or not ok joined by a pipe) beside an…
- [2026-12-16 23:10] (status) todo → doing
- [2026-12-16 23:11] (status) doing → todo
- [2026-12-16 23:30] (landed) 31864484 source-shell-write: a plain reader inside a substitution inside double quotes feeds nothing, so a loop that prints reade
- [2026-12-16 23:30] (status) todo → review
