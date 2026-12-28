---
id: KIT-T2492
title: Two Rust tests fail on a loaded machine by their own time limits, not by a fault: kit-base --test runner…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-28T00:53:03Z
updated: 2026-12-28T00:53:03Z
---

## Description
Two Rust tests fail on a loaded machine by their own time limits, not by a fault: kit-base --test runner a_child_left_behind_in_time_is_not_stopped (the child ends itself after 8 s, the PowerShell lookup took longer; alone it passes in 1.5 s) and hook-shell-writes --test shell_writes a_submodule_moved_by_a_call_is_credited_in_the_repo_above (its setup git submodule add ran past the 15 s git limit; alone it passes). Give the child a longer life and the setup a git without the hook limit.

kit-bug-shape: cap:bug:two-rust-tests-fail-on-a-loaded-machine-by-their:30497f44
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-28 00:53] (created) bug — Two Rust tests fail on a loaded machine by their own time limits, not by a fault: kit-base --test runner…
