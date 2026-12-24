---
id: KIT-T2234
title: source-shell-gate blocks a read-only node --test call: an alternation in a quoted --test-name-pattern holding the word copy is read as a…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T05:14:02Z
updated: 2026-12-24T06:36:07Z
---

## Description
source-shell-gate blocks a read-only node --test call: an alternation in a quoted --test-name-pattern holding the word copy is read as a shell copy that writes a source file (target printed as runner|cannot/any.rs); root cause: a pipe character inside double quotes is treated as a command separator

kit-bug-shape: cap:bug:source-shell-gate-blocks-a-read-only-node-test-c:3ed1fcc3
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] A tool word inside a quoted node test-name pattern passes; a real copy or redirect onto a source file stays refused (source-shell-gate-test-pattern 22 passed)

## Plan
1.

## Notes
Cause: not the pipe inside the quotes (the segment does not split there). hooks/lib/shell-write-scan.mjs judges a write tool wherever its name appears as a word, quoted arguments included, so copy in the pattern read as a copy command. Smallest refused form: node --test-name-pattern="copy runner" a.mjs

Change: hooks/lib/test-pattern-mask.mjs blanks the quoted value of --test-name-pattern and --test-skip-pattern among node's own options before the scan. Still judged: a value holding $( or a backtick, the same words after the script file, any other option or program.

Tests: source-shell-gate-test-pattern 22 passed.

## History
- [2026-12-24 05:14] (created) bug — source-shell-gate blocks a read-only node --test call: an alternation in a quoted --test-name-pattern holding the word copy is read as a…
- [2026-12-24 06:35] (comment) criterion added: A tool word inside a quoted node test-name pattern passes; a real copy or redirect onto a source file stays refused (source-shell-gate-test-pattern 22 passed)
- [2026-12-24 06:36] (comment) ticked: A tool word inside a quoted node test-name pattern passes; a real copy or redirect onto a source file stays refused (source-shell-gate-test-pattern 22 passed)
- [2026-12-24 06:36] (status) todo → review
- [2026-12-24 06:42] (landed) 2e3fd282 A tool word in a node test-name pattern is no command (implements KIT-T2234)
