---
id: KIT-T2302
title: Agents sharing one Rust checkout queue for one target folder lock while cores sit free: on 2026-12-24 8 of 14 cores were free, 3 builds…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T21:47:45Z
updated: 2026-12-24T21:47:45Z
---

## Description
Agents sharing one Rust checkout queue for one target folder lock while cores sit free: on 2026-12-24 8 of 14 cores were free, 3 builds waited on the lock of rust/target and one test waited over 7 minutes. ROOT CAUSE: nothing gives each writer its own target folder. A folder rust/target/lane-<name> per writer works from rust/ as cwd (cold check 38 s). Prevention: the build shim picks a lane folder per writer when the shared folder is locked, and lanes are swept when their writer ends. Second fault: from the repo root the target-owner guard refuses the lane as another source tree.

kit-bug-shape: cap:bug:agents-sharing-one-rust-checkout-queue-for-one-t:6a8dec6a
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Second fault fixed: scripts/broker/build-run.mjs judges the target folder against the workspace --manifest-path names, so a build from the checkout root into rust/target/lane-<name> runs; test scripts/broker/target-owner.test.mjs (new case failed before), 32 passed with build-run.test.mjs. First fault (lane pick and sweep) NOT built: the writer name the shim would key a lane on is set only by the build-wrap hook (rust/crates/hook-build-wrap), sweeping at writer end needs a hook, and builds of one target folder taking turns is the standing width rule (KIT-T1789, build-width.mjs/build-wait-reason.mjs) that an automatic lane would override, moving exes out of target/debug. Needs a decision. By hand today: cargo check --target-dir target/lane-<name> from rust/.

Partial fix commit bf1a896e. Not checked: every place that sets CLAUDE_KIT_BUILD_WRITER (build-wrap is the one known); scripts/build-sweep/discover.mjs already models lane folders.

PROPOSAL (automatic lane): when a named writer's build would wait on another writer's compile of the same target folder (scripts/broker/build-run.mjs, lockHolder in build-wait-reason.mjs), and the command sets no --target-dir or CARGO_TARGET_DIR, the shim builds into <target>/lane-<writer>; the SubagentStop side removes the lane, with build-sweep as the fallback. COSTS: each lane recompiles and stores its own dependencies (cold check of this kit 38 s; game workspaces are far larger, size not measured), exes land in the lane instead of target/debug, and it replaces the standing rule that builds of one folder take turns (KIT-T1789). NEEDS a decision: (A, recommended) no automatic lane, writers pass --target-dir target/lane-<name> from rust/ when they would wait, now that the guard allows it; (B) automatic lane for claude-kit's rust/ only; (C) automatic lane in every repo. B and C also need the writer name (set by hook-build-wrap) and a hook for the sweep.

## Diagnosis 2026-12-27: several writers in one crate, one target folder (no change made)

**What was seen.** 12:56 local: 11 marblequest builds waiting, oldest 1013 s, 5 of 14 cores in use, all behind one 3-core compile. 13:39 local: 7 waiting, oldest 1729 s. Cargo locks the folder for a whole compile, and the queue starts builds of one folder in turn (KIT-T1789).

**Why each turn is long.** Every writer edits the same crate, so nearly every build recompiles that crate's library before its own test or example. Cargo's own times from today's marblequest transcripts, 20 compiles over 5 s: median 58 s, a quarter over 215 s, longest 569 s, 46 minutes in all. Part of the length is starvation: at 13:56 a program outside the budget used 10.6 to 13 cores at normal priority while kit builds run below normal.

**A folder per writer.**
- Disk, measured in D:/dev/marblequest/target/debug: newest copy of each of 629 dependencies 6.8 GB, the game's own crates 0.2 GB. The folder as it stands also holds 18.7 GB of incremental data and 6.1 GB of examples. My estimate for a used folder is 8 to 15 GB per writer, 50 to 90 GB for six.
- Room: E: holds 229.1 GB of its 390 GB cap (KIT-D233), D: 823.7 of 1000 GB. Six folders fit on either.
- First build: 3.5 to 15 minutes on record (KIT-T978), past the foreground limit. Not measured again: the machine was busy, so a figure would have been worthless. claude-kit's own cold check is 38 s.
- Cores: six 3-core builds want 18 of 14. KIT-D105 records two competing builds as far slower than one after the other.
- Edits: all writers still share one source tree. A compile refuses other writers' edits to its crate, so more compiles at once keep the crate closed more of the time. 59% of edits were already refused in the last half hour measured. KIT-T1396 records a writer shut out for 25 minutes by overlapping builds.
- Copying the warm folder to skip the first build was not tried.

**Merging queued builds.** When the folder comes free, the first build compiles the targets of every queued build of the same package, profile and features in one cargo call with --no-run, then each build runs its own command against finished output. The library compiles once per group instead of once per writer, and the crate is closed to edits once.
- Evidence: KIT-T483 on dirt-empire measured 45 to 50 s for the game crate per change and about 5 s for each further test target, and estimated 3758 s of building falling to about 2118 s on 42 jobs.
- Disk: none. First build: none.
- `scripts/broker/coalesce.mjs` merges the commands of one job only; nothing merges across queued builds.
- Costs and doubts: one writer's broken test target must not fail the others (--keep-going, then each command reports its own error); an edit landing after the merged compile makes later commands compile again; `cargo check` output is separate, so checks merge only with checks; whether `cargo build --example` reuses what `cargo test --no-run` built is not tested.

**Already ruled.** KIT-D135: the broker owns build concurrency. KIT-D105: the machine slot is the only wait across folders. KIT-D118: the broker keeps a warm check folder of its own, a precedent for one shared second folder. KIT-T1789: builds of one folder take turns. Nothing rules on merging.

**Recommendation.** Merge queued builds of one package first: no disk, no cold build, and fewer closed minutes for the crate. If checks still wait, add ONE shared folder for `cargo check` (KIT-T1396's proposal), not one per writer. A folder per writer is the last choice: it costs 8 to 15 GB and a cold build each, and it makes edit refusals worse. This replaces the earlier recommendation here (writers pass a lane folder by hand). It needs Chris's yes before it is built.

## History
- [2026-12-24 21:47] (created) bug — Agents sharing one Rust checkout queue for one target folder lock while cores sit free: on 2026-12-24 8 of 14 cores were free, 3 builds…
