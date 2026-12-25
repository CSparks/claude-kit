---
id: KIT-T2336
title: Process failure (asset writer on RDG-T228): Write replaced the tracked rg-buildings/src/facade/buttresses.rs, believed to be a new file,…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-25T21:05:14Z
updated: 2026-12-25T21:19:19Z
---

## Description
Process failure (asset writer on RDG-T228): Write replaced the tracked rg-buildings/src/facade/buttresses.rs, believed to be a new file, while the writer's own baseline build of that crate was running, and left the crate naming undeclared modules for several minutes. Root cause: after a context compaction the summary did not say which planned file names already exist, and Write on a file read before the compaction does not say it replaces a tracked file. Prevention: Write over a tracked file whose content was last read before a compaction should name it as tracked and ask for a fresh Read, and refuse while the same writer has a queued or running build of that crate. Restored by hand; the build had not reached the crate. destructive-command correctly refused git restore.

kit-bug-shape: cap:bug:process-failure-asset-writer-on-rdg-t228-write-r:74e86020
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Prevention in the live Rust pre-write (check unread-overwrite): a Write over a file in the git index is refused when the agent's transcript holds a compaction with no Read of that file after the newest one. Test: rust/crates/hook-pre-write/tests/unread_overwrite.rs (5 passed; pre_write.rs 5 passed). Cost: an Edit, a new path and an untracked file read no transcript; a Write over a tracked file walks the transcript from its end, 16 ms median, 105 ms worst over 16 real subagent transcripts of this session up to 100 MB (release build, CPU 72 percent, so an upper bound, not a benchmark); no program starts. Not built: the refusal while the same writer has a build of that crate running (not in the brief). hooks/pre-write.mjs (broker gate only) is unchanged.

Follow-up: a transcript walked with no compaction is remembered by length, so only appended lines are walked afterwards. The first walk of a never-compacted transcript stays whole: 105 ms worst on a 79 MB one, once per transcript per service life, and only on a Write over a tracked file. The submodule where the incident happened is covered: index_blobs on rapid-game lists rg-buildings/src/facade/buttresses.rs. unread_overwrite.rs 6 passed.

## History
- [2026-12-25 21:05] (created) bug — Process failure (asset writer on RDG-T228): Write replaced the tracked rg-buildings/src/facade/buttresses.rs, believed to be a new file,…
- [2026-12-25 21:19] (status) todo → review
- [2026-12-25 21:19] (landed) 909f487b A Write over a tracked file not read since a compaction is refused (implements KIT-T2336)
