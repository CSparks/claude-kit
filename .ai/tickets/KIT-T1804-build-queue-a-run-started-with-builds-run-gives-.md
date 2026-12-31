---
id: KIT-T1804
title: build queue: a run started with builds --run gives up after about 280 s in the queue (exit 75, 'still queued, not started; run again') altho
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-07T20:43:50Z
updated: 2026-12-31T17:54:03Z
---

## Description
build queue: a run started with builds --run gives up after about 280 s in the queue (exit 75, 'still queued, not started; run again') although its own limit is 1200 s. road-generator 2026-12-07, run-20261207203557-kynu: a first-time compile held the framework target folder for over 8 minutes, the stair test behind it expired without starting, its writer had already ended its turn, and the work stood still until the coordinator looked. Wanted: a detached run keeps its place in the queue until its own limit; the short queue wait stays for foreground cargo calls only.

kit-bug-shape: cap:bug:build-queue-a-run-started-with-builds-run-gives-:cc9ccbe8
first seen in rust. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Read-only assessment, 2026-12-31 (asked by the marblequest coordinator; nothing changed). WHERE IT STANDS: the first half of this ticket is built. A detached run passes its own limit to the queue (kit-builds/src/worker.rs, MOST_WAIT_ENV = limitS), so it no longer gives up at 280 s, and the wait is not counted in the limit (kit-builds/src/limit.rs). What is left: that same number still bounds the wait, so a run with the default 1200 s limit ends unrun after 1200 s in the queue. Seen: run-20261231154356-fm1t in marblequest, queued 1201 s, never started, exit 75; it was held at first for an edit under way to rapid-game rg-worldgen (up to 630 s), then stood behind a 443 s test build with a release build before that. CAN IT KEEP ITS PLACE: yes. The ticket in the queue belongs to the waiting build process, which lives inside the detached worker; the place is lost only because that process gives up. Nothing has to be saved and restored. HOW: for a detached run set the queue wait apart from the run limit, for example 2 hours, in worker.rs environment(). The run limit keeps bounding the running time, as now. A foreground cargo call keeps its 280 s, because its shell ends. COST: small, one constant and one line in worker.rs plus one test (a run whose limit is 1 s waits longer than 1 s and then starts); no change to the queue. kit-build/src/run.rs also uses the number for the wait on another writer broken source, so that wait grows with it and should keep a bound of its own. A waiting process costs a queue look now and then and no cores. RISK: (1) a run whose writer has ended starts late and builds for nobody: today the limit ends it by accident. Needs: at its turn, start only if the session still lives, or leave it to builds --cancel. (2) A result can come an hour late and test newer sources than the writer meant: the sources are read at the start, not at the ask, so the end line should say how long it was queued (it does already). (3) More waiting tickets mean longer queues for those behind; the order stays first come first served, and matching builds share one compile. (4) After a user stop (KIT-T2495) the queued builds of ended agents would stand longer, so that ticket gets more weight. NOT A CURE for long waits: the wait itself came from the release build and the 7 minute test build in one target folder. RECOMMENDED: build it, with the session check of risk 1.

Built 2026-12-31. A build of a detached run keeps its place for 2 h (MOST_QUEUED_S), apart from the limit of the run, after the call and the turn of its agent ended; the result is read as before. While it waits the run looks every 30 s whether anybody wants it (kit-builds/src/owner.rs): it leaves the queue when its agent was stopped and not resumed within 10 min, or its session was closed for 10 min. An agent that merely ended its turn keeps the run. The 10 min cover the stop by accident: the longest slip so far was mended after 369 s. A real stop is not told apart sooner; builds --cancel ends such a run at once. The wait on the broken source of another writer keeps its own bound of 1200 s. In the last 12 h in marblequest 1 of about 240 runs was lost in the queue, and 5 waited over 600 s and ended well, so this saves lost places and not the waits themselves: those come from one shared target folder. Not covered: a plain foreground cargo call, whose process ends with its shell (280 s as before). Tests: kit-builds owner, kit-api tests/runs.rs (2 new).

## History
- [2026-12-07 20:43] (created) bug — build queue: a run started with builds --run gives up after about 280 s in the queue (exit 75, 'still queued, not started; run again') altho
- [2026-12-31 17:54] (status) todo → review
- [2026-12-31 17:56] (landed) 45bd0471 A queued run keeps its place for 2 h whatever its limit, and leaves once nobody wants it (implements KIT-T1804)
