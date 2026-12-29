---
id: KIT-T2574
title: Process failure: the kit still runs on Node .mjs. q, t, cap and other kit scripts are .mjs under node (bin/q execs node scripts/q.mjs);…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T16:26:50Z
updated: 2026-12-29T16:26:50Z
---

## Description
Process failure: the kit still runs on Node .mjs. q, t, cap and other kit scripts are .mjs under node (bin/q execs node scripts/q.mjs); only hooks are being ported (KIT-T2283). Root cause: the Rust port's scope stops at hooks, so every session still runs .mjs. Maintainer: 'If you're using .mjs instead of rust for anything in Claude Kit, that's a process failure.'

kit-bug-shape: cap:bug:process-failure-the-kit-still-runs-on-node-mjs-q:33ddb2d1
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-29 16:26] (created) bug — Process failure: the kit still runs on Node .mjs. q, t, cap and other kit scripts are .mjs under node (bin/q execs node scripts/q.mjs);…
