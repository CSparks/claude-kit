---
id: KIT-T2578
title: A detached build's broken crate is not marked until someone reads the run's result, so no fix turn holds the next queued builds.
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T17:19:48Z
updated: 2026-12-29T17:45:46Z
---

## Description
A detached build's broken crate is not marked until someone reads the run's result, so no fix turn holds the next queued builds. 2026-12-29 marblequest: build vbmh failed 16:31:37Z on table.rs:77; three more builds compiled the same tree at 16:31:40, 16:32:30 and 16:34:41 while the repair edit waited; no file in fix-turns/ is dated between 10:25 and 10:45 local. The marker is written by hook-crate-check from a builds --result or cargo call (KIT-T2577, KIT-T1245).

kit-bug-shape: cap:bug:a-detached-build-s-broken-crate-is-not-marked-un:b08c7494
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
kit-build now notes a failed compile itself, before it opens the sources: the broken-crate mark, and for a library failure with a compiler code a record under known-breaks in the slot folder. A build with the same flags whose sources are unwritten since ends at its grant with those errors (rust/crates/kit-build/src/known_break.rs); a write, a green check, an edit on its way or 10 min lifts it. Builds whose stream is not a terminal are now read for errors. tests/known_break.rs (this morning's order: failed build, queued test build, edit, build) passed; edits_first 8, round 12, run 8 passed (two of run's failed or ran long in the loaded batch, passed alone). The edits-first switch is untouched.

## History
- [2026-12-29 17:19] (created) bug — A detached build's broken crate is not marked until someone reads the run's result, so no fix turn holds the next queued builds.
- [2026-12-29 17:45] (status) todo → review
