---
id: KIT-T2630
title: t (Rust) writes store files without recording them as its own, so the hand-write check can blame the session for what t wrote.
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-30T19:01:44Z
updated: 2026-12-30T20:26:56Z
---

## Description
t (Rust) writes store files without recording them as its own, so the hand-write check can blame the session for what t wrote. Root cause: kit-t item_file::write(path, text) does not go through kit_store::store_writes::write_as_verb, which rem and cap use since a458116e. Found by reading, not seen on screen. kit-t is being edited by the agent that ports decide, revise, triage and sign: it is the one to fix it, with a test like kit-cap/tests/records.rs

kit-bug-shape: cap:bug:t-rust-writes-store-files-without-recording-them:0e260c9b
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-30 19:01] (created) bug — t (Rust) writes store files without recording them as its own, so the hand-write check can blame the session for what t wrote.
- [2026-12-30 20:26] (status) todo → review
- [2026-12-30 20:26] (comment) every t verb, the anchor, the board and the UAT log record their writes; tests: kit-t/tests/records.rs, 7 passed
