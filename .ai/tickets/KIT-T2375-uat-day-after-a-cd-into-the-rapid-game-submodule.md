---
id: KIT-T2375
title: uat-day: after a cd into the rapid-game submodule the stop check reads that checkout's store, finds no UAT handoff and blocks, although…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T02:42:28Z
updated: 2026-12-26T02:50:55Z
---

## Description
uat-day: after a cd into the rapid-game submodule the stop check reads that checkout's store, finds no UAT handoff and blocks, although the handoff of this session's work is recorded in the game's store (.ai/uat-handoffs.jsonl, 2026-12-26T01:31Z). Look in the parent project's store too when the cwd is its framework submodule

kit-bug-shape: cap:bug:uat-day-after-a-cd-into-the-rapid-game-submodule:cb6b5112
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause: the Rust Stop check counted and checked the store of the cwd; the orient and due notices and the JavaScript already used the project root. It now does too. Test: hook-flush stop::tests::a_stop_in_the_framework_submodule_is_answered_by_the_projects_handoffs (handoff in the parent passes; none in either blocks), parity 7 pass.

## History
- [2026-12-26 02:42] (created) bug — uat-day: after a cd into the rapid-game submodule the stop check reads that checkout's store, finds no UAT handoff and blocks, although…
- [2026-12-26 02:50] (status) todo → review
- [2026-12-26 02:50] (landed) 18ca8ec5 The UAT-day stop check reads the project's handoffs from inside its framework submodule (implements KIT-T2375)
