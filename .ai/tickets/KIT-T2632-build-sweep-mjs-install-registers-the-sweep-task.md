---
id: KIT-T2632
title: build-sweep.mjs --install registers the sweep task every hour at half past with --scheduled, but the task installed and approved on this…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-30T20:10:16Z
updated: 2026-12-30T20:10:16Z
---

## Description
build-sweep.mjs --install registers the sweep task every hour at half past with --scheduled, but the task installed and approved on this machine runs once a day at 03:30 with --daily-suite. Running the installer would replace his daily task by an hourly one. Root cause: KIT-T2267 changed the installer to an hourly form, and nothing compared it with the task that is registered. Fix: the installer registers a daily 03:30 run with --daily-suite on Windows and macOS.

kit-bug-shape: cap:bug:build-sweep-mjs-install-registers-the-sweep-task:f5d3165d
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Installer writes a daily 03:30 run of --daily-suite on Windows and macOS. Checked: limits.test 38 passed; the Windows task it builds, made in memory and not registered, equals the registered one (program, arguments, daily 03:30, no repeat, late start, battery, 6 h limit, IgnoreNew). The installer was not run. The hourly limit check KIT-T2267 planned is not installed anywhere; --scheduled still exists for it. macOS form checked by text only.

## History
- [2026-12-30 20:10] (created) bug — build-sweep.mjs --install registers the sweep task every hour at half past with --scheduled, but the task installed and approved on this…
