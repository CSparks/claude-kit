---
id: KIT-T2378
title: process failure 2026-12-26 road-generator main thread: the business storefront writer was put on hold with about 40 framework files…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T02:56:39Z
updated: 2026-12-26T04:38:58Z
---

## Description
process failure 2026-12-26 road-generator main thread: the business storefront writer was put on hold with about 40 framework files uncommitted and no owner to land them; caught by framework-drift-stop. Prevention: a writer put on hold first commits what compiles and passes, or its files are named with the condition that brings it back

kit-bug-shape: cap:bug:process-failure-2026-12-26-road-generator-main-t:fafdf8ea
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Landed in 8f84ef01: the next prompt names the uncommitted framework files of an agent that was told to hold or stop, or handed back, once per agent and file list (inside landed-notice). Tests: hook-framework-drift-stop tests/unowned.rs, hook-landed-notice tests/unowned_at_prompt.rs.

Review gaps fixed in 2a6c563c: a writer counts as named only after its checkouts were read in time. Handoff: publish still owed for 2a6c563c (run: cd D:/dev/claude-kit && npm run publish:runtime, in the background; it recompiles every crate that uses kit-store).

## History
- [2026-12-26 02:56] (created) bug — process failure 2026-12-26 road-generator main thread: the business storefront writer was put on hold with about 40 framework files…
- [2026-12-26 03:58] (landed) 8f84ef01 The next prompt names the framework files a let-go agent left uncommitted (implements KIT-T2378)
- [2026-12-26 04:38] (status) todo → review
- [2026-12-26 04:51] (landed) 2a6c563c A late prompt loses no held-writer notice, and a stalled state is still an ask (implements KIT-T2378, KIT-T2382)
