---
id: KIT-T2562
title: Process failure (MAR-T079, 2026-12-29): a writer sent the edit that removed a function and the edits that moved its callers in one batch,…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T11:18:46Z
updated: 2026-12-29T13:24:37Z
---

## Description
Process failure (MAR-T079, 2026-12-29): a writer sent the edit that removed a function and the edits that moved its callers in one batch, removal first; removed-in-use refused the removal, the rest landed, and the crate did not compile until the resend (about 3 minutes). Root cause: in one batch a refused edit does not stop the ones after it. Prevention wanted: when removed-in-use refuses an edit, hold the later edits of that crate in the same batch, or say in the refusal that they still landed.

kit-bug-shape: cap:bug:process-failure-mar-t079-2026-12-29-a-writer-sen:ff3b9150
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Handoff (2026-12-29 07:12, agent a5008c74259d7c5c2). KIT-T2562 and KIT-T2565 are handled together. Written, NOT compiled, NOT tested, NOT committed (no cargo builds until about 07:45).
Already cured: T2562 by 2f170665 (after a removed-in-use refusal the later edits of the message are refused); T2565's first-edit race and "no way to pass a file on" by ef2d502c (writers admitted one at a time; a writer's own claim never refuses it; claims --done).
Still open for T2565 and now written: a same-file refusal did not hold the rest of the message. rust/crates/hook-holder-beat/src/lib.rs refuse_logged now does; the follow-on refusal text says an edit that does not depend on it can go in a new message.
Tests added in rust/crates/hook-holder-beat/tests/one_message.rs: a_function_removed_ahead_of_its_callers_takes_the_whole_message_with_it (T2562's case) and a_file_another_writer_holds_is_refused_from_the_first_edit_and_the_rest_waits (T2565); the simultaneous case is one_writer.rs writers_judged_at_once_get_one_admission.
Next, one call each in rust/: cargo test -p hook-holder-beat --test one_message; then --test one_writer, wait, removal, running_build, batch_over; cargo test -p hook-shell-writes --test hold; cargo check -p hook-holder-beat; last, before publish and on a quiet machine, --test port keeps_its_budget. Then commit and push, and set both tickets to review.

Tested 07:22: one_message 6, one_writer 3, port 4 (time budget within 100 ms), wait 15, running_build 10, removal 6, batch_over 2, hook-shell-writes hold 17 and shell_writes 8, kit-broker build_globs 1. The budget failure was build_globs.rs compiling its globs on every ask (about 18 ms each in a test build, several per edit); they are now compiled once.

## History
- [2026-12-29 11:18] (created) bug — Process failure (MAR-T079, 2026-12-29): a writer sent the edit that removed a function and the edits that moved its callers in one batch,…
- [2026-12-29 13:24] (status) todo → review
