---
id: KIT-T2567
title: claims done: a subagent in auto mode cannot release its own file.
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T13:30:25Z
updated: 2026-12-29T13:44:46Z
---

## Description
claims done: a subagent in auto mode cannot release its own file. The claims release gate rewrites the call to add a one-time stamp; auto mode gives no verdict on a rewritten call and asks to send it again as rewritten; the resent call holds the stamp variable, which the same gate refuses for a subagent (STAMP_WORDS in release_match.rs, seen 2026-12-29 07:30 on 1519b333). The main thread passes. Fix wanted: a resent call that carries the valid stamp this gate issued for this writer passes.

kit-bug-shape: cap:bug:claims-done-a-subagent-in-auto-mode-cannot-relea:81592d21
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed in 5ee15624 without widening the gate: a plain done call passes unchanged and the hook records caller and files (a done record in the private turn state, 60 s, spent once; dropped when another check refuses the call); the script reads it. Any other done form is refused. Residual: a record is tied to the files, not to the one call, so a script run the gate does not see could spend a waiting record for the same files; it releases only what that writer asked for, and two writers on record for the same files release neither. Tests: release gate parity 10 and cost 2, done test 17, the other claim tests exit 0, holder one_writer 3, one_message 6, port 4 (one failed once, passed on two reruns), kit-store agent claims 2.

Published 358c9c55; the hook service answers. Tried live as a subagent: the plain done call on a scratch file released it on the first send.

c0a76086 closes two holes found in review of 5ee15624: a done flag held in a variable or piped into a shell passed unrecorded, and a subagent could write a record through the new exports. Release gate parity 10, done test 19. Published; the live subagent call released a scratch file.

Coordinator accepted the remaining point, no decision from Chris needed: a waiting record can only release what its writer asked to release, so nobody else loses a claim.

## History
- [2026-12-29 13:30] (created) bug — claims done: a subagent in auto mode cannot release its own file.
- [2026-12-29 13:44] (landed) 5ee15624 Leave a plain `claims --done` as written and record its caller (implements KIT-T2567)
- [2026-12-29 13:44] (status) todo → review
- [2026-12-29 13:44] (landed) 358c9c55 Record the tests of the plain done call (implements KIT-T2567)
- [2026-12-29 13:46] (landed) c66e343d Note the live check of the plain done call (implements KIT-T2567)
- [2026-12-29 13:54] (landed) c0a76086 Judge every spelling of the done flag, and refuse a subagent the record functions (implements KIT-T2567)
- [2026-12-29 13:56] (landed) d0730c46 File the flaky port test and note the two closures (implements KIT-T2567)
