---
id: KIT-T2517
title: build-budget sizes a compile to 4 cores because it counts only local crates and calls any target folder with a deps folder warm, so a test…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: [KIT-T1789]
files: []
supersedes:
superseded_by:
created: 2026-12-28T20:25:36Z
updated: 2026-12-28T20:25:36Z
---

## Description
build-budget sizes a compile to 4 cores because it counts only local crates and calls any target folder with a deps folder warm, so a test build after a check or under a new feature set generates hundreds of dependencies on 4 cores; a build granted less than it needs also never grows into cores that free up (rapid-game-refactor runs run-20261228195744-3du9 and run-20261228191005-ljcm)

kit-bug-shape: cap:bug:build-budget-sizes-a-compile-to-4-cores-because-:4ce97d07
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Causes: (1) width counted local crates only and any target folder with a deps folder was warm (901c853a counts dependencies with no artifact); (2) a feature variant of a compiled dependency has an artifact by name, and an elastic grant below the ask never grew (run-20261228191005-ljcm wanted 14 and ran on 4: not the sizing), so the runner now owns the job tokens and grows a busy compile into unwanted cores (dc2b5281). Tests: kit-build sizing 2 (check-then-test failed before), job_pool 1 with real cargo, run output equality 1, phase 3; node job-pool, build-phase, build-tree, build-run, cargo-scope-dirs, build-width all pass. Growth is Windows only; run-cancellable broker jobs keep their grant.

Follow-up 3f84a15d, published: giving cores back could not work while cargo had ready jobs, so a build grows only past the four a newcomer starts on and never narrows; missing dependencies are counted on the platform-filtered graph (31 other-platform packages had made the warm kit folder look cold); live growth is tested in both runners (tests/growth.rs, 6 to 12, 8 scripts at once). Warm kit folder through the published shim: sized to 6 for 6 crates. Open: Windows only; broker jobs (run-cancellable) keep their grant; one extra cargo metadata read per compiling build.

## History
- [2026-12-28 20:25] (created) bug — build-budget sizes a compile to 4 cores because it counts only local crates and calls any target folder with a deps folder warm, so a test…
- [2026-12-28 20:29] (landed) 901c853a A build is sized by what it still has to compile, dependencies included (implements KIT-T2517)
- [2026-12-28 20:33] (landed) dc2b5281 A compile that keeps its cores busy grows into the free ones (implements KIT-T2517)
- [2026-12-28 20:33] (landed) 0a8e6261 Store: record the build width causes and fix (implements KIT-T2517)
- [2026-12-28 20:35] (landed) 9786d802 Store: the build width landing and the store-write flag it met (implements KIT-T2517, KIT-T2518)
- [2026-12-28 20:46] (landed) 3f84a15d A grown build keeps its width and leaves a newcomer its cores; other platforms' packages are no work (implements KIT-T25
