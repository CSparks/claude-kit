---
id: KIT-T2631
title: Red test on main: hook-service tests/swap.rs a_step_back_of_the_publisher_hands_over_and_the_service_it_started_stays fails 4 of 4 with…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-30T19:19:46Z
updated: 2026-12-30T20:26:56Z
---

## Description
Red test on main: hook-service tests/swap.rs a_step_back_of_the_publisher_hands_over_and_the_service_it_started_stays fails 4 of 4 with 'name the checkout with --repo <folder>'. Root cause: 29d443ad made the step back of the Rust publisher read the checkout (kit-publish/src/words.rs back(), self.repo()), and this test calls it without --repo. The publisher's owner decides: pass --repo in the test, or step back without a checkout. The publish round did not run this test

kit-bug-shape: cap:bug:red-test-on-main-hook-service-tests-swap-rs-a-st:eec231a3
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-30 19:19] (created) bug — Red test on main: hook-service tests/swap.rs a_step_back_of_the_publisher_hands_over_and_the_service_it_started_stays fails 4 of 4 with…
- [2026-12-30 20:26] (status) todo → review
- [2026-12-30 20:26] (comment) a step back works without --repo by the lists of the published copies; tests: hook-service swap a_step_back_of_the_publisher 1 passed, kit-publish unwanted 6 passed
