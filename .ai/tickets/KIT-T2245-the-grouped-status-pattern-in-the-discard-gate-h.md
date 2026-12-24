---
id: KIT-T2245
title: The grouped status pattern in the discard gate hangs on a run of closing parentheses, plus two narrower gaps in its block search
type: regression
status: review
priority: critical
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T07:46:22Z
updated: 2026-12-24T08:10:16Z
regressed_from: KIT-T2239
causing_commit: d3a6f331
---

## Description
Three findings of the automated security review of d3a6f331 (KIT-T2239), each probed 2026-12-24 as text on main and on runtime 5cff44a2. Probe: C:/Users/Chris Sparks/AppData/Local/Temp/kit-audit/probe-group2.mjs (argument: the kit root).

1. CONFIRMED, regression. CLOSED_STATUS in hooks/lib/git-discards.mjs backtracks exponentially on `status` + n closing parentheses + an invalid character. discardsBlind took 18 ms at 20 closers, 87 ms at 22 and 325 ms at 24; 5cff44a2 took 0 ms at each. About 35 closers would outlast a hook limit, and a hook that times out lets the command through. Fix: a pattern in which each `)` matches one way, or a linear scan.
2. CONFIRMED gap in the quote-blind search, not a regression. `if (echo "C:\dir\") { git reset --hard }` gives discardsBlind=false on main and on 5cff44a2, because printsOnly drops the piece before it is cut at `)` and `{`. The walker on main does refuse the line; whether the whole gate does is not checked. Fix: cut first, then apply printsOnly to each part.
3. PARTLY CONFIRMED, not a regression. blockTails in hooks/lib/lead-command-walk.mjs masks quotes with a regex that does not know a shell escape outside quotes. The walker misses `if (test \") then git reset --hard # "` (bash), the same with `\'`, and the PowerShell backtick form; discardsBlind catches all three. Whether the whole gate passes any of them is not checked. Fix: take block starts from lex(text, { shell, flat: true }), as groupBodies does.

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] Hostile runs of closers and blocks ahead of a hard reset are refused within the time limit; the escaped-quote and echo lines are refused by the walker, the whole gate and the quote-blind search; nothing runtime 5cff44a2 refused passes beyond the lone grouped status (grouped-discard 232 passed)

## Plan
1.

## Notes
Checked as possible duplicates and judged different work (--not-dup): KIT-T2239, KIT-T2233

Before, whole gate (shellSourceWrites) for the finding 2 and 3 lines, 5cff44a2 / d3a6f331: the echo C:\dir line passed / passed (real bypass: ambiguous quoting, quote-blind search dropped it); bash test-escaped-double-quote and escaped-single-quote lines passed / passed (real bypasses); bash git-status-escaped-quote passed / refused; the two PowerShell backtick lines refused / refused (no bypass, walker miss only). After: all six refused. Fix: CLOSED_STATUS matches each character one way; the quote-blind search cuts before setting printers aside; block starts come from the lexer. Other d3a6f331 patterns: the end-anchored closer trim and the cleanWord closer cut retried a long run from every position, replaced by one walk; one tail or body per closer made long lines quadratic (over 12 s at 5000), fixed by a shared reading budget of 1,000,000 characters across the parts of a segment and one body for stray closers. Timing at 5000 repeats, whole gate: 0.1 to 6.9 s; the slowest shapes (unclosed groups, escaped quotes) took 5.6 to 5.9 s on 5cff44a2 too. Matrix against 5cff44a2: 2485 lines, 0 unexplained newly passing. Tests: grouped-discard 232 passed (11 failed before the fix); git-gaps 157 (run alone), patch-apply 77, wrapped 56, wrapped-runners 62, wrapped-copies 75, discard 44, discard-live 75, discard-sweeps 75, discard-sweeps-live 80, stash-remedy and git-call-environment all pass.

## History
- [2026-12-24 07:46] (created) regression — The grouped status pattern in the discard gate hangs on a run of closing parentheses, plus two narrower gaps in its block search
- [2026-12-24 08:08] (comment) criterion added: Hostile runs of closers and blocks ahead of a hard reset are refused within the time limit; the escaped-quote and echo lines are refused by the walker, the whole gate and the quote-blind search; nothing runtime 5cff44a2 refused passes beyond the lone grouped status (grouped-discard 232 passed)
- [2026-12-24 08:08] (comment) ticked: Hostile runs of closers and blocks ahead of a hard reset are refused within the time limit; the escaped-quote and echo lines are refused by the walker, the whole gate and the quote-blind search; nothing runtime 5cff44a2 refused passes beyond the lone grouped status (grouped-discard 232 passed)
- [2026-12-24 08:09] (landed) a1390a20 The discard gate reads long runs of closers in bounded time (implements KIT-T2245)
- [2026-12-24 08:10] (comment) @claude: (fixed) a1390a20, published as runtime a1390a20; probe-group, probe-group2 and the whole-gate probe against the live runtime refuse every line
- [2026-12-24 08:10] (status) todo → review
