---
id: KIT-T2666
title: crate-check: a broken crate's notice reaches writers who did not edit the failing file.
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-31T16:43:08Z
updated: 2026-12-31T17:33:32Z
---

## Description
crate-check: a broken crate's notice reaches writers who did not edit the failing file. Seen 2026-12-31 in marblequest: examples/arrive_run.rs:99 (worker a4c26e2f's file) was reported as possibly broken by all six writers of the crate ('which edit broke it cannot be told'), though the error names the file and the write record names its only editor. Wanted: name the editor of the file in the error; others get at most one line that they are not the cause.

kit-bug-shape: cap:bug:crate-check-a-broken-crate-s-notice-reaches-writ:c7aeb07b
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Built 2026-12-31 (hook-file-rules/src/broken_crates). Where several writers edited a crate since it last compiled, those who edited the failing file are named: they get the full notice, the others one line that it is not theirs, and their stop is no longer refused for it. The one line asks them to speak up if they changed something that file uses, because an error can come from an edit elsewhere. With no recorded editor of the failing file all are told as before. Left as it was: a build of any possible writer is not kept waiting on the break (kit-build known_break). Tests: broken_crates tests (3 new), hook-broken-crate-notice notice, hook-crate-check noted.

## History
- [2026-12-31 16:43] (created) bug — crate-check: a broken crate's notice reaches writers who did not edit the failing file.
- [2026-12-31 17:16] (landed) 58f0133e A broken crate is put to whoever edited the failing file; its other writers hear one line (implements KIT-T2666)
- [2026-12-31 17:33] (status) todo → review
