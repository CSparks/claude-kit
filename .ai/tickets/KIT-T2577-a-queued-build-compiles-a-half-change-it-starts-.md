---
id: KIT-T2577
title: A queued build compiles a half change: it starts between two edits of one message.
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T16:54:57Z
updated: 2026-12-29T17:02:31Z
---

## Description
A queued build compiles a half change: it starts between two edits of one message. 2026-12-29 marblequest, runs vbmh 9313 y4eu i5cs failed on table.rs:77 and land.rs:103-112. Writers a31d8b98 (table.rs, message xgCs56) and a1f661bc (land.rs, message o1cAhG) each sent use and definition in ONE message. Hook admits edit 1 at once (16:27:57, 16:28:02, inside the build's quiet time, no hold); build takes its hold about 16:28:04, waits 55 s only for the marks of edit 1; edit 2 of each message is judged only after edit 1 lands (16:28:12, 16:28:59), finds the hold, is refused after 240 s. vbmh compile_start 16:29:05 on the half tree; the three later runs compiled the same tree. Cause: kit-build gate gives quiet time only after edits it parked for, not after admitted edits it waits for in wait_for_admitted (KIT-T2506, KIT-T2531, KIT-T2562). Second gap seen: a detached build's broken crate is marked only when someone reads its result, so no fix turn held the next builds.

kit-bug-shape: cap:bug:a-queued-build-compiles-a-half-change-it-starts-:06ac95c4
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause: the gate gave a queued build its quiet time only after edits it parked for; an edit already let through was waited for with the hold written, so the next edit of the same message found the hold. Fix in kit-build/src/window_gate.rs: the gate parks on those marks too (no hold, no cores, capped like any edit wait) and gives one quiet time after they land; a mark standing later is waited out as before. Red first then green: kit-build/tests/admitted.rs the_next_edit_of_the_message_lands_before_the_compile_starts; admitted 8, queue 6, quiet 10, edits_first 8, round 12 passed; cargo check clean. Not covered, not built: a detached build's broken crate is marked only when its result is read, so no one-turn hold stood before the three later builds; a message slower than 15 s from its first landing to its last edit can still be split.

## History
- [2026-12-29 16:54] (created) bug — A queued build compiles a half change: it starts between two edits of one message.
- [2026-12-29 17:02] (status) todo → review
