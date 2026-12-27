---
id: KIT-T2449
title: builds in one crate wait up to 630 s for another writer's edit, while a foreground call lives about 170 s, so with several writers in one…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T18:54:25Z
updated: 2026-12-27T20:11:31Z
---

## Description
builds in one crate wait up to 630 s for another writer's edit, while a foreground call lives about 170 s, so with several writers in one crate a build's call ends before the build starts and the agent ends its turn. Measured 2026-12-27 18:11Z: 13 marblequest builds of 3 cores each parked on edits, oldest 792 s, with 10 of 14 cores charged; the core count was not the cause (KIT-T1789, KIT-T1856). Needs a ruling from Chris before any change: a shorter wait, or honouring only an edit begun before the build asked, trades against the protection of KIT-T1175 and KIT-T1408.

kit-bug-shape: cap:bug:builds-in-one-crate-wait-up-to-630-s-for-another:777617ff
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Landed in 7ea5ade4 and published 2026-12-27 19:24Z (KIT-D236). A build waits only for edits begun by the time it asked and not yet landed. The 30 s gap that followed a landed edit of a batch (KIT-T1219) no longer holds any build. Tests: 73 broker tests, build-wait 7, build-write-hold and write-batch all pass, kit-broker slots::tests_files 6, hook-holder-beat port 4.

Measured effect on refused edits (Edit and Write calls of MarbleQuest agents, transcripts, refusals that name a running build): 17Z 93 of 679 (14%), 18Z 115 of 275 (42%), 19Z before the publish 54 of 140 (39%), after it 60 of 101 (59%). Refusals became more frequent. A batch refused whole counts each edit, one busy half hour is a small sample, and the CPU was also short in it (KIT-T2443), so the size of the rise is uncertain, its direction is not. The refusal itself was not loosened. KIT-T2443 stops a wait from answering free in front of a queued build that asked first.

Later sample, 20:09Z: 0 of 40 edits refused after 20:00Z. After the publish that makes 60 of 141 (43%) against 54 of 140 (39%) and 115 of 275 (42%) before it, so no lasting rise is shown; the 59% was one busy half hour. Part of the later sample already ran near the publish of KIT-T2443 (20:06Z). Watch it.

## History
- [2026-12-27 18:54] (created) bug — builds in one crate wait up to 630 s for another writer's edit, while a foreground call lives about 170 s, so with several writers in one…
- [2026-12-27 19:01] (status) todo → doing
- [2026-12-27 19:18] (landed) 7ea5ade4 A build waits only for another writer's edits that were under way when it asked (implements KIT-T2449, KIT-D236)
- [2026-12-27 20:11] (status) doing → review
