---
id: KIT-T2339
title: crate-check at turn end asks for a cargo check that cannot run while another build holds the folder lock: the car writer on RDG-T228 ran…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-25T21:11:07Z
updated: 2026-12-25T21:34:06Z
---

## Description
crate-check at turn end asks for a cargo check that cannot run while another build holds the folder lock: the car writer on RDG-T228 ran it 4 times at about 165 s each on 2026-12-25 and ended unchecked; the lock was held 13 min by a measurement test of rg-buildings started through builds --run. Root cause: a writer's long measurement run takes the same folder lock as every other writer's check, with no priority for short checks and no stop for a run past the 5-minute ceiling while others wait

kit-bug-shape: cap:bug:crate-check-at-turn-end-asks-for-a-cargo-check-t:f582e615
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause seen live on 2026-12-25: two cargo check tickets queued behind four cargo test tickets on rapid-game/rust/target; builds of one folder started strictly in arrival order (behindSameFolder), and each retry of a check took a new place at the back. No check-first order existed. Fix: orderTickets lets a check trade places with the queued tests of its folder (not builds, not tickets from an older runtime, not a test that has waited 15 min, so a test is not starved past the 20 min a builds --run waits by default). Report: a waiter behind a compiling hold older than 5 minutes writes one notice per hold naming holder and waiters; broken-crate-notice gives it to that session's main thread on its next tool call. Nothing is stopped, nothing is filed (KIT-D209 withdrew the five-minute ceiling; here 5 minutes only decides when to tell). Limits: an idle main thread hears at its next tool call; a hold in its test run holds no folder and is not reported; the notice needs a queued build to notice it. Tests: slot-order.test.mjs, build-queue.test.mjs, long-hold-notice.test.mjs, hook-broken-crate-notice tests/long_hold.rs.

## History
- [2026-12-25 21:11] (created) bug — crate-check at turn end asks for a cargo check that cannot run while another build holds the folder lock: the car writer on RDG-T228 ran…
- [2026-12-25 21:34] (status) todo → review
