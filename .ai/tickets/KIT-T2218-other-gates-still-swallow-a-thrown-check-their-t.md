---
id: KIT-T2218
title: other gates still swallow a thrown check: their top-level catches pass the call with no message (only commit-gate reports it)
type: bug
status: review
priority: high
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-23T22:20:29Z
updated: 2026-12-24T03:21:53Z
---

## Description
<!-- what and why — fill in via Edit -->

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Checked as possible duplicates and judged different work (--not-dup): KIT-T2217
### comment #1 [2026-12-23 22:23] @claude
Same fix applies: call checkFault from hooks/lib/check-fault.mjs in each top-level catch (top-level await or an async main). Files: asked, bare-id, claims-release, closing-reply, decision, dispatch-guard, hand-write-detect, holder-beat, idle-stop, ids-described, kit-bug-dispatch, legacy-freeze, license-guard, prose-ask, python-stdin, query-gate, question-brief, question-bundle, question-gates, question-grounded, question-standalone, question-wait, quiet-hours, reask, registry-guard, request-gate, source-shell, speaker-names, store-shell, successor, tree-delete, upstream, workspace-crate-guard, worktree-guard. pre-write writes 'failing open', so a ticket is filed, but the agent is not told. Stop-event gates cannot use PreToolUse additionalContext: the helper needs an event argument for them. No single fix covers them: the shared launcher never sees a caught error.
### comment #2 [2026-12-24 03:21] @claude
Every hook entry file's swallow-and-pass catch now reports through checkFault (skipped check named to the agent, one ticket per gate and check, nothing new blocks; stop-time faults reach the next prompt). The quiet catches left are listed with reasons in hooks/check-fault-swallow.test.mjs, which fails on a new one. Scope: hook entry files; helpers under hooks/lib are not covered.

## History
- [2026-12-23 22:20] (created) bug — other gates still swallow a thrown check: their top-level catches pass the call with no message (only commit-gate reports it)
- [2026-12-23 22:23] (comment) @claude: Same fix applies: call checkFault from hooks/lib/check-fault.mjs in each top-level catch (top-level await or an async ma (full comment #1 in ## Notes)
- [2026-12-24 03:21] (comment) @claude: Every hook entry file's swallow-and-pass catch now reports through checkFault (skipped check named to the agent, one tic (full comment #2 in ## Notes)
- [2026-12-24 03:21] (status) todo → review
