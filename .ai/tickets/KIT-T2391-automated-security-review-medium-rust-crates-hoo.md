---
id: KIT-T2391
title: Automated security review, medium, rust/crates/hook-framework-drift-stop/src/own_runs.rs (new with KIT-T2390, not published): the check…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T05:08:03Z
updated: 2026-12-26T05:10:56Z
---

## Description
Automated security review, medium, rust/crates/hook-framework-drift-stop/src/own_runs.rs (new with KIT-T2390, not published): the check walks up from a file path an agent wrote and reads folders and Cargo.toml there, without first asking whether the path is on this machine. A network path (//host/share/...) would make Windows contact that host and offer the login. ROOT CAUSE: a new path reader did not go through kit_base::local_path::is_local. Fix before the publish (RDG-D178), with a test for a //host/share path; drop such paths where the writes are read, so no later code touches them.

kit-bug-shape: cap:bug:automated-security-review-medium-rust-crates-hoo:f13d0d68
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed in 661e046d before any publish: writes_of keeps only local paths (kit_base is_local on the normal form), and the held-writer notice looks up runs only for files under a registered checkout. Tests: hook-framework-drift-stop --lib writes:: (2, the new one failed first on //host/share/x.rs), unowned (6), in_progress (8), parity (4), pins (1).

## History
- [2026-12-26 05:08] (created) bug — Automated security review, medium, rust/crates/hook-framework-drift-stop/src/own_runs.rs (new with KIT-T2390, not published): the check…
- [2026-12-26 05:10] (landed) 661e046d A written path on another host is never looked at (implements KIT-T2391)
- [2026-12-26 05:10] (status) todo → review
