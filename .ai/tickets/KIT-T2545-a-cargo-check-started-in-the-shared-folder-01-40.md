---
id: KIT-T2545
title: A cargo check started in the shared folder (01:40:59, pid 49796, jump_reach + high_ways) while 40 edits of three writers were waiting to…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T07:41:50Z
updated: 2026-12-29T07:41:50Z
---

## Description
A cargo check started in the shared folder (01:40:59, pid 49796, jump_reach + high_ways) while 40 edits of three writers were waiting to go in and the crate was already marked broken by those half-landed edits: the edits waited again behind a check that could only fail. Before it, three builds in a row failed the same way (07:34Z, 07:40Z, 07:41Z). Wanted: when a build ends, every waiting edit goes in before the next build of that crate starts, and no build starts on a crate marked broken while the missing edits of that writer are waiting

kit-bug-shape: cap:bug:a-cargo-check-started-in-the-shared-folder-01-40:bd2cc7fd
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Not changed (2026-12-29): what this asks (waiting edits go in before the next build of the crate) is the built edits_first budget switch, off until Chris rules (the batch build/edit question). Left off on the coordinator's instruction.

## History
- [2026-12-29 07:41] (created) bug — A cargo check started in the shared folder (01:40:59, pid 49796, jump_reach + high_ways) while 40 edits of three writers were waiting to…
