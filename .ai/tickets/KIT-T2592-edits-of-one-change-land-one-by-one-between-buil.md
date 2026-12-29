---
id: KIT-T2592
title: edits of one change land one by one between builds: marblequest 2026-12-29 13:05 to 13:26, agent a31d8b98 sent 13 edits in one message…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T19:25:32Z
updated: 2026-12-29T19:25:32Z
---

## Description
edits of one change land one by one between builds: marblequest 2026-12-29 13:05 to 13:26, agent a31d8b98 sent 13 edits in one message (editor/native.rs, mod.rs, barriers.rs, tests.rs); they landed over more than 10 minutes, 2 to 4 per gap, and in between every build of the crate failed on the half (native.rs 'place' not found), including run-20261229192001-gc3g of another writer, and held the next edits again. Root cause: the hold lets a waiting edit in per file and per gap; a new build may start between two edits of the same message although the rest of that message is waiting. Wanted: when the first edit of a message lands, no build that reads any file of that message starts until all of them are in

kit-bug-shape: cap:bug:edits-of-one-change-land-one-by-one-between-buil:39430719
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Handoff (a5008, 14:05): uncommitted in kit-store subagent_transcript.rs, hook-holder-beat (whole_message.rs, lib.rs, edit_wait.rs, tests/one_message.rs), kit-broker admitted_edit.rs, hook-tool-write-record (lib.rs, tests/unmarked.rs), kit-build (window_gate.rs, run.rs, tests/message_marks.rs). Green: all hook-holder-beat tests, unmarked + port. NOT green yet after the last window_gate/run.rs edit (is_message_mark): kit-build message_marks, admitted, round, queue, edits_first, known_break, run; the last combined run timed out. Run one test file per call, then commit, push, publish. run.rs is over 300 lines.

## History
- [2026-12-29 19:25] (created) bug — edits of one change land one by one between builds: marblequest 2026-12-29 13:05 to 13:26, agent a31d8b98 sent 13 edits in one message…
