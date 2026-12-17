---
id: KIT-T2045
title: hook-entry-run: the quote-aware substitution end finder (hooks/lib/shell-substitutions.mjs, 22b3f327) still misreads constructs it does…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T20:50:29Z
updated: 2026-12-17T20:50:29Z
---

## Description
hook-entry-run: the quote-aware substitution end finder (hooks/lib/shell-substitutions.mjs, 22b3f327) still misreads constructs it does not model: a dollar-quoted string with an escaped quote, a case statement with an unmatched parenthesis, a comment, a heredoc body, a double-parenthesis arithmetic form, so an unreadable substitution can be read as ended early; make it return unreadable (refuse) on any construct it does not fully model, and re-check the outer text with a cut-out substitution removed (automated security review 2026-12-17, second round, two high)

kit-bug-shape: cap:bug:hook-entry-run-the-quote-aware-substitution-end-:44d36ab7
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] A construct the substitution reader does not model makes the line unreadable and refused, by an explicit allowlist, with the outer text re-read

## Plan
1.

## Notes
Why the class is closed: the reader no longer tries to understand arbitrary shell. It has an explicit allowlist of what it models (plain words, single and double quotes, backslash escapes, nested $( and backticks, a simple ${name}, balanced bare parentheses). Every other construct inside a substitution returns unreadable (-1), so a construct it does not model can never be read as ended early; a new shell feature is unreadable by default instead of misread. The outer text with each substitution cut out is read by the same rules (open quote, stray or unclosed parenthesis, $', <<, word-start # comment => unreadable). runsHookEntry returns true for an unreadable line. Test: hooks/shell-substitutions-unmodeled.test.mjs, table-driven (dollar-quoted with escaped quote, case with unmatched paren, comment, heredoc, here-string, arithmetic forms, [[, ${x:-}, PowerShell here-string and block comment, outer-text forms; readable lines pass); shell-substitutions-quoted, hook-entry-run, shell-copy-target-substitution, source-shell-gate-substitution-code pass. Tightens only: a subagent command that holds a heredoc, a comment, arithmetic or a case form is now refused by hook-entry-run as unreadable (use a -F file or a scratch script); it may be excluded per path with the check id hook-entry-run.

## History
- [2026-12-17 20:50] (created) bug — hook-entry-run: the quote-aware substitution end finder (hooks/lib/shell-substitutions.mjs, 22b3f327) still misreads constructs it does…
- [2026-12-17 20:57] (comment) criterion added: A construct the substitution reader does not model makes the line unreadable and refused, by an explicit allowlist, with the outer text re-read
- [2026-12-17 20:57] (comment) ticked: A construct the substitution reader does not model makes the line unreadable and refused, by an explicit allowlist, with the outer text re-read
