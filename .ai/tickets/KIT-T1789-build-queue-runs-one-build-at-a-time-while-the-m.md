---
id: KIT-T1789
title: build queue runs one build at a time while the machine is mostly idle: road-generator 2026-12-07 18:52Z, 16 cores / 32 threads, CPU 62, 60,
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-07T18:54:18Z
updated: 2026-12-07T18:54:18Z
---

## Description
build queue runs one build at a time while the machine is mostly idle: road-generator 2026-12-07 18:52Z, 16 cores / 32 threads, CPU 62, 60, 26, 22 percent over 12 s, while one cargo job was charged 14 of 14 cores (one shown charged 14, using 0.1) and 3 to 4 jobs waited 40 to 105 s. Root cause: each job asks for its full cargo width (24 from rapid-game/rust/.cargo jobs=24, 32 in the demo), so any job, even a check of one small crate, takes the whole budget. Wanted: grant width by what the job can use (small or few-crate jobs 4 to 6 cores, passed on as -j), so jobs in different build folders run side by side; jobs sharing one target folder still take turns, because cargo locks it. Critical-path jobs first.

kit-bug-shape: cap:bug:build-queue-runs-one-build-at-a-time-while-the-m:aac8d80e
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-07 18:54] (created) bug — build queue runs one build at a time while the machine is mostly idle: road-generator 2026-12-07 18:52Z, 16 cores / 32 threads, CPU 62, 60,
- [2026-12-07 19:08] (landed) 6a76b0f8 build queue: size a build by what it can use; builds of one target folder take turns uncharged; builds says why a build 
