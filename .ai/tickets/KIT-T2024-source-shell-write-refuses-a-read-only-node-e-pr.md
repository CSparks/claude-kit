---
id: KIT-T2024
title: source-shell-write refuses a read-only node -e program that prints a string length: a dynamic import with an arrow function (then(m =>…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T18:23:24Z
updated: 2026-12-17T18:39:40Z
---

## Description
source-shell-write refuses a read-only node -e program that prints a string length: a dynamic import with an arrow function (then(m => console.log(...))) inside double quotes is read as code piped into an interpreter and the arrow's greater-than sign as a write word, so the gate names ambiguous quoting on a line that writes nothing

kit-bug-shape: cap:bug:source-shell-write-refuses-a-read-only-node-e-pr:01c918df
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] A read-only inline node or python program that can load code, on a line where nothing is fed and every pipe ends in a reader (or tr), is judged as shell text exactly as without those pipes: the refused import-and-print line passes
- [x] Real writes (inline import or require of fs, python open write, a print redirected onto a source file) still name the file; fed, grouped, substituted and second-interpreter forms stay refused (hooks/source-shell-gate-inline-unfed.test.mjs, 19 passed; ten neighbouring gate tests pass)

## Plan
1.

## Notes
Cause: the node word of an inline program that can load code (import( is in the shell-capable denylist) was never placed by inertSpans, so splitHeredocs counted it a loose interpreter mention and set pipedCode whenever a reader pipe stood elsewhere in the line; the blind write-word scan then read the arrow's greater-than sign as a redirect (ambiguous quoting). The same program with no pipe before it passed, so a reader pipe changed the verdict of an independent command. Fix: inertSpans places the command word alone of such a program when the whole line feeds nothing (no pipe into a non-reader, heredoc, input redirect, group or substitution); the line is then scanned as shell text, the baseline without the pipes. tr joins cut as a pipe filter. Not proven inert by provenInert (dynamic import is outside its grammar) and not required to be: nothing feeds the program, so it is argument text the normal scan reads. Tests: hooks/source-shell-gate-inline-unfed.test.mjs (19) plus script-loop 30, quoted-reader 31, script-run 19, quoted-code 18, code-fed-closed 54, feed-closed 32, quoted-feed 17, heredoc-code 68, unread-forms 23.

CORRECTION to the first fix (6220f1dd, which placed an unfed shell-capable program's command word and added tr as a pipe filter): reverted in the follow-up. An old-versus-new probe (old = hooks and scripts at b8e638e2 under target/t2024-old) showed that fix flipped refused lines to pass that were not literal imports, so it departed from the rule that only a proven-inert program may pass. Final fix: SHELL_CAPABLE now treats import('literal') like the require('literal') it already exempted (a named module or file, as a script run is), so the program is placed as any non-capable inline program. Differential against b8e638e2 over 40 shapes: flips from refused to pass only for programs whose only capable word was a literal import; every call that reaches a shell (execSync, spawn, eval, a computed import or require, tee, redirect in a string) is unchanged, and every flip is parity with the same program written with require('literal'), which passed before (including argv-path writes, which the inert grammar already accepts by design). The earlier heredoc and < cases pass at b8e638e2 as well (not a regression). tr is not added: a loosening after a too-strict block goes to Chris first; the block that stopped a pipe into tr is recorded with gate-strictness.

## History
- [2026-12-17 18:23] (created) bug — source-shell-write refuses a read-only node -e program that prints a string length: a dynamic import with an arrow function (then(m =>…
- [2026-12-17 18:36] (comment) criterion added: A read-only inline node or python program that can load code, on a line where nothing is fed and every pipe ends in a reader (or tr), is judged as shell text exactly as without those pipes: the refused import-and-print line passes
- [2026-12-17 18:36] (comment) criterion added: Real writes (inline import or require of fs, python open write, a print redirected onto a source file) still name the file; fed, grouped, substituted and second-interpreter forms stay refused (hooks/source-shell-gate-inline-unfed.test.mjs, 19 passed; ten neighbouring gate tests pass)
- [2026-12-17 18:37] (comment) ticked: A read-only inline node or python program that can load code, on a line where nothing is fed and every pipe ends in a reader (or tr), is judged as shell text exactly as without those pipes: the refused import-and-print line passes
- [2026-12-17 18:37] (comment) ticked: Real writes (inline import or require of fs, python open write, a print redirected onto a source file) still name the file; fed, grouped, substituted and second-interpreter forms stay refused (hooks/source-shell-gate-inline-unfed.test.mjs, 19 passed; ten neighbouring gate tests pass)
- [2026-12-17 18:38] (landed) 6220f1dd source-shell-write: a read-only inline node or python program that can load code passes beside reader pipes elsewhere on
- [2026-12-17 18:39] (status) todo → review
