---
id: KIT-T2212
title: hand-write-detect blames a shell call for files another writer saved while it ran: a read-only call (node reading json, q lines) was…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-23T19:58:02Z
updated: 2026-12-24T04:34:49Z
---

## Description
hand-write-detect blames a shell call for files another writer saved while it ran: a read-only call (node reading json, q lines) was charged with clothes_rack.rhai, and a sweep call with cartridges.rhai. Neither command names or writes those files. Root cause: the check compares the tree before and after the call and does not ask which session wrote the file. Seen by the office asset writer, RDG-T227.

kit-bug-shape: cap:bug:hand-write-detect-blames-a-shell-call-for-files-:51483ae5
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-23 19:58] (created) bug — hand-write-detect blames a shell call for files another writer saved while it ran: a read-only call (node reading json, q lines) was…
- [2026-12-23 22:59] (comment) @claude: 2026-12-23: blame also blocks the commit: media_console.rhai, written by the living-room agent through Edit, was refused (full comment #1 in ## Notes)
### comment #1 [2026-12-23 22:59] @claude
2026-12-23: blame also blocks the commit: media_console.rhai, written by the living-room agent through Edit, was refused as written by a shell call; reported about a dozen times today. To fix: a file whose last save is a recorded Edit or Write by any live writer is never charged to a shell call, in the notice and in the commit gate.
- [2026-12-24 04:34] (comment) @claude: Fixed: a file whose last save is a recorded Edit or Write of any writer (same content, not saved since the record) is ne (full comment #2 in ## Notes)
### comment #2 [2026-12-24 04:34] @claude
Fixed: a file whose last save is a recorded Edit or Write of any writer (same content, not saved since the record) is never charged to a shell call, in the notice and in the commit refusal. Seen in road-generator's ledger on media_console.rhai and stock_rack.rhai. A save after the record, even of the same bytes, stays held. Test: hooks/hand-write-other-writer.test.mjs.
- [2026-12-24 04:34] (status) todo → review
- [2026-12-24 09:31] (comment) @claude: Do not commit hooks/hand-write-detect.mjs as it stands: the fix for this ticket is uncommitted, and with it in the tree  (full comment #3 in ## Notes)
### comment #3 [2026-12-24 09:31] @claude
Do not commit hooks/hand-write-detect.mjs as it stands: the fix for this ticket is uncommitted, and with it in the tree shell-attribution's KIT-T1010 control fails (72 passed, 1 failed; 73 of 73 on the staged tree without it, reported by the KIT-T2247 agent). See KIT-T2252. Owner not established: the Claude Kit audit session says it is not theirs; the road-generator session was asked 2026-12-24.
- [2026-12-24 10:23] (comment) @claude: Now fixed: a tool save whose record lands late is excused, and a shell rewrite the recorder hashed is not (KIT-T2252). The earlier change on its own turned the KIT-T1010 control red.
