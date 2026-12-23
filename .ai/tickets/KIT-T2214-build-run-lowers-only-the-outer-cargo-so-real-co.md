---
id: KIT-T2214
title: build-run lowers only the outer cargo, so real compiles run at normal priority: scripts/broker/build-run.mjs lowerPriority (line 83,…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: [scripts/broker/build-run.mjs, scripts/broker/test-exe-copy.mjs, scripts/broker/build-run-priority.test.mjs]
supersedes:
superseded_by:
created: 2026-12-23T20:18:45Z
updated: 2026-12-23T20:44:20Z
---

## Description
build-run lowers only the outer cargo, so real compiles run at normal priority: scripts/broker/build-run.mjs lowerPriority (line 83, called at line 141) sets the priority of the child after it is spawned. Measured 2026-12-23 14:0x on Windows: the rustup proxy cargo.exe had base priority 4 (idle), the toolchain cargo.exe it started had 8 (normal). Likely cause, not proven: the proxy starts the real cargo before setPriority lands, and Windows children inherit idle or below-normal only from a parent already at it. rustc priority was not sampled. Effect: compilers compete with typing. Fix direction: start the tree already lowered, e.g. lower build-run itself before the spawn, and test the priority of a grandchild

kit-bug-shape: cap:bug:build-run-lowers-only-the-outer-cargo-so-real-co:4cd0feea
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed in 0017676a. Mechanism proven on a node process tree (grandchild spawned before the drop stays at 0, after it takes 10 or 19); the rustup proxy timing itself is inferred, real rustc not sampled. build-run lowers itself across the start; on Windows the copy runner (test-exe-copy.mjs) puts a cargo run program back at the calling priority. A run under a project's own cargo runner keeps the old after-start drop. Test programs now run lowered. Tests: build-run-priority 5/5 (4 red on old code); with build-run, test-exe-copy, build-run-align, shim-path, target-owner, scope-invariants 54 run, 53 passed, the one timing failure (KIT-T1031 hold age) passed alone.

Not covered: D:/dev/stiletto-2349/.cargo/config.toml lines 17-18 give the r and editor aliases their own runner (rapid-game/scripts/run-snapshot.mjs), so any cargo run there keeps the old after-start drop and its compile can stay at normal priority. Closing it needs that runner to honour CLAUDE_KIT_RUN_PRIORITY and build-run to lower the tree for it. marblequest and road-generator cargo configs name no runner. No rustc or cargo process was running at 14:49 CST, so real compiler priority is unsampled.

## History
- [2026-12-23 20:18] (created) bug — build-run lowers only the outer cargo, so real compiles run at normal priority: scripts/broker/build-run.mjs lowerPriority (line 83,…
- [2026-12-23 20:43] (landed) 0017676a The whole build tree starts at lowered priority, and a cargo run program keeps its own (implements KIT-T2214)
- [2026-12-23 20:44] (files) set 3 paths, list now 3
- [2026-12-23 20:44] (status) todo → review
- [2026-12-23 20:45] (landed) e1000266 Ticket for the build priority fix (implements KIT-T2214)
