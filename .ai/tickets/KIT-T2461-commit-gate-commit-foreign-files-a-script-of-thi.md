---
id: KIT-T2461
title: commit-gate (commit-foreign): files a script of this writer wrote are credited to another live session whose shell call overlapped it, so…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T20:39:25Z
updated: 2026-12-27T20:39:25Z
---

## Description
commit-gate (commit-foreign): files a script of this writer wrote are credited to another live session whose shell call overlapped it, so the writer's own commit is refused. Case: node scripts/sync-rule-block-agents.mjs rewrote 20 clean agents/*.md; the commit by explicit path was refused as session d1cc84dd's work (road-generator/rapid-game), though the writer holds the credit too and the two sessions' calls only overlapped in time. Root cause: hook-shell-writes credits a file two calls may have changed to both, and overlapping_holders refuses on the other's credit even when the committing writer is credited and the other session never named the path.

kit-bug-shape: cap:bug:commit-gate-commit-foreign-files-a-script-of-thi:f3eabe2e
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-27 20:39] (created) bug — commit-gate (commit-foreign): files a script of this writer wrote are credited to another live session whose shell call overlapped it, so…
