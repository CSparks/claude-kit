---
id: KIT-T2445
title: crate-check names the wrong broken crate: rustc error E0603 in crates/hook-agent-roster/tests/zz_probe_stop_steps.rs (function read_ladder…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T18:25:39Z
updated: 2026-12-27T20:12:39Z
---

## Description
crate-check names the wrong broken crate: rustc error E0603 in crates/hook-agent-roster/tests/zz_probe_stop_steps.rs (function read_ladder is private) was reported as 'hook-dispatch-rules has not compiled' and pinned on that crate's last writer, because the note's second --> line names the item's definition in hook-dispatch-rules. Root cause: the crate is read from a secondary --> line instead of the first one of the error, or from cargo's own 'could not compile <crate>' line. Seen 2026-12-27 18:25Z.

kit-bug-shape: cap:bug:crate-check-names-the-wrong-broken-crate-rustc-e:09859f2a
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed in 4f526d92: only the first arrow of an error diagnostic names a failing file, never one under its notes or help; crates cargo names in could not compile still count. Tests: hook-file-rules crate_checks 4 passed, hook-crate-check port 5 passed, crate-check.test.mjs and broken-crates.test.mjs no failure.

## History
- [2026-12-27 18:25] (created) bug — crate-check names the wrong broken crate: rustc error E0603 in crates/hook-agent-roster/tests/zz_probe_stop_steps.rs (function read_ladder…
- [2026-12-27 19:57] (landed) 4f526d92 A failed compile is blamed on the error's own file, never on a file its notes point into (implements KIT-T2445)
- [2026-12-27 20:12] (status) todo → review
