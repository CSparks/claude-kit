---
id: KIT-T2464
title: build queue: a waiting build dies with exit code 1 before it starts (EPERM from rmSync in liveTicketRecords or liveHolds,…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T21:10:27Z
updated: 2026-12-27T21:39:05Z
---

## Description
build queue: a waiting build dies with exit code 1 before it starts (EPERM from rmSync in liveTicketRecords or liveHolds, scripts/broker/build-slot-store.mjs) when another waiting build deletes the same dead ticket or hold at that moment. Root cause: every poller deletes the records of ended processes and Windows refuses a second delete of a file being deleted. Shown by six pollers against dead tickets: 5 of 6 died.

kit-bug-shape: cap:bug:build-queue-a-waiting-build-dies-with-exit-code-:3b0418dc
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed in b1a9bf7d: deleting a record retries 5 times, 20 ms apart, and never ends the waiting build. Six builds polling over the same ended builds' records: 5 of 6 died before, 6 of 6 live after. Tests: discard and slot-order in scripts/broker.

## History
- [2026-12-27 21:10] (created) bug — build queue: a waiting build dies with exit code 1 before it starts (EPERM from rmSync in liveTicketRecords or liveHolds,…
- [2026-12-27 21:13] (landed) b1a9bf7d A waiting build no longer dies when another one deletes the same ended build's record (implements KIT-T2464)
- [2026-12-27 21:39] (status) todo → review
- [2026-12-27 21:39] (landed) ffb70666 Tickets: merging of queued builds, the queue crash, the two red tests, and the wait that said free too early (implements
