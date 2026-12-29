---
id: KIT-T2531
title: process failure (marblequest, power items agent, 2026-12-29 04:49Z): a shared struct's field was renamed in easel.rs before its user in…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T05:14:22Z
updated: 2026-12-29T05:14:22Z
---

## Description
process failure (marblequest, power items agent, 2026-12-29 04:49Z): a shared struct's field was renamed in easel.rs before its user in view/mod.rs was sent; two arriving messages dropped the rest of the parallel batch, and the crate stayed broken for five other agents. Root cause: a batch of parallel edits is not atomic when a message interrupts it, and the edits were ordered definition first. Prevention wanted: when a message interrupts a batch, the harness note or the crate-check names the unsent edits of the half edited crate; writers order edits so each one compiles alone

kit-bug-shape: cap:bug:process-failure-marblequest-power-items-agent-20:d6c5349d
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Findings and fix (2026-12-28 evening; log times UTC).

The telling existed: broken-crate-notice (every tool call) tells the writer named in the mark, once per mark. It acted both times: the items writer at 04:50:17, the overworld writer at 05:03:06 and 05:15:34. What it lacked: it did not say which of the writer's edits had not landed, it said nothing again after a later refusal, it named only the first error, and a failed `builds --run` check made no mark at all (fixed under KIT-T2466).

What drops the batches: the harness answers every unsent call with "This call has not run, because a message for you came first" when a message arrives. Seen 04:49:09, 04:52:55 and 05:14:11; the last two messages were the coordinator's own notes that the game did not compile. A note to a writer who is mid-fix cuts the fix in half. No hook sees a dropped call; only the transcript holds it.

Changed: the notice lists the further errors and the writer's refused or dropped edits of that crate (read from the end of its transcript), and speaks again after a later refusal; the notice and the refused-edit note give the order (add the new name, move users, drop the old); the build rules every writer starts from carry it in one short line. No waiting rule changed. The declared batch is not built.

The two later cases and the question "careless or cut apart" (log times UTC, from the agent transcripts and the build log, one message's edits run one after another).

sound (hits.rs, make.rs, table.rs without their mod.rs lines) and floor (laid, rooms.rs:124), both failing run-20261229052031-vr9o: CUT APART BY THE KIT. That build asked 05:20:35 and closed the sources 05:27:57. The sound message (32 edits) was sent 05:24:49-05:27:35, its edits ran from 05:27:35, hits.rs at 05:27:56-58, mod.rs not yet. The floor message (18 edits) was sent 05:23:10-05:23:47, ran from 05:27:48, rooms.rs not yet. Another build (asked 05:20:25, closed 05:27:37) did the same. Both builds were queued before the messages existed.

walls, 05:02 (edges.rs:192, veil/sight.rs:183): cut apart by the kit. 27 edits sent 05:00:09-05:00:42, ran 05:00:44-05:04:19. Builds asked during the message (05:00:50, 05:01:48, 05:02:00, 05:02:33) closed the sources between its edits and failed.

items (04:49), walls 23:16 local (05:05-05:16), overworld belt change: not a build start. Items: the rest of the message was dropped by an arriving message at 04:49:22. Walls: the 05:04:53 message landed 0 of 31 (held files, then the whole batch refused); the 05:15:05 message landed 1 of 24, one refused after 240 s, 22 dropped by a message. Overworld: plant.rs was written in a message of its own (05:08:03), its users sent in the next (05:10:11), which was refused and then dropped at 05:14:11. That one is ordering by the writer.

Does KIT-D236 already cover it? Only part. It says a build waits for edits already under way when it asked. Read so that a sent message's remaining edits count as under way, it covers the walls 05:02 case (builds asked after the message began). It does not cover the sound and floor failures: that build asked 3 to 4 minutes before those messages were sent, and D236 names compiling a half-made edit as an accepted cost. Preventing those needs a ruling: a message's edits, once the first has landed, finish before an already queued build starts, with a cap (the declared batch, 60 s). Nothing built.

Main-thread messages against the five breaks (transcripts, UTC; a message is delivered when the call in progress returns, and drops the calls still waiting)

Held: in each of the five, a message stood between edits that landed (or were waiting) and edits that did not.
- items: sent 04:46:33, dropped at 04:49:09 (10 in, 2 dropped); again 04:52:14 -> 04:52:55 (3 in, 4 dropped); the ice writer 04:52:16 -> 04:52:55 (3 in, 15 dropped).
- overworld: sent 05:11:58 ("finish them first"), 05:14:11 (0 in, 4 of 5 dropped).
- walls 23:16: sent 05:16:44 ("finish it first"), 05:20:00 (1 in, 22 dropped). The 23:02 walls break had no drop; a build closing between edits caused it.
- sound: sent 05:28:49 ("the crate is broken"), 05:31:21 (15 in, 17 dropped, mod.rs among them).
- floor: sent 05:28:51 ("finish it"), 05:31:21 (14 in, 4 dropped, rooms.rs among them).
So for sound and floor the earlier note is half the story: queued builds cut the batch first, then the message about the break dropped the very edits that mended it.
KIT-D240 and KIT-D241 read: neither changes the conclusion on builds.

Prevention built: a message to an agent whose edits are sent and not yet in is refused with their names, to be sent again (hook-resume-check). Waiting inside the call was not chosen: an edit can be held 240 s. The other choice needs nothing: the agent already gets "has not run" on each dropped call and the broken-crate notice lists them. Not covered: background-task notices and messages the harness delivers itself.

Qualification of the note above: the message was not the first cause in four of the five. In the overworld, walls 23:16, sound and floor cases the message was itself the "your change breaks the build" one, so it lengthened a break that had already happened; only the items message of 04:46:33 came ahead of any break notice. First failing check times were not lined up beside each send time in this pass. The message hold therefore does nothing for breaks started by a build closing between edits (sound, floor, walls 23:02): those still need his ruling.

2026-12-29: no JavaScript twin written. hooks/legacy/README.md says nothing runs the old scripts and a change there changes no session.

2026-12-29: hook-resume-check parity (old script beside the port) and open_batch run and pass, so no old-script twin is owed by a test.

2026-12-29: the race at 06:17:13Z, from the hook times: the recipient's Edit was let through at 13.425, the send was judged at 14.031, the edit landed at 15.549, and two more calls written after the send were dropped. The edit was in flight but evidently not yet in the transcript the check reads. The check now also holds a message while the write guard's mark of a landing edit stands for the recipient. Still open: a message that falls between two edits of one batch, when none is in flight and the next is not yet written. Tests: hook-resume-check open_batch 1, parity 2. Not published.

## History
- [2026-12-29 05:14] (created) bug — process failure (marblequest, power items agent, 2026-12-29 04:49Z): a shared struct's field was renamed in easel.rs before its user in…
- [2026-12-29 05:28] (landed) 3a738538 The writer of a broken crate is told its edits that never landed (implements KIT-T2531)
- [2026-12-29 06:00] (landed) 5bbab19f A message waits while the recipient's edits are out, so it cannot drop half a change (implements KIT-T2531)
- [2026-12-29 07:14] (landed) b4d7a9f2 A message also waits for an edit that is landing and not yet written in the transcript (implements KIT-T2531)
