---
id: KIT-T1996
title: builds broker: two waiters (want 6 for 224 s, want 14 for 128 s) both shown 'waits for cores ...
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-16T19:50:09Z
updated: 2026-12-16T22:52:38Z
---

## Description
builds broker: two waiters (want 6 for 224 s, want 14 for 128 s) both shown 'waits for cores ... 14 free' with nobody building; then the later want-14 waiter was admitted before the older want-6 one. Either admission stalls while cores are free, or the readout misstates free cores. Seen 2026-12-16 ~13:45 local in pits-compression (pits-chain chunk_edges test) beside gridiron-blitz screen_lint.

kit-bug-shape: cap:bug:builds-broker-two-waiters-want-6-for-224-s-want-:76a75a30
first seen in pits-compression. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Finding: admission stalled; the ordering claim does not hold. Records: the pits chunk_edges run (pid 9112, ticket 19:40:44Z) never logged its queued line, which build-run prints after the first failed poll, so its first poll iteration took about 224 s and then started it; the gridiron screen_lint run (pid 9832) printed its first queued readout at 128 s showing 9112 holding 6 cores for 0 s; a bare builds call took 30 s (19:43:58 to 19:44:28Z) and printed nobody building at that same instant; a wc call in the same session took 15 s, so the machine was heavily loaded. Three processes blocked and released together point at one call the poll loop and the readout share. Timed every call of the loop (target/t1996/time.mjs): tasklist for gameRunning 8054 ms on its first, uncached call, the powershell commit-memory probe 3873 ms, everything else under 10 ms. Both probes ran execFileSync with no time limit, and the first build of the queue that fits must start itself (mayStart), so one waiter stuck in a probe held every build behind it. The later want-6 seen at 19:45 was a new process (27876); 9832 started before it, and 27876 ran on the 4-core overflow slice beside 9832's long hold, so queue order held. The readout said waits for cores: wants 6, 14 free because waitReason falls back to cores whenever no lock or parking applies. Fix: scripts/broker/build-probes.mjs probeOutput ends a probe at PROBE_TIMEOUT_MS (15 s, the child killed) and a failed or timed out read keeps the last good reading; build-budget.mjs physical-core detection uses the same runner; build-wait-reason.mjs says its own start, never cores, when the cores it needs are free. Tests: scripts/broker/build-probes.test.mjs (a hung probe returns null within its limit; failed before, the runner did not exist) 3 passed; scripts/broker/build-wait-reason.test.mjs (the incident pair reads its own start) 3 passed, the first fails on the old wording; build-queue, build-parked, build-status, build-slot, build-backfill, build-grant, build-phase passed.

## History
- [2026-12-16 19:50] (created) bug — builds broker: two waiters (want 6 for 224 s, want 14 for 128 s) both shown 'waits for cores ...
- [2026-12-16 21:51] (status) todo → doing
- [2026-12-16 22:52] (landed) d8166847 builds queue: a machine probe ends at 15 s, so a waiting build's poll never wedges and holds up the queue; the readout n
- [2026-12-16 22:52] (status) doing → review
