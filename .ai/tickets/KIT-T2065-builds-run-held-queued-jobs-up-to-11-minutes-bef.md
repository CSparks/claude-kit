---
id: KIT-T2065
title: builds --run held queued jobs up to 11 minutes before starting them for a pits-compression agent on 2026-12-17 while other projects were…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-18T00:24:58Z
updated: 2026-12-18T00:51:05Z
---

## Description
builds --run held queued jobs up to 11 minutes before starting them for a pits-compression agent on 2026-12-17 while other projects were building; the 5-minute ceiling for a routine operation (KIT-D104) was passed with no kit bug filed by the broker. Root cause unknown: find why the queue wait is unbounded across projects and why the broker did not file the over-ceiling job.

kit-bug-shape: cap:bug:builds-run-held-queued-jobs-up-to-11-minutes-bef:45cf13a2
first seen in pits-compression. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-18 00:24] (created) bug — builds --run held queued jobs up to 11 minutes before starting them for a pits-compression agent on 2026-12-17 while other projects were…
- [2026-12-18 00:35] (status) todo → doing
- [2026-12-18 00:49] (comment) @claude: Cause. The wait is by design: a builds --run passes its own limit (1200 s by default) to each of its builds as the core- (full comment #1 in ## Notes)
### comment #1 [2026-12-18 00:49] @claude
Cause. The wait is by design: a builds --run passes its own limit (1200 s by default) to each of its builds as the core-queue wait (KIT-T1804, so a run no longer gives up at the foreground 280 s), and that wait is not counted in the run's limit. So a run may stand in the queue far past the 5-minute ceiling; each build gets the whole wait again. Evidence from the pits transcripts on 2026-12-17: the pits run queued behind pid 67508, a rapid-game-refactor 'cargo nextest run -p rg-ui-bevy' holding 3 cores for 430 s at 20:49 and 868 s at 20:55, plus other holds. The holder side WAS filed (KIT-T2032, 'seen again' 20:43 for pid 67508); the waiter side has no check at all: flagLongHolds looks only at holds, and only once a waiter got its cores, by when the hold that blocked it has usually ended. Fix (scripts/broker/run-queue-wait.mjs): the run's worker checks the summed queue wait each 250 ms tick and, the first time it reaches the ceiling, files one kit bug (shape build-budget:queue-wait-over-ceiling:<root>, so repeats are 'seen again') naming the run, its wait, its maximum wait and up to 3 holders; builds --result of a running run that is queued prints 'queued for cores for N s: a build of this run waits up to L s for cores, not counted in the limit; past 300 s the wait is filed as a kit bug naming who holds them'; the foreground build's queued line says 'waits up to N s for them, then exits not started'. No estimate of the wait is possible (holds carry no expected end), so the bound is stated. Tests: run-queue-wait 4/0 (new), build-run 21/0 (one assertion added, red before), detached-run 18/0, detached-queue 4/0, detached-run-pipe 3/0, wait 3/0, crate-check 0 failures.
- [2026-12-18 00:49] (landed) 3c3c91c9 A builds --run whose builds wait for cores past the 5-minute ceiling is filed once as a kit bug naming who held them, an
- [2026-12-18 00:51] (status) doing → review
- [2026-12-18 00:51] (landed) 2d660604 The q time limits and the queue-wait filing to review; four more hand-write check stalls added to their ticket (implemen
- [2026-12-18 01:00] (comment) @claude: Correction after reading the queue readouts whole (pits transcripts): the holds did NOT fill the budget. 20:49: the pits (full comment #2 in ## Notes)
### comment #2 [2026-12-18 01:00] @claude
Correction after reading the queue readouts whole (pits transcripts): the holds did NOT fill the budget. 20:49: the pits build wanted 4 of a budget of 14, one hold of 3 cores, 11 free, first in the queue. 20:55: the same build (pid 64820) had waited 441 s, budget 8 (a game running), one hold of 3, 5 free, still first; two later pits builds behind it waited for the same folder. The readout said 'its own start: ... so the cores are there'. With cores free, no folder lock, no edit window and no earlier waiter, the one grant condition left is memory: an elastic start needs MIN_ELASTIC_GRANT (4) cores x JOB_MEM_GIB (4 GiB) = 16 GiB of free commit memory beside a hold. So the inferred cause of the long wait is the memory check under a running game, which the readout never named (commit memory was not recorded, so this is inferred, not measured). Fix in the second commit: build-grant exports memoryCores (one memory rule for the grant and the readout), the wait reason reads 'memory: wants 4, 5 cores free, but N GiB commit memory is free and a start on 4 cores needs 16 GiB (4 GiB a core)' when memory is what holds a build, snapshot passes the same reading (commitFreeFor in build-probes, shared with build-slot); the filed queue-wait bug now leads with its wait and the queue's own reason for this run's build, then budget and holders (no 'the holds are the cause'). Tests: build-wait-reason 4/0 (new case red before), run-queue-wait 4/0, build-grant 8/0, build-slot 11/0, build-backfill 8/0, build-queue 8/0, build-probes 3/0, slot-order 7/0, build-long-hold 2/0, build-parked 9/0, build-run 21/0, build-phase 23/0, write-window 12/0, testkit-slots 3/0, detached-run 18/0, run-window 8/0, detached-recover 8/0, push-gate-run 5/0, git-bash 7/0, scope-invariants 9/0.
