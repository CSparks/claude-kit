---
id: KIT-T2751
title: kit-base test file_calls red on main 2027-01-02 (00:45, HEAD 175c6d96): five places, not three.
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2027-01-02T06:48:58Z
updated: 2027-01-02T06:48:58Z
---

## Description
kit-base test file_calls red on main 2027-01-02 (00:45, HEAD 175c6d96): five places, not three. hook-holder-beat/src/crate_paths.rs 1 unlisted (untracked, parked behind cfg(wip_added)); kit-broker/src/slots/landed_edits.rs 2 unlisted; hook-file-rules/src/crate_checks/records.rs 3 of 2 listed; hook-orient/src/cost.rs 6 of 3 listed (175c6d96, KIT-T2740); kit-build/ 62 of 54 listed. Root cause: nothing runs file_calls before a commit that adds a file call in another crate.

Checked as possible duplicates and judged different work (--not-dup): KIT-T2678, KIT-T2633

kit-bug-shape: cap:bug:kit-base-test-file-calls-red-on-main-2027-01-02-:2155ac06
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
2026-01-02 fix pass: landed_edits.rs and records.rs::crate_dir_of now go through kit_base::local_files. Left red: (1) hook-holder-beat/src/crate_paths.rs 1 (LocalPath .exists() at line 109): untracked, parked behind cfg(wip_added), claimed by agent afb30a54daf44ab07 of session d8e82047 (marblequest; session still active, agent quiet since 2027-01-01 11:16); the one-line fix is its owner's. (2) hook-orient/src/cost.rs 6 of 3: 175c6d96 (KIT-T2740 writer). (3) kit-build/ 62 of 54: stale_link.rs (391ab71c, KIT-T2717) holds 8 calls; its reads can go through local_files but its writes and deletes cannot, so it needs a list raise after review, outside this brief. hooks/README.md is held uncommitted by another writer: in the resume-check row replace 'context size never blocks a resume (KIT-D149, KIT-D158)' with 'a message that gives a new job to an agent at or over the handover size is not sent (KIT-D254); one marked [stop], [correction], [answer] or [write-handoff] passes, and size alone never blocks a resume of the work in hand (KIT-D158)'.

## History
- [2027-01-02 06:48] (created) bug — kit-base test file_calls red on main 2027-01-02 (00:45, HEAD 175c6d96): five places, not three.
