---
id: KIT-T2614
title: The test helper of the hook service leaves a restarted service running when a test sets its check to never:…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-30T04:07:29Z
updated: 2026-12-30T04:07:29Z
---

## Description
The test helper of the hook service leaves a restarted service running when a test sets its check to never: the_end_of_a_call_goes_to_the_service_that_judged_its_start left one after each run, and it held the output of the test call open

kit-bug-shape: cap:bug:the-test-helper-of-the-hook-service-leaves-a-res:c4bcecf6
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-30 04:07] (created) bug — The test helper of the hook service leaves a restarted service running when a test sets its check to never:…
- [2026-12-30 04:07] (comment) @claude: Fixed in the test helper rust/crates/hook-service/tests/machine/mod.rs: dropping a machine also removes the lease, which a service looks for every second whatever its check time is.
