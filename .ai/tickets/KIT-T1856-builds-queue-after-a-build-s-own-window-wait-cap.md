---
id: KIT-T1856
title: builds queue: after a build's own window-wait cap, other tickets still see it as parked while the window lasts, so both can start on the…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-08T12:31:47Z
updated: 2026-12-27T18:48:40Z
---

## Description
builds queue: after a build's own window-wait cap, other tickets still see it as parked while the window lasts, so both can start on the same cores or folder (cargo's own folder lock covers the folder case); rare, one writer batch cannot outlast the cap. Fix idea: an optional ticket field the parked build sets once its cap passes, which readers honour. Follow-up of KIT-T1852; low priority

kit-bug-shape: cap:bug:builds-queue-after-a-build-s-own-window-wait-cap:3201a074
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed in e11f8163: a build whose wait for another writer's edit reached its cap stamps its ticket, and every reader of the queue then counts it as standing in line, so newer builds of the folder no longer pass it and the readout names the real wait. Test: scripts/broker/build-parked.test.mjs, "a build whose window wait reached its cap stands in line again while the window lasts"; build-parked 11, build-slot 11, build-queue 9, build-status 4, build-grant 8, build-wait 7 passed.
Measured 2026-12-27 18:11Z while four game agents ended their turns on queued cargo runs: 10 of 14 cores were charged and 13 marblequest builds, each asking for 3 cores, waited for "another writer's edit to land first", the oldest for 792 s. A plain cargo call did not ask for all 14 cores: it starts on what is free once 4 are (KIT-T1789), so the core count was not the cause.
Open, needs a ruling: a build waits up to 630 s for another writer's edit to the same crate, and a foreground call lives about 170 s, so with several writers in one crate a build's call ends before the build starts. A shorter wait, or honouring only an edit that began before the build asked, would let such a build start; the cost is that it may compile a half-made edit and that the writer's next edit is refused while it compiles (KIT-T1175, KIT-T1408).

## History
- [2026-12-08 12:31] (created) bug — builds queue: after a build's own window-wait cap, other tickets still see it as parked while the window lasts, so both can start on the…
- [2026-12-27 18:48] (status) todo → review
