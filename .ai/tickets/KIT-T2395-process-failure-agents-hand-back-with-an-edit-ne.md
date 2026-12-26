---
id: KIT-T2395
title: process failure: agents hand back with an edit newer than their last cargo check (crate-check), twice in one job by road-generator agent…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T06:15:29Z
updated: 2026-12-26T06:15:29Z
---

## Description
process failure: agents hand back with an edit newer than their last cargo check (crate-check), twice in one job by road-generator agent a2e0592d7ca9708ff; root cause: the long queued run is taken as the check. Prevention wanted: builds --run of a long cargo run says when the edited crates have no finished check since the last edit and runs that check first

kit-bug-shape: cap:bug:process-failure-agents-hand-back-with-an-edit-ne:e66be2cb
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Looked at, not built (waits on the reader review): the run is started by scripts/broker/detached-run.mjs startRun; the record of unchecked crates is the Rust commit gate's (hook-commit-gate/src/unchecked, Markers in hook-file-rules/src/broken_crates.rs), so the script needs a way to ask it.

## History
- [2026-12-26 06:15] (created) bug — process failure: agents hand back with an edit newer than their last cargo check (crate-check), twice in one job by road-generator agent…
