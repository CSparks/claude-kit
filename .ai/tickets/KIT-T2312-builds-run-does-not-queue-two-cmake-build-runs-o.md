---
id: KIT-T2312
title: builds --run does not queue two cmake --build runs on one build tree: on 2026-12-25 two GrooveGrid writers building build/ at once failed…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-25T08:48:30Z
updated: 2026-12-25T08:55:33Z
---

## Description
builds --run does not queue two cmake --build runs on one build tree: on 2026-12-25 two GrooveGrid writers building build/ at once failed with permission denied on EffectRegistry.obj, C1041 on GrooveGrid_Core.pdb and LNK1104 on GrooveGrid_UITests.ilk, while builds showed building: nobody

kit-bug-shape: cap:bug:builds-run-does-not-queue-two-cmake-build-runs-o:84463f58
first seen in GrooveGrid. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-25 08:48] (created) bug — builds --run does not queue two cmake --build runs on one build tree: on 2026-12-25 two GrooveGrid writers building build/ at once failed…
- [2026-12-25 08:55] (comment) @claude: Cause: builds --run had a queue for cargo cores only; a cmake build takes no core slot, so nothing ordered two of them a (full comment #1 in ## Notes)
### comment #1 [2026-12-25 08:55] @claude
Cause: builds --run had a queue for cargo cores only; a cmake build takes no core slot, so nothing ordered two of them and 'builds' showed nobody building. Fix: scripts/broker/build-folder-queue.mjs; the run's worker holds every folder its cmake --build calls name (queued in arrival order in the machine build slot folder) before it starts the command; the wait is named in the output file and builds --result, is not counted in the limit, and builds lists held folders. Test: build-folder-queue.test.mjs (two fake builds on one folder take turns, two folders overlap, path and quoting forms map to one key); the four recorded runs of 2026-12-25 map to d:/dev/groovegrid/build. Not covered: cmake started outside builds --run, msbuild or ninja called directly. Takes effect after publish.
- [2026-12-25 08:55] (status) todo → review
