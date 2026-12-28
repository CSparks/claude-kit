---
id: KIT-T2494
title: source-shell-write blames a shell call for files another live session wrote while it ran: a 167 s cargo test in groundswell was charged…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-28T01:23:59Z
updated: 2026-12-28T02:29:00Z
---

## Description
source-shell-write blames a shell call for files another live session wrote while it ran: a 167 s cargo test in groundswell was charged with rapid-game/rust/audio/rg-music/tests/exact.rs and tests/exact/voices_ends.rs, written by the voices writers

kit-bug-shape: cap:bug:source-shell-write-blames-a-shell-call-for-files:b5076b19
first seen in rapid-game. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause (27 December case): the writer's session (GrooveGrid 32f1526d) runs no kit hooks, so its heredoc write reached no record. Now its transcript's shell call releases a file when it ran while the file changed, may write, acts in this repo, names the file, and this command does not. Tests: hook-hand-write-detect unhooked (5 passed, the new case red without the fix), hand_write (17 passed). Not covered: an unhooked writer whose change is by a command naming no file, and a rewrite of the same bytes after its Edit landed (seen on 5 claude-kit files at 20:25:42, rewriter not found).

Real incident check: at the Post of the 27 December call the writer's heredoc row was about 50 KB before the transcript's end, inside the 512 KB read. Cost in a loaded debug build, 10 files over live transcripts: about 3 s for a 1 minute window and 5 s for 10 minutes, the same as before the fix, both far past the check's 150 ms budget (release not checked).

## History
- [2026-12-28 01:24] (created) bug — source-shell-write blames a shell call for files another live session wrote while it ran: a 167 s cargo test in groundswell was charged…
- [2026-12-28 02:29] (status) todo → review
- [2026-12-28 02:29] (landed) 10998d7d A file that an unhooked session's shell command wrote is not charged to the call beside it (implements KIT-T2494)
