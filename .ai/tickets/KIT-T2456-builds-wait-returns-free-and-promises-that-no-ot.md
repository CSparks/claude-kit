---
id: KIT-T2456
title: builds --wait returns free and promises that no other writer's build of the crate starts for 90 s, but another writer's queued cargo job…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T19:17:28Z
updated: 2026-12-27T20:23:02Z
---

## Description
builds --wait returns free and promises that no other writer's build of the crate starts for 90 s, but another writer's queued cargo job starts within seconds, so the edit batch is refused. Seen twice in marblequest on 2026-12-27: free at 19:03:03Z, pid 37784 started 19:03:14Z; free at 19:16:45Z, pid 42888 started 19:16:48Z. The second time no edit of the waiting writer had landed. The hold must also stop jobs that are already queued on the folder lock.

kit-bug-shape: cap:bug:builds-wait-returns-free-and-promises-that-no-ot:c801a9a1
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Same fault as KIT-T2443, fixed in 47d208ca: the wait now waits for a queued build that asked first and can start, instead of answering free in front of it. Stopping builds already queued is ruled out by KIT-D236.

Not fully covered by 47d208ca: a wait still answers free when an earlier queued build waits for cores or for the folder lock, and that build may start seconds later (allowed by KIT-D236). Reopened for that part.

## History
- [2026-12-27 19:17] (created) bug — builds --wait returns free and promises that no other writer's build of the crate starts for 90 s, but another writer's queued cargo job…
- [2026-12-27 20:13] (status) todo → review
- [2026-12-27 20:23] (status) review → todo
