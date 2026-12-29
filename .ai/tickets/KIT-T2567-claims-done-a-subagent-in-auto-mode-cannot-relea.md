---
id: KIT-T2567
title: claims done: a subagent in auto mode cannot release its own file.
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T13:30:25Z
updated: 2026-12-29T13:30:25Z
---

## Description
claims done: a subagent in auto mode cannot release its own file. The claims release gate rewrites the call to add a one-time stamp; auto mode gives no verdict on a rewritten call and asks to send it again as rewritten; the resent call holds the stamp variable, which the same gate refuses for a subagent (STAMP_WORDS in release_match.rs, seen 2026-12-29 07:30 on 1519b333). The main thread passes. Fix wanted: a resent call that carries the valid stamp this gate issued for this writer passes.

kit-bug-shape: cap:bug:claims-done-a-subagent-in-auto-mode-cannot-relea:81592d21
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-29 13:30] (created) bug — claims done: a subagent in auto mode cannot release its own file.
