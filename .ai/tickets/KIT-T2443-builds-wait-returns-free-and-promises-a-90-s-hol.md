---
id: KIT-T2443
title: builds --wait returns free and promises a 90 s hold, but another writer's cargo build that starts in the same second gets through, so the…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T18:17:01Z
updated: 2026-12-27T20:13:34Z
---

## Description
builds --wait returns free and promises a 90 s hold, but another writer's cargo build that starts in the same second gets through, so the whole edit batch sent next is refused by checkout-holder. Seen 2026-12-27 18:15:59Z in marblequest: wait returned free at 18:15:59Z, pid 48700 (writer aee649e3e3ec2dcf9, attack_review build) started at 18:15:59Z, 10 edits refused. Cause: the hold is written after the free check, not atomically with it; the build start does not re-check the hold.

kit-bug-shape: cap:bug:builds-wait-returns-free-and-promises-a-90-s-hol:2e5ef0d2
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed in 47d208ca. Two causes. (1) The wait read the holds and opened its window afterwards; a build that started between the two saw neither. The wait now opens its window before each reading, and a build that has written its hold reads the windows again and gives the hold back when an edit that began before it asked is waiting. One of the two always sees the other. (2) A build already queued when the wait began goes first under KIT-D236, so a free answer in the moment between two builds was raced and lost. The wait now stays until such a build has gone through when it can start at once (its folder free, its cores free, not parked). Builds that ask later stay behind the wait, so it ends. A wait that reaches its cap keeps its place for 90 s. Cost: with several builds queued first, a wait reaches its cap more often and says so, where it used to answer free and the batch was refused.

Same change: `builds` names programs outside every held build that use 2 cores or more. First live reading, 2026-12-27 about 19:59Z: module-ea38e757cc0c58ff.exe 10.6 cores, MsMpEng.exe 2.1. The sample adds about 5 to 7 s to the readout, only while a build holds or waits.

The test phase does not hold the target folder. Cargo lets its lock go once the compile ends, and the queue already ignores a hold in its test phase (lockHolder in build-wait-reason.mjs). Seen live at 19:57:48Z and 19:58:26Z: pid 41700 in "running tests" while pid 46152, then 43640, compiled in the same marblequest folder. At the moment reported, the six builds waited for another compile, not for 41700. A test run does still charge 2 cores.

Tests: build-wait, build-parked, build-slot, build-queue, write-window, build-status and outside-load, 65 passed, 0 failed.

KIT-T2448 and KIT-T2456 report the same fault. The part of KIT-T2456 that asks the hold to stop builds already queued is ruled out by KIT-D236.

Correction: no readout was taken at 13:56 local itself. The nearest one, 13:57:48, shows the folder held by the compiling pid 46152 while 41700 ran its tests; that the same held at 13:56 is inferred. Live on runtime 47d208ca at 20:09Z: a wait answered free, and builds named blocks-2be21d8b3e43b5d7.exe at 9.8 cores outside the budget.

Correction to the two notes above on pid 41700, from every readout in today's transcripts. It did hold the marblequest folder, from 19:39:51Z to about 19:56Z, and it was compiling, not testing: 19:40 to 19:43Z one rustc at 2.6 to 3.0 cores, then 19:45 to 19:56Z one to three rustc sharing 0.0 to 0.4 of a core. It reached its test run at about 19:56:37Z and the folder was free from then on: other builds compiled in it while its tests ran. So the lock was a real compile starved of CPU for about 11 minutes, and letting the lock go at the test phase already happens. "12 s of CPU" is the time of the processes alive at that moment, not of the whole build.

Starvation itself is not fixed: kit builds run below normal priority on purpose, so any normal-priority program outside the budget wins. Changing that is a decision.

Limit of the wait: it stays behind an earlier build only when that build can start at once. An earlier build that still waits for cores or for the folder lock lets the wait answer free, and may start seconds later and refuse the batch. KIT-D236 lets it start. The 11 s and 3 s gaps of KIT-T2456 may be this case, so that ticket stays open.

The readout reads the holds again after its CPU sample, so a build that started during the sample is not called outside the budget (the 20:09Z reading listed three rustc.exe that way). No ticket ordered this readout; it came from the coordinator's message with KIT-T2443.

## History
- [2026-12-27 18:17] (created) bug — builds --wait returns free and promises a 90 s hold, but another writer's cargo build that starts in the same second gets through, so the…
- [2026-12-27 20:02] (landed) 47d208ca A wait for a build and a build's start can no longer both win, and builds names heavy programs outside the budget (imple
- [2026-12-27 20:13] (status) todo → review
