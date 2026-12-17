---
id: KIT-T2041
title: hook-entry-run: the substitution end finder in hooks/lib/shell-substitutions.mjs counts parentheses without reading quotes, so a quoted…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T20:19:23Z
updated: 2026-12-17T20:19:23Z
---

## Description
hook-entry-run: the substitution end finder in hooks/lib/shell-substitutions.mjs counts parentheses without reading quotes, so a quoted parenthesis inside a command substitution ends it early and the rest is read as outside text; make it quote-aware and refuse (fail closed) when the end of a substitution cannot be found (automated security review 2026-12-17, medium; the file was changed by the kit agent, not this session)

kit-bug-shape: cap:bug:hook-entry-run-the-substitution-end-finder-in-ho:70793a5f
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] A quoted parenthesis inside a substitution no longer closes it early; a substitution that cannot be read exactly refuses the line (runsHookEntry true)

## Plan
1.

## Notes
Fix: hooks/lib/shell-substitutions.mjs reads quotes, escapes, nested $( and backticks when finding a substitution end; substitutions() sets .unreadable for one that cannot be closed; hooks/lib/hook-entries.mjs runsHookEntry returns true then. Test hooks/shell-substitutions-quoted.test.mjs (quoted paren in single, double, backslash, nested, backtick, process-substitution and PowerShell forms; unbalanced and unclosed-quote forms refused; readable lines pass). hook-entry-run, shell-copy-target-substitution, source-shell-gate-substitution-code pass. Loosens nothing; tightens: a line with an unclosed substitution or lone backtick is now refused by hook-entry-run. Known residual, not in scope: a heredoc body is scanned as shell text, so an apostrophe in it can open a quote that hides a later real substitution.

## History
- [2026-12-17 20:19] (created) bug — hook-entry-run: the substitution end finder in hooks/lib/shell-substitutions.mjs counts parentheses without reading quotes, so a quoted…
- [2026-12-17 20:47] (comment) criterion added: A quoted parenthesis inside a substitution no longer closes it early; a substitution that cannot be read exactly refuses the line (runsHookEntry true)
- [2026-12-17 20:47] (comment) ticked: A quoted parenthesis inside a substitution no longer closes it early; a substitution that cannot be read exactly refuses the line (runsHookEntry true)
