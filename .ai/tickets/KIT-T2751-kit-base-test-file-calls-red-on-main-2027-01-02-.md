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
2027-01-02 fix pass (commit 76329759): landed_edits.rs and records.rs::crate_dir_of now go through kit_base::local_files.

Left red, three places:
1. hook-holder-beat/src/crate_paths.rs, 1 call (line 109, `.exists()` on a `LocalPath`, so it already uses the shared reader). The file is untracked and parked behind cfg(wip_added), so a clean main is not red for it. Claim: agent afb30a54daf44ab07 of session d8e82047 (marblequest); the session is still active, the agent's transcript ended 2027-01-01 11:16.
2. hook-orient/src/cost.rs, 6 of 3 listed: committed in 175c6d96 (KIT-T2740).
3. kit-build/, 62 of 54 listed: inferred to be stale_link.rs (391ab71c, KIT-T2717), whose 8 calls match the gap. Its reads can go through local_files, its writes and deletes cannot, so it needs a list raise after review.

hooks/README.md carries uncommitted edits (no claim names it; file time about two and a half days old). When it is committed, in the resume-check row replace "context size never blocks a resume (KIT-D149, KIT-D158)" with "a message that gives a new job to an agent at or over the handover size is not sent; one marked [stop], [correction], [answer] or [write-handoff] passes, and size alone never blocks a resume of the work in hand (KIT-D254)".

Fixed in ecf00d72: cost.rs reads through local_files; kit-build is down to its real count 49. kit-build calls that cannot use the reader, in the new stale-link code: stale_link.rs remove_file of a stale library, create_dir_all and write of the cleared-record. The lock open moved to local_files::open (lock test passes). Not in that commit: hook-holder-beat/src/crate_paths.rs (untracked, another writer) and kit-store/src/rules/add.rs, render.rs (another writer's work in progress).

## History
- [2027-01-02 06:48] (created) bug — kit-base test file_calls red on main 2027-01-02 (00:45, HEAD 175c6d96): five places, not three.
- [2027-01-02 07:05] (edit) Notes replaced
