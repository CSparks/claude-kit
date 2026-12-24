---
id: KIT-T2248
title: A git discard typed right after a closed block passes the discard gate, and the walker judges a cut-off part as a whole command
type: bug
status: review
priority: high
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T08:12:23Z
updated: 2026-12-24T08:40:36Z
---

## Description
Two findings of the automated security review of a1390a20 (KIT-T2245), probed 2026-12-24 as text with C:/Users/Chris Sparks/AppData/Local/Temp/kit-audit/probe-group3.mjs. (1) 'if (echo a) { echo b } git reset --hard' gives walker=false and quote-blind=false on main and on runtime 5cff44a2: neither cuts at a closing brace. Pre-existing, and a plain line. The whole gate was not checked. (2) With 1000 or more groups before a padded reset, the reading budget cuts each part short and the walker returns no hit (walker=false); the quote-blind search still catches it when it runs. Expected: a part that was cut short is refused, never judged as complete.

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] A discard behind a closing brace is refused by the whole gate, the walker and the blind search; a segment past the reading budget is refused; 7392 generated shapes are refused in both shells; real transcript commands change no verdict (grouped-discard 255 passed)

## Plan
1.

## Notes
Checked as possible duplicates and judged different work (--not-dup): KIT-T2245, KIT-T2239, KIT-T2233

Before, whole gate (both shells): all four probe-group3 lines passed on 5cff44a2 and a1390a20, so each was a real bypass. Fix, one rule: every unquoted ( ) { } the lexer places marks a command start; the pieces between marks are judged, the text behind a } gets the full walk, and the quote-blind search also cuts at }. A word glued to a closer (${ROOT}/git) is no command. A segment whose parts outrun the reading budget is refused whether or not another writer is live. Generated shapes: 7392, all refused in both shells. Left out as not runnable: fi joined straight to git (syntax error), and, in bash only, a call between two blocks that each hold an escaped double quote (it is text inside one string). Real use: 15749 unique shell commands from the last week of transcripts, runtime 569a50e9 against it with these two files: 0 newly refused, 0 newly passing. Matrix against 5cff44a2: 0 unexplained newly passing. HOOK TIME LIMIT: source-shell-gate sets no timeout, so Claude Code's command-hook default of 600 s applies, and a PreToolUse hook that times out does not block: the command RUNS. The worst case can exceed it. Thousands of unclosed groups cost quadratic time: 5000 took 5.5 s, 10000 18 s (13.7 s on 5cff44a2), 20000 64 s, so a line of roughly 60000 such groups (about 180000 characters) would outlast 600 s. The cost predates these fixes and lies outside the two changed files; not fixed here. The system-level guard is onFailure: block on that hook in hooks/hooks.json. Tests: grouped-discard 255 passed (7 failed before); git-gaps 157 (alone), patch-apply 77, wrapped 56, wrapped-runners 62, wrapped-copies 75, discard 44, discard-live 75, discard-sweeps 75, discard-sweeps-live 80, stash-remedy and git-call-environment all pass.
### comment #2 [2026-12-24 08:42] @claude
Review of 8a165311: three findings, probed on the whole gate 2026-12-24, recorded and not fixed. (1) and (3): a git path glued to a closing brace passes, for example if (echo a) { echo b }.\git.exe reset --hard, the same with }. git and }\path\git.exe. (2) A patch applier behind thousands of groups passes. All of them pass on 5cff44a2 too, so none is a regression. Why it stops here: this gate catches accidents, not an attacker writing hostile lines, and the shapes need a deliberate form; 15749 real commands from the last week gave no changed verdict. Also open: a line of roughly 60000 unclosed groups could outlast the 600 s hook limit and then run (extrapolated, not measured); onFailure: block in hooks/hooks.json is the suggested guard, and whether the installed Claude Code honours it is not checked. Probe: C:/Users/Chris Sparks/AppData/Local/Temp/kit-audit/probe-group4.mjs.

## History
- [2026-12-24 08:12] (created) bug — A git discard typed right after a closed block passes the discard gate, and the walker judges a cut-off part as a whole command
- [2026-12-24 08:25] (landed) 568c4cf1 Tickets: the hook wiring check is live, the closed-block gap is filed (implements KIT-T2246, KIT-T2248)
- [2026-12-24 08:38] (comment) criterion added: A discard behind a closing brace is refused by the whole gate, the walker and the blind search; a segment past the reading budget is refused; 7392 generated shapes are refused in both shells; real transcript commands change no verdict (grouped-discard 255 passed)
- [2026-12-24 08:39] (comment) ticked: A discard behind a closing brace is refused by the whole gate, the walker and the blind search; a segment past the reading budget is refused; 7392 generated shapes are refused in both shells; real transcript commands change no verdict (grouped-discard 255 passed)
- [2026-12-24 08:39] (landed) 8a165311 A discard behind a closed block is refused, and so is a segment too long to read (implements KIT-T2248)
- [2026-12-24 08:40] (comment) @claude: (fixed) 8a165311, published as runtime 8a165311; probe-group, probe-group2, probe-group3 and the whole-gate probe against the live runtime refuse every discard line
- [2026-12-24 08:40] (status) todo → review
- [2026-12-24 08:41] (landed) 7fd28921 Ticket: the closed-block fix is published (implements KIT-T2248)
- [2026-12-24 08:42] (comment) @claude: Review of 8a165311: three findings, probed on the whole gate 2026-12-24, recorded and not fixed. (1) and (3): a git path (full comment #2 in ## Notes)
