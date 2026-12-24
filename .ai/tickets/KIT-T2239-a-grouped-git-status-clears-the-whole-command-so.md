---
id: KIT-T2239
title: A grouped git status clears the whole command, so a hard reset after or beside it passes the discard gate (main only, not live)
type: regression
status: review
priority: critical
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T06:46:27Z
updated: 2026-12-24T07:42:56Z
regressed_from: KIT-T2233
causing_commit: 8025e2d9
---

## Description
Regression from commit 8025e2d9 (KIT-T2233), found by the automated security review of that commit and reproduced 2026-12-24. DO NOT PUBLISH main past 5cff44a2 until this is fixed: runtime 5cff44a2 (live at 00:50) refuses every shape below, main passes them.

Probe (judges text, runs no command): discardHits over segments, live runtime 5cff44a2 against main.

| Shell | Command | 5cff44a2 | main |
|---|---|---|---|
| powershell | `if (git status) { git reset --hard }` | refused | PASSES |
| powershell | `if (git status) { git restore src/a.rs }` | refused | PASSES |
| bash | `if (git status) then git reset --hard; fi` | refused | PASSES |
| powershell | `(git status).Count -gt (bash -c "git reset --hard").Count` | refused | PASSES |
| powershell | `(git status).Count -gt (pwsh -Command "git reset --hard").Count` | refused | PASSES |

Cause:
1. hooks/lib/git-discards.mjs:214, `hitsOfCall` returns no hits as soon as the first git word reads `status)`, so nothing after the closing parenthesis is judged. The old code refused the whole call as outside the allow-list.
2. hooks/lib/lead-command-walk.mjs:148, `withGroupHits` runs only `callHits` on a group body, and line 161 skips `runnerCommands` when the segment leads with git, so a runner inside a later group is never opened.

Expected: a closed `status` clears only itself. The text after each group's closer (past `{`, `then`, `do`) and every group body get the full walk, runner commands included, with the depth limit kept. `(git status).Count` alone still passes.

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] The five shapes and their neighbours are refused in both shells and by the quote-blind search, (git status).Count alone passes, and no line runtime 5cff44a2 refused passes except one refused only for its grouped status (grouped-discard 202 passed)

## Plan
1.

## Notes
Checked as possible duplicates and judged different work (--not-dup): KIT-T2233
### comment #1 [2026-12-24 06:47] @claude
CORRECTION 2026-12-24: runtime 2e3fd282 was published by another session while this ticket was being filed, so the regression is LIVE. The do-not-publish line above is overtaken: the fix is urgent and needs a publish as soon as it lands. 5cff44a2 stays the reference for the verdict comparison.

Fix: a grouped status is cleared only when the call is that read and nothing else; otherwise the allow-list refuses it as before. Group bodies and the text after each ) and { also get the walk, runner commands included (lead-command-walk.mjs); the quote-blind search cuts the raw text at ) and {. Against runtime 5cff44a2 over 2485 generated lines (7455 verdicts, both shells and quote-blind): 60 refused there pass now, each only a plain grouped status beside nothing or a payload that passes alone (git apply or patch of an absent file, git stash pop); 0 unexplained. Tests: grouped-discard 202 passed (46 failed before the change); patch-apply 77, wrapped 56, wrapped-runners 62, wrapped-copies 75, discard 44, discard-live 75, discard-sweeps 75, discard-sweeps-live 80, git-gaps 157 passed (first run cut at the time limit under three-way load with one failed check; alone 157 passed, 0 failed), stash-remedy and git-call-environment all pass.

## History
- [2026-12-24 06:46] (created) regression — A grouped git status clears the whole command, so a hard reset after or beside it passes the discard gate (main only, not live)
- [2026-12-24 06:47] (comment) @claude: CORRECTION 2026-12-24: runtime 2e3fd282 was published by another session while this ticket was being filed, so the regre (full comment #1 in ## Notes)
- [2026-12-24 07:33] (comment) criterion added: The five shapes and their neighbours are refused in both shells and by the quote-blind search, (git status).Count alone passes, and no line runtime 5cff44a2 refused passes except one refused only for its grouped status (grouped-discard 202 passed)
- [2026-12-24 07:39] (comment) ticked: The five shapes and their neighbours are refused in both shells and by the quote-blind search, (git status).Count alone passes, and no line runtime 5cff44a2 refused passes except one refused only for its grouped status (grouped-discard 202 passed)
- [2026-12-24 07:41] (landed) d3a6f331 A grouped git status clears only itself, never what follows it (implements KIT-T2239)
- [2026-12-24 07:42] (comment) @claude: (fixed) d3a6f331, published as runtime d3a6f331; the probe against the live runtime refuses the five shapes and passes (git status).Count
- [2026-12-24 07:42] (status) todo → review
