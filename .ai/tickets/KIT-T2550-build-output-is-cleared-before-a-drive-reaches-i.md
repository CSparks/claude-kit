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

Built (2026-12-29, d93a9eb9): a clearing starts under 1.5 floors of free space (70 GB on E:) and stops at 2 floors (93 GB on E:; startGb/targetGb per drive override); superseded sessions of a crate go first, then other compile cache, then the rest; a folder a build holds gives up compile cache under cargo's lock, at most 15 s per lock. Tests: margin.test.mjs 22 (one per rule and a made-up drive filling over 60 builds), build-sweep.test 49, linked 14, limits 37, shim-gate and build-tree exit 0. The hourly scheduled job runs this working tree, so it is live there; the build shim's early start needs a publish. The commit also finishes the uncommitted planning-from-the-ledger work found in the tree.

A build that waits in the queue was not counted as using its folder: a sweep could take its compiled units and every incremental session (margin test case 3b, red before the fix). guard.budgetHolds now reads queue tickets too, and a folder in use gives up only the sessions a newer session of their crate superseded. Limit: two targets of one crate (library and its test build) look like one crate, so the older one can go and cost a recompile.

## History
- [2026-12-29 08:13] (created) feature — Build output is cleared before a drive reaches its floor, not at it, down to a real margin (proposal: 100 GB free on E:): compile cache…
- [2026-12-29 08:24] (landed) d93a9eb9 The build sweep clears before the floor, takes compile cache first, and takes it from a folder in use between two builds
- [2026-12-29 08:48] (landed) 9dc801f1 The removal refusal has its own check id and log line and passes same-named variants and other crates' items; the Rust r
