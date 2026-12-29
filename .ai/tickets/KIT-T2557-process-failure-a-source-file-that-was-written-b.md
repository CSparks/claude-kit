---
id: KIT-T2557
title: process failure: a source file that was written but not linked was linked into the shared crate (mod line plus register call) with no…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T09:35:36Z
updated: 2026-12-29T09:35:36Z
---

## Description
process failure: a source file that was written but not linked was linked into the shared crate (mod line plus register call) with no check of it first, and broke marblequest for every writer for some minutes (editor/native/barriers.rs, E0308 Finish::Ground now takes a value). Root cause: the hint to compile an unlinked file under a wip cfg is printed only when the file is WRITTEN; nothing is printed when an Edit adds the mod line of an old untracked file that no build has ever compiled. Prevention: on an Edit that adds a mod line naming a file no build has compiled, print the wip cfg check command or refuse until it has run.

kit-bug-shape: cap:bug:process-failure-a-source-file-that-was-written-b:b7334ce6
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed with KIT-T2558 in cd8e8f2b and 78a16434, not yet published. What existed: the crate check's record, asked at hand-back, at stop and on a refused edit, never when an edit landed, so it came after other writers' builds. Now asked at the edit (broken-crate-notice): a note at the first edit of a crate's src since the writer's last passing check, and at each mod line linking a file with no private-check pass newer than the file (that pass is kept in its own slot, outside the check record, because a private compile must not mark or clear a crate). A note, not a refusal: a file split out of another cannot be checked behind a cfg line. It shortens the window; only holding edits would close it, and that waits on the edits-first switch. Time, debug build on a loaded machine, 500-line record: 23-29 ms for a linking edit, 13 ms for a plain one; no release number taken. Tests: notice unchecked 8, notice 8, crate-check noted 8 and port 8 passed.

## History
- [2026-12-29 09:35] (created) bug — process failure: a source file that was written but not linked was linked into the shared crate (mod line plus register call) with no…
- [2026-12-29 10:00] (landed) cd8e8f2b An edit of a shared crate is answered when no check covers it, and a linked file nothing compiled is named (implements K
- [2026-12-29 10:05] (landed) 78a16434 The linked-file note reads the whole earlier file, and a filtered or detached private check counts (implements KIT-T2557
