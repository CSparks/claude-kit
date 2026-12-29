---
id: KIT-T2549
title: crate-check names the wrong agent: the Stop check blamed the barrier agent for a compile error caused by another agent's import…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T07:57:37Z
updated: 2026-12-29T07:57:37Z
---

## Description
crate-check names the wrong agent: the Stop check blamed the barrier agent for a compile error caused by another agent's import (super::launcher) in marblequest. It should name the last writer of the failing file.

kit-bug-shape: cap:bug:crate-check-names-the-wrong-agent-the-stop-check:db2ca228
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-29 07:57] (created) bug — crate-check names the wrong agent: the Stop check blamed the barrier agent for a compile error caused by another agent's import…
- [2026-12-29 08:17] (landed) 6ee60346 A failure in a file another writer left uncommitted is not the checker's (implements KIT-T2549)
