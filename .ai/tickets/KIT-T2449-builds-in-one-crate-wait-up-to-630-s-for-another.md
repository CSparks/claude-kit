---
id: KIT-T2449
title: builds in one crate wait up to 630 s for another writer's edit, while a foreground call lives about 170 s, so with several writers in one…
type: bug
status: doing
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T18:54:25Z
updated: 2026-12-27T19:01:38Z
---

## Description
builds in one crate wait up to 630 s for another writer's edit, while a foreground call lives about 170 s, so with several writers in one crate a build's call ends before the build starts and the agent ends its turn. Measured 2026-12-27 18:11Z: 13 marblequest builds of 3 cores each parked on edits, oldest 792 s, with 10 of 14 cores charged; the core count was not the cause (KIT-T1789, KIT-T1856). Needs a ruling from Chris before any change: a shorter wait, or honouring only an edit begun before the build asked, trades against the protection of KIT-T1175 and KIT-T1408.

kit-bug-shape: cap:bug:builds-in-one-crate-wait-up-to-630-s-for-another:777617ff
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-27 18:54] (created) bug — builds in one crate wait up to 630 s for another writer's edit, while a foreground call lives about 170 s, so with several writers in one…
- [2026-12-27 19:01] (status) todo → doing
