---
id: KIT-T2578
title: A detached build's broken crate is not marked until someone reads the run's result, so no fix turn holds the next queued builds.
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T17:19:48Z
updated: 2026-12-29T17:19:48Z
---

## Description
A detached build's broken crate is not marked until someone reads the run's result, so no fix turn holds the next queued builds. 2026-12-29 marblequest: build vbmh failed 16:31:37Z on table.rs:77; three more builds compiled the same tree at 16:31:40, 16:32:30 and 16:34:41 while the repair edit waited; no file in fix-turns/ is dated between 10:25 and 10:45 local. The marker is written by hook-crate-check from a builds --result or cargo call (KIT-T2577, KIT-T1245).

kit-bug-shape: cap:bug:a-detached-build-s-broken-crate-is-not-marked-un:b08c7494
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-29 17:19] (created) bug — A detached build's broken crate is not marked until someone reads the run's result, so no fix turn holds the next queued builds.
