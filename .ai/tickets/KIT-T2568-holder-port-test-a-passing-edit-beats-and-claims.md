---
id: KIT-T2568
title: holder port test a_passing_edit_beats_and_claims_as_the_hook_does (rust/crates/hook-holder-beat/tests/port.rs:30, JavaScript and Rust…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T13:55:43Z
updated: 2026-12-29T13:55:43Z
---

## Description
holder port test a_passing_edit_beats_and_claims_as_the_hook_does (rust/crates/hook-holder-beat/tests/port.rs:30, JavaScript and Rust differ) failed once on 2026-12-29 with other work on the machine and passed on two reruns; the difference was not captured and the cause is not checked

kit-bug-shape: cap:bug:holder-port-test-a-passing-edit-beats-and-claims:84938f0a
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Not reproduced: the one test 30 times and its whole file 30 times while others built, no failure; the failed difference was never captured. The failure now prints the first differing line and both results whole. Found and fixed one way it can happen: the two test fixtures (hook-parity Side, hook-core TempDir) named folders by process id and a counter and reused a folder already there; temp held 583 leftover js and rs parity folders, 457 with state files, and the comparison reads every state file. Each fixture now takes only a new folder; a test for each failed before. Read and judged unlikely, not proven ruled out: the two holder records compared have distinct names and their times are masked; the fixture repo has no commit, so both sides record no head. Still open: a fault or time limit in the old JavaScript hook under load (it fails open and would leave a record out). Open also: why fixture folders are left behind. Stays open until a failure prints its difference.

## History
- [2026-12-29 13:55] (created) bug — holder port test a_passing_edit_beats_and_claims_as_the_hook_does (rust/crates/hook-holder-beat/tests/port.rs:30, JavaScript and Rust…
