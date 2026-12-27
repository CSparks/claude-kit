---
id: KIT-T2481
title: q-server-windowshide.test.mjs is red: scripts/broker/test-exe-copy.mjs:100 spawn and scripts/runtime-publish-guard.mjs:128-129 spawnSync…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T23:33:33Z
updated: 2026-12-27T23:33:33Z
---

## Description
q-server-windowshide.test.mjs is red: scripts/broker/test-exe-copy.mjs:100 spawn and scripts/runtime-publish-guard.mjs:128-129 spawnSync pass no windowsHide (from commits 0017676a and d97d6e06). The first starts games and tests, so hiding must not hide a game window: decide per call

kit-bug-shape: cap:bug:q-server-windowshide-test-mjs-is-red-scripts-bro:1bef4e4b
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-27 23:33] (created) bug — q-server-windowshide.test.mjs is red: scripts/broker/test-exe-copy.mjs:100 spawn and scripts/runtime-publish-guard.mjs:128-129 spawnSync…
