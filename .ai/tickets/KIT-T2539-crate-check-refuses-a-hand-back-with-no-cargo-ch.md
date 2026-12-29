---
id: KIT-T2539
title: crate-check refuses a hand-back with 'no cargo check after your last edit' although the agent ran cargo check -p marblequest --lib --tests…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T06:58:15Z
updated: 2026-12-29T06:58:15Z
---

## Description
crate-check refuses a hand-back with 'no cargo check after your last edit' although the agent ran cargo check -p marblequest --lib --tests after its last edit (exit 101, output redirected to target/mar81-r4-check.txt), and every error is in files other live writers are editing. A failed check whose errors name none of the agent's own files should let it hand back, naming the files; otherwise it can only retry until the others finish.

kit-bug-shape: cap:bug:crate-check-refuses-a-hand-back-with-no-cargo-ch:93d42114
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
2026-12-29: reproduced and fixed. Cause: the check's output went to a file, the call said only exit=101, so NOTHING was recorded and the stop said 'no cargo check after your last edit'. Now the file is read when the call itself says nothing of the failure, and a failed check whose every error is in a file another live writer has claimed, none of which this writer edited, owes this writer nothing (the message at the check still names those files and writers). Limit: errors further on in the writer's own files can be hidden behind the first ones. Tests: hook-crate-check noted 8, port 6; hook-file-rules an_edited_crate 1. Not published.

## History
- [2026-12-29 06:58] (created) bug — crate-check refuses a hand-back with 'no cargo check after your last edit' although the agent ran cargo check -p marblequest --lib --tests…
- [2026-12-29 07:08] (landed) 26b04efc A check that failed only in other writers' files lets its writer hand back (implements KIT-T2539)
