---
id: KIT-T2393
title: Process failure (road-generator, business sign writer, 2026-12-26): read a running test run's output about eight times between other work…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T05:42:17Z
updated: 2026-12-26T06:26:37Z
---

## Description
Process failure (road-generator, business sign writer, 2026-12-26): read a running test run's output about eight times between other work (builds --result plus a script over its saved output) before the wait-poll check refused the read of a different output file. Root cause: the agent treated 'look while doing other work' as not waiting. builds --result on a run still going also answers in full every time, so nothing stopped the earlier reads. Prevention wanted: builds --result on a run still going refuses from the second ask of the same writer and names the Handoff step, and a script that opens the run's --out file counts as a read of it.

kit-bug-shape: cap:bug:process-failure-road-generator-business-sign-wri:e8732f41
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
8ed21288, not published yet: hook-wait-poll refuses an agent's second builds --result on a run whose record still says running; tests/run_asks.rs (3), port.rs (4). The read of a saved output by a script is not covered.

## History
- [2026-12-26 05:42] (created) bug — Process failure (road-generator, business sign writer, 2026-12-26): read a running test run's output about eight times between other work…
- [2026-12-26 06:26] (status) todo → review
