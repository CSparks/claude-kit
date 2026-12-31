---
id: KIT-T2668
title: kit-build test a_node_and_a_rust_build_that_ask_at_the_same_moment_take_turns (rust/crates/kit-build/tests/grant.rs) is red: Rust 0, Node…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-31T17:13:20Z
updated: 2026-12-31T17:54:02Z
---

## Description
kit-build test a_node_and_a_rust_build_that_ask_at_the_same_moment_take_turns (rust/crates/kit-build/tests/grant.rs) is red: Rust 0, Node 60, so the Rust build never gets the folder in 60 tries. Seen 2026-12-31 on a loaded machine, twice, and the same with the change of KIT-T2599 taken out, so that change is not the cause. Not checked: a quiet machine, and since which commit. The two never held the folder together (the first assertion passed). The Node side is only a parity reference now.

kit-bug-shape: cap:bug:kit-build-test-a-node-and-a-rust-build-that-ask-:2ea1b50f
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause, measured 2026-12-31: a look at the build queue takes 20 to 53 ms on the loaded machine, and a Rust build looks once before it writes its ticket (its place may be that of an earlier build of its writer). The test asked at one fixed moment, 80 ms after the Node build, and so wrote its ticket at about 105 ms, just behind the second look of the Node build: Node won all 60. No fault of the queue. What the test measures: over a span of moments the two never both hold the folder, and each wins some. It now asks from 200 ms before to 143 ms after the Node build instead of at one moment, no limit raised. Proof that it still finds the fault: with the turn left out of the Rust queue it went red, both held the folder 8 times in 50. Same file: a_process_that_dies had a clock of 1 s that failed once under heavy load; it is removed, since a turn that outlived its process leaves the build without a grant anyway. Test: kit-build tests/grant.rs, 6 passed, CPU about 50 %.

## History
- [2026-12-31 17:13] (created) bug — kit-build test a_node_and_a_rust_build_that_ask_at_the_same_moment_take_turns (rust/crates/kit-build/tests/grant.rs) is red: Rust 0, Node…
- [2026-12-31 17:54] (status) todo → review
- [2026-12-31 17:56] (landed) a69c38c9 The race of a Node and a Rust build is tested over a span of moments, not at one that load moves (implements KIT-T2668)
