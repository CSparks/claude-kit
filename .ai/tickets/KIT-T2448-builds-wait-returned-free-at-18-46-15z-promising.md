---
id: KIT-T2448
title: builds --wait returned free at 18:46:15Z promising a 90 s hold, yet another writer's queued cargo test (pid 31012) started compiling the…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T18:46:57Z
updated: 2026-12-27T20:13:42Z
---

## Description
builds --wait returned free at 18:46:15Z promising a 90 s hold, yet another writer's queued cargo test (pid 31012) started compiling the same crate at 18:46:15Z, so the first edit of the batch was refused by checkout-holder: the hold is taken after the queue release, not atomically with it

kit-bug-shape: cap:bug:builds-wait-returned-free-at-18-46-15z-promising:ddfd71ee
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Seen three times by writer a8a040e7 on 2026-12-27: free 18:46:15Z / build 18:46:15Z; free 19:37:13Z / build 19:37:15Z; free 19:57:34Z / build 19:57:38Z. Builds queued before the wait keep starting ahead of the waiting editor, so a writer with a finished batch could not land one edit for over an hour. A pending edit older than the queued build should go first.

Fourth time: free 19:58:32Z / build 19:58:34Z.

Same fault as KIT-T2443, fixed in 47d208ca.

## History
- [2026-12-27 18:46] (created) bug — builds --wait returned free at 18:46:15Z promising a 90 s hold, yet another writer's queued cargo test (pid 31012) started compiling the…
- [2026-12-27 20:13] (status) todo → review
