---
id: KIT-T2219
title: Broker fixture tests take 60 to 500 seconds each, so testing one broker change takes over 20 minutes
type: bug
status: todo
priority: high
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-23T23:15:04Z
updated: 2026-12-23T23:15:04Z
---

## Description
Measured 2026-12-23 while testing KIT-T2209 on Windows: 63 gate and pin tests took 1329 s (target/t2209-gate2.txt; one pin test 519 s, another 300 s, one landing test 172 s) and 62 precheck and pin-submit tests took 1584 s (target/t2209-pre2.txt; most 40 to 65 s each). Both runs need more than one foreground call, so an agent hands off and is resumed for each. The two runs overlapped, so some load is included. Cause not diagnosed; the fixtures build real git repos, origins and submodules per test. KIT-T570 is the whole-suite publish wall; this is the cost of one targeted test.

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Checked as possible duplicates and judged different work (--not-dup): KIT-T570, KIT-T1056

## History
- [2026-12-23 23:15] (created) bug — Broker fixture tests take 60 to 500 seconds each, so testing one broker change takes over 20 minutes
