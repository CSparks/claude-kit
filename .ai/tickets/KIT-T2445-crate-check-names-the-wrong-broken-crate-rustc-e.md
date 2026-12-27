---
id: KIT-T2445
title: crate-check names the wrong broken crate: rustc error E0603 in crates/hook-agent-roster/tests/zz_probe_stop_steps.rs (function read_ladder…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T18:25:39Z
updated: 2026-12-27T18:25:39Z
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

## History
- [2026-12-27 18:25] (created) bug — crate-check names the wrong broken crate: rustc error E0603 in crates/hook-agent-roster/tests/zz_probe_stop_steps.rs (function read_ladder…
