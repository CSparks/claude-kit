---
id: KIT-T2230
title: Submodule checkouts are left unwired for the framework pre-push check: D:/dev/marblequest/rapid-game had no core.hooksPath, so a writer's…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: [KIT-T1300]
files: []
supersedes:
superseded_by:
created: 2026-12-24T04:56:21Z
updated: 2026-12-24T04:56:21Z
---

## Description
Submodule checkouts are left unwired for the framework pre-push check: D:/dev/marblequest/rapid-game had no core.hooksPath, so a writer's first push was refused by pre-push-wired. Root cause: nothing wires .githooks at checkout or submodule init. Seen landing RG-T443.

kit-bug-shape: cap:bug:submodule-checkouts-are-left-unwired-for-the-fra:200ed0b8
first seen in rapid-game. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Why KIT-T1300 did not cover it: its description asked to set or refuse, and only the refusal (86c206b, 3b0fcc5) and a report-only line in the pin block landed. Nothing set the path, so a new submodule checkout was refused on its first push. Fix: the session-start pin step sets the submodule's own core.hooksPath when the folder is a real submodule of the project, the tracked .githooks/pre-push is unwired, no core.hooksPath exists at any scope and the git dir holds no hook of its own. The push gate is unchanged. Test: hooks/framework-pin-hooks.test.mjs, 2 passed 6 failed before, 8 passed after; hooks/upstream-gate-pre-push.test.mjs 25 passed. Open: a submodule initialised mid-session is wired at the next session start, and a session rooted inside the submodule does not reach the pin step; in both the push gate still refuses and prints the wiring command.

## History
- [2026-12-24 04:56] (created) bug — Submodule checkouts are left unwired for the framework pre-push check: D:/dev/marblequest/rapid-game had no core.hooksPath, so a writer's…
- [2026-12-24 07:28] (landed) 12491376 The session-start pin step wires a new framework submodule's pre-push gate (implements KIT-T2230)
