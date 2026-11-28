---
id: KIT-T1633
title: bare q (bin/q shim) runs scripts/q.mjs from the live claude-kit checkout, not the published runtime, so a kit writer's multi-Edit change is
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-11-28T19:50:13Z
updated: 2026-11-28T19:50:13Z
---

## Description
bare q (bin/q shim) runs scripts/q.mjs from the live claude-kit checkout, not the published runtime, so a kit writer's multi-Edit change is live to every session between its edits: KIT-T1626 was code-index-query.mjs calling wholeHitTester for ~6 s (2026-11-28 19:04:10-19:04:16Z) before the Edit adding its import landed; any q call in that window exited 1. Wanted: shims run the published runtime (or the q server refuses to load a module whose imports do not resolve), so only a published, tested head answers

kit-bug-shape: cap:bug:bare-q-bin-q-shim-runs-scripts-q-mjs-from-the-li:c5fdb9d8
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-11-28 19:50] (created) bug — bare q (bin/q shim) runs scripts/q.mjs from the live claude-kit checkout, not the published runtime, so a kit writer's multi-Edit change is
