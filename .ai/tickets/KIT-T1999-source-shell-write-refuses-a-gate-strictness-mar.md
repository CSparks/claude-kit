---
id: KIT-T1999
title: source-shell-write refuses a gate-strictness mark call whose quoted note text holds a greater-than sign: the gate reads plain argument…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-16T19:59:05Z
updated: 2026-12-16T23:00:12Z
---

## Description
source-shell-write refuses a gate-strictness mark call whose quoted note text holds a greater-than sign: the gate reads plain argument prose as interpreter code and the sign as a redirect, so recording a strict-gate block is itself blocked

kit-bug-shape: cap:bug:source-shell-write-refuses-a-gate-strictness-mar:e520c89f
first seen in pits-compression. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Root cause: feedsCode in hooks/lib/code-fed-hits.mjs tested the feed characters (less-than, pipe) and the interpreter-name pattern on raw text with quoting ignored. A less-than inside inline Python code, or the word python inside a quoted note beside a real pipe, counted as a stdin feed; splitHeredocs then found an interpreter mention placed in no feed, set exact false and pipedCode true, and the blind write search took the quoted greater-than sign as a write. A replay of all 13 ambiguous-quoting refusals in the pits-compression transcripts of 2026-12-16 showed the gate-strictness note, the same note under t notes and three read-only inline reads on that path. Fix: hooks/lib/inert-spans.mjs proves from the lexer words two kinds of text that feed nothing, the quoted arguments of a bare kit verb and the command word plus inline program of an interpreter that leads its own segment (not fed, code not shell-capable), each only when the segment output goes nowhere or only through reader programs; feedsCode blanks those spans before its two raw tests and splitHeredocs counts them as placed. PowerShell lines and lines the lexer marks get none. gate-strictness joins KIT_TOOL. The reader list moved from shell-write-scan.mjs into inert-spans.mjs. Tests: hooks/source-shell-gate-quoted-feed.test.mjs failed 6 before, passed 17 after; hooks/source-shell-gate.test.mjs 168 passed; feed-closed 32, code-fed-closed 54, inert-brackets 58, inert-grammar 59, quoted-code 18, kit-prose 54, data-prose 6, heredoc-code 68, written-script 50, substitution-code 28, env-led-code 26, unread-forms 23, escapes 11, chained 16, incomplete 9, ambiguity-message 12, node-args 82, wrapped-runners-pass 48, powershell-params 16 all passed. Residual, unchanged: a grep pattern holding a pipe beside an interpreter in a loop still reads as a feed; git commit -m prose is not treated as kit prose since git runs code through other arguments.

## History
- [2026-12-16 19:59] (created) bug — source-shell-write refuses a gate-strictness mark call whose quoted note text holds a greater-than sign: the gate reads plain argument…
- [2026-12-16 21:51] (status) todo → doing
- [2026-12-16 23:00] (landed) 2d441c01 source-shell-write: a < or | or interpreter name inside a kit verb's quoted note or a lone python -c program is no stdin
- [2026-12-16 23:00] (status) doing → review
