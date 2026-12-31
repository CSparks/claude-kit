---
id: KIT-T2664
title: builds gate reads quoted text: a t notes call whose prose names the result command and a run that has not ended is refused with 'Write…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-31T16:06:40Z
updated: 2026-12-31T17:33:30Z
---

## Description
builds gate reads quoted text: a t notes call whose prose names the result command and a run that has not ended is refused with 'Write your handoff naming it', though that call IS the handoff. Root cause: the check matches the command text inside quoted arguments. Fix: match only an executed builds command.

kit-bug-shape: cap:bug:builds-gate-reads-quoted-text-a-t-notes-call-who:e8099d81
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Built 2026-12-31. The check now counts only an ask that a shell runs (hook-wait-poll/src/run_asks.rs): each segment of the command is searched with its quoted words left out, and the body of a quoted heredoc given to a tool that takes text as data is left out. What still counts as run: any text whose quoting cannot be read, text piped into a shell, a here-string, the argument of bash -c, sh -c, eval, powershell -Command, cmd /c and watch, and substitutions in double quotes. Tests: hook-wait-poll/tests/run_asks.rs, 7 shapes that only name the command (double and single quotes, several lines, heredoc, commit message) and 21 that run it. Not covered: a script file written with the command in it and run in the same call.

Correction: a script written and run in the same call and a quoted variable count as run too; 23 shapes that run it. Text beside a here-string, a pipe into a shell, or a line that opens with watch, cmd, bash or source is therefore still refused when it names the command.

## History
- [2026-12-31 16:06] (created) bug — builds gate reads quoted text: a t notes call whose prose names the result command and a run that has not ended is refused with 'Write…
- [2026-12-31 17:16] (landed) 182b55b8 Text that only names the command for a run's result is no ask for it (implements KIT-T2664)
- [2026-12-31 17:33] (status) todo → review
