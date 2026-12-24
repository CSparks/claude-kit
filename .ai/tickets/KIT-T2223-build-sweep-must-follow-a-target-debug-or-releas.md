---
id: KIT-T2223
title: build-sweep must follow a target/debug (or release) folder link: scripts/build-sweep/discover.mjs subdirs() skips symbolic links, so a…
type: feature
status: review
priority: medium
milestone:
labels: [kit-feature]
links: [KIT-T636]
files: [scripts/build-sweep/discover.mjs, scripts/build-sweep/prune.mjs, scripts/build-sweep/safety.mjs, scripts/build-sweep-linked.test.mjs]
supersedes:
superseded_by:
created: 2026-12-23T23:44:56Z
updated: 2026-12-24T04:48:56Z
---

## Description
build-sweep must follow a target/debug (or release) folder link: scripts/build-sweep/discover.mjs subdirs() skips symbolic links, so a primary target whose debug folder is a junction to another drive is never pruned and that drive fills up. Chris approved on 2026-12-23 moving target/debug of marblequest, stiletto-2349 and road-generator to E: (136 GB free) by junction, keeping at least 40 GB free

kit-bug-shape: cap:feature:build-sweep-must-follow-a-target-debug-or-releas:fd769c36
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] A primary target whose debug or release folder is a junction is pruned through the link with the same rules; the link is kept; every other link is left unfollowed (scripts/build-sweep-linked.test.mjs)

## Plan
1.

## Notes
(fixed) fbac426e. build-sweep-linked.test.mjs 14 passed (its first assertion failed on the old code), build-sweep.test.mjs 55 passed. A hold on the sweep's hold list must name the D: path of the target, not the folder behind the link. The nightly task runs D:\dev\claude-kit\scripts\build-sweep.mjs from the checkout.

## History
- [2026-12-23 23:44] (created) feature — build-sweep must follow a target/debug (or release) folder link: scripts/build-sweep/discover.mjs subdirs() skips symbolic links, so a…
- [2026-12-24 04:47] (landed) fbac426e The build sweep prunes a primary target whose debug or release folder is a link (implements KIT-T2223)
- [2026-12-24 04:48] (status) todo → doing
- [2026-12-24 04:48] (files) set 4 paths, list now 4
- [2026-12-24 04:48] (comment) criterion added: A primary target whose debug or release folder is a junction is pruned through the link with the same rules; the link is kept; every other link is left unfollowed (scripts/build-sweep-linked.test.mjs)
- [2026-12-24 04:48] (comment) ticked: A primary target whose debug or release folder is a junction is pruned through the link with the same rules; the link is kept; every other link is left unfollowed (scripts/build-sweep-linked.test.mjs)
- [2026-12-24 04:48] (status) doing → review
