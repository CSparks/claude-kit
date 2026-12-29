---
id: KIT-T2550
title: Build output is cleared before a drive reaches its floor, not at it, down to a real margin (proposal: 100 GB free on E:): compile cache…
type: feature
status: todo
priority: medium
milestone:
labels: [kit-feature]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T08:13:12Z
updated: 2026-12-29T08:13:12Z
---

## Description
Build output is cleared before a drive reaches its floor, not at it, down to a real margin (proposal: 100 GB free on E:): compile cache first, superseded sessions of one crate long before two weeks, old cache of a folder in use between two builds under cargo's lock. Chris: "If the storage space is down that low, then we need to be figuring out a way to do cleanups."

kit-bug-shape: cap:feature:build-output-is-cleared-before-a-drive-reaches-i:e4f72736
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Step 1 (2026-12-29): one pass of the sweep over E: with E:'s floor raised to 80 GB in memory (limits file unchanged): preview 50.6 GB of road-generator compile cache, tests and units 2-5 d old; marblequest skipped as in use. The real pass was cut off by a 170 s limit on the call; free went from 49.5 to 91 GB. Script: session scratchpad clear-e-a5008.mjs. Not built yet: start before the floor and clear to about 100 GB free; compile cache first and superseded sessions of one crate long before two weeks; old cache of a folder in use cleared between two builds under cargo's lock. Outside the sweep's rules, left alone: E:/kit-build (scripts, logs and two backup folders, not cargo output), E:/crafted-bench-target (a cargo folder the sweep does not list), E:/build/road-generator-framework-target until the rules reach it.

## History
- [2026-12-29 08:13] (created) feature — Build output is cleared before a drive reaches its floor, not at it, down to a real margin (proposal: 100 GB free on E:): compile cache…
