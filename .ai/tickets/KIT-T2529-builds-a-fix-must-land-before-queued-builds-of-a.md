---
id: KIT-T2529
title: builds: a fix must land before queued builds of a broken crate.
type: feature
status: todo
priority: medium
milestone:
labels: [kit-feature]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T02:12:45Z
updated: 2026-12-29T02:12:45Z
---

## Description
builds: a fix must land before queued builds of a broken crate. 2026-12-29 02:10Z marblequest: edits fixing the 5 compile errors (floor/figures.rs, render/edges.rs) waited for running builds while the queue started the next doomed build at once; four builds in a row failed on the same errors, and the fixes were starved up to 4 min each. Wanted: when the crate is marked broken, waiting edits go before the next queued build, queued builds of that crate hold until an edit lands in it, and builds --cancel <run id> ends a run of one's own (there is no cancel today).

kit-bug-shape: cap:feature:builds-a-fix-must-land-before-queued-builds-of-a:a38a06d2
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Published ec27c463 (commits b2a80248, ec27c463). builds --cancel <run id>: live; checked live with a ping run (cancelled after 11 s). Waiting-edits-first and hold-builds-of-a-broken-crate: built and tested behind the budget-file switch edits_first, OFF, because it goes beyond KIT-D236 (Chris: only edits already under way hold a build) and KIT-D238 (one named file, once, 90 s); turning it on needs his answer. Gap seen, not fixed: the broken-crate marker is written by the hook after the failing build call returns, so the next queued build of that crate can start before the mark exists. Not covered: the Node runner reads the new ticket field but does not stand aside itself.

03a04a9c closes the mark-timing gap listed as open above: the runner notes a failed compile before it lets go of the sources. The switch edits_first stays off.

## History
- [2026-12-29 02:12] (created) feature — builds: a fix must land before queued builds of a broken crate.
- [2026-12-29 03:01] (landed) b2a80248 A session ends its own build runs with builds --cancel (implements KIT-T2529)
- [2026-12-29 03:06] (landed) ec27c463 A switch lets waiting edits and the fix of a broken crate go before queued builds (implements KIT-T2529)
- [2026-12-29 03:14] (landed) 03a04a9c A fix that landed before the broken mark was written counts (implements KIT-T2529)
