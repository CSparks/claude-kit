---
id: KIT-T1954
title: Replace the hand-write gate's per-call snapshots, inert-command allowlist, Codex excuse and timeout launcher with ONE commit-time check:…
type: feature
status: todo
priority: medium
milestone:
labels: [kit-feature]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-15T08:34:00Z
updated: 2026-12-15T08:34:00Z
---

## Description
Replace the hand-write gate's per-call snapshots, inert-command allowlist, Codex excuse and timeout launcher with ONE commit-time check: each staged source file's content must equal the content of its last confirmed Edit/Write in the accepted-writes ledger. Why: analyst diagnosis 2026-12-15 found 9 of 17 security-review findings are real defects, all in that machinery, and a shell-text allowlist can never match what the shell runs, so each fix gives the next review new surface (8 gate commits: +857/-291 lines). Cost: formatter/merge/restore rewrites need a re-save or generator rule; the per-call block message is lost. PARKED for Chris's decision in the morning (gate redesign)

kit-bug-shape: cap:feature:replace-the-hand-write-gate-s-per-call-snapshots:85c4719a
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Step 1 of 7 landed in 015aac33, published: commit-gate logs, report-only, the staged source files no accepted write, committed blob, rename source or clean merge result accounts for (hooks/lib/staged-provenance.mjs; counts: node scripts/staged-provenance.mjs [repo]). Tests: hooks/staged-provenance.test.mjs 19 passed, hooks/commit-gate.test.mjs passed. Only commits the gate allows are logged; the log lives in the turn-state folder (temp dir), so it does not survive a temp cleanup.
Remaining six steps. The numbered plan was in neither this ticket nor the step-1 brief: this breakdown is derived from the Description and must be checked against the analyst's plan before step 2 starts.
2. Read the counts from real commits in several repos; classify each would-refuse (formatter, conflicted merge, generator, Codex patch, true hand write) and add the generator or re-save rule the legitimate ones need.
3. Switch the check from logging to refusing at commit, with the remedy text, in place of the pendingHandWrites refusal in commit-gate.
4. Remove the per-call snapshots and the hand-write ledger they feed (hand-write-detect Pre/Post, their wiring, refused-call).
5. Remove the inert-command allowlist wherever it serves only that gate.
6. Remove the Codex patch-record excuse.
7. Remove the timeout launcher path (hand-write-timeout, the fail-closed hook limit) and bring hooks/README.md, gate guide text and remaining tests in line.

## History
- [2026-12-15 08:34] (created) feature — Replace the hand-write gate's per-call snapshots, inert-command allowlist, Codex excuse and timeout launcher with ONE commit-time check:…
- [2026-12-15 19:32] (landed) 015aac33 commit-gate: report-only provenance check of staged source files, logged per repo and read with scripts/staged-provenanc
