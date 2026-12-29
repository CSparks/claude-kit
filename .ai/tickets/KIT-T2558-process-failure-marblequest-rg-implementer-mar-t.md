---
id: KIT-T2558
title: process failure (marblequest, rg-implementer, MAR-T079 2026-12-29): widened a Bevy system fn to pub(crate) and used it from another module…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T09:41:16Z
updated: 2026-12-29T09:41:16Z
---

## Description
process failure (marblequest, rg-implementer, MAR-T079 2026-12-29): widened a Bevy system fn to pub(crate) and used it from another module while a component in its query stayed pub(super); 'type is private' broke the crate for ~2 min. Prevention: when a system's visibility is widened, widen or check every type in its signature in the same batch, and run cargo check --lib before a test build

kit-bug-shape: cap:bug:process-failure-marblequest-rg-implementer-mar-t:0a14c36f
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Covered by the KIT-T2557 change (cd8e8f2b, 78a16434): the first edit of a shared crate since a passing check is answered with the cargo check command.

## History
- [2026-12-29 09:41] (created) bug — process failure (marblequest, rg-implementer, MAR-T079 2026-12-29): widened a Bevy system fn to pub(crate) and used it from another module…
- [2026-12-29 10:00] (landed) cd8e8f2b An edit of a shared crate is answered when no check covers it, and a linked file nothing compiled is named (implements K
