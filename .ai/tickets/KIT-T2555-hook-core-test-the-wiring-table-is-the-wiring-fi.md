---
id: KIT-T2555
title: hook-core test the_wiring_table_is_the_wiring_file fails on main: the PostToolUseFailure rows of wiring.rs differ from hooks/hooks.json…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T09:27:06Z
updated: 2026-12-29T09:27:06Z
---

## Description
hook-core test the_wiring_table_is_the_wiring_file fails on main: the PostToolUseFailure rows of wiring.rs differ from hooks/hooks.json (seen 2026-12-29 at aa267c25, both files committed; last wiring change 6b1e5546)

kit-bug-shape: cap:bug:hook-core-test-the-wiring-table-is-the-wiring-fi:4465f79d
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause: 6b1e5546 (note a failed compile however it ran) added crate-check on a failed shell call to WIRING, the copy of the frozen JavaScript wiring (hooks/legacy/hooks.json, not hooks/hooks.json, which only loads the service). The addition was right; its place was not. Nothing was unwired: the service runs the table, so crate-check did run on failed calls. Fix: the line moved to RUST_ONLY, same hooks in the same order (hooks/wiring-table.mjs unchanged, wiring_table passes); the stale module comment that named hooks/hooks.json is corrected and the test's failure says where a new hook goes. No generation added: one side is frozen history, and the only live list is wiring.rs, from which wiring-table.mjs is already printed. javascript 4 passed, wiring_table 1 passed.

## History
- [2026-12-29 09:27] (created) bug — hook-core test the_wiring_table_is_the_wiring_file fails on main: the PostToolUseFailure rows of wiring.rs differ from hooks/hooks.json…
