---
id: KIT-T2384
title: framework-drift-stop blocks every closing reply of a coordinator while its own live subagents are writing the listed framework files: 4…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T04:00:04Z
updated: 2026-12-26T04:14:47Z
---

## Description
framework-drift-stop blocks every closing reply of a coordinator while its own live subagents are writing the listed framework files: 4 blocks on 2026-12-25 in road-generator, three of them with every listed file held by a live or just-ended agent. The message itself prints them as in progress, then still blocks. Wanted: files held by an agent live in this session count as in progress and do not block; files whose agent has ended or is stopped still do

kit-bug-shape: cap:bug:framework-drift-stop-blocks-every-closing-reply-:b31b8d58
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause: framework-drift-stop read the last 256 KB of an agent transcript to tell whether its turn was over, and took a tail with no whole row for ended. A screenshot result row is often larger (88 such rows in abe9f14c's transcript, up to 6 MB), so a live asset writer's files left the in-progress list and held the reply. Fixed in 90df98d2: the tail widens until a row says. Blocking on files no live agent holds is unchanged. Test: hook-framework-drift-stop tests/in_progress.rs a_running_agent_whose_newest_row_is_a_large_tool_result_still_has_its_file_in_hand (7 passed).

Cause not confirmed on the real block: the tail fix covers a large newest row, but the transcript state at the moment of the block was not replayed. A done row followed by a resumed row does not count as cut off (only killed, stale, error do). The door writer's 20 crafted files were written with Write/Edit, so they are credited. If the list omits a live agent again, replay that moment.

## History
- [2026-12-26 04:00] (created) bug — framework-drift-stop blocks every closing reply of a coordinator while its own live subagents are writing the listed framework files: 4…
- [2026-12-26 04:02] (landed) 90df98d2 A live agent whose newest transcript row is a picture is still running (implements KIT-T2384)
- [2026-12-26 04:14] (status) todo → review
