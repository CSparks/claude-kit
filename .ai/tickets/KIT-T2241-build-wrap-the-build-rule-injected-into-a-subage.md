---
id: KIT-T2241
title: build-wrap: the build rule injected into a subagent names only the writer name, not the PATH shim the full prefix needs, so the agent's…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T07:25:53Z
updated: 2026-12-24T07:25:53Z
---

## Description
build-wrap: the build rule injected into a subagent names only the writer name, not the PATH shim the full prefix needs, so the agent's first builds are refused (four refusals in two agents during the Groundswell port, 2026-12-23/24). Print the whole paste-ready prefix in the injected rule

kit-bug-shape: cap:bug:build-wrap-the-build-rule-injected-into-a-subage:d21d14ad
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Root cause: the SubagentStart guide carried only the builds --run line with the writer name; the PATH shim prefix was printed by the refusal and by main-thread orientation only. KIT-T1930, KIT-T1995 and KIT-T2095 fixed other printed forms, none this one. Fix: in a repo that tracks a Cargo.toml the guide carries one paste-ready prefix (writer name and PATH shim) for cargo and builds calls; other repos keep the builds --run line. Test: hooks/subagent-guide-size.test.mjs, 7 passed (9263 bytes in a Cargo repo, ceiling 9323); hooks/agent-gate-guide.test.mjs 26 passed.

## History
- [2026-12-24 07:25] (created) bug — build-wrap: the build rule injected into a subagent names only the writer name, not the PATH shim the full prefix needs, so the agent's…
- [2026-12-24 07:35] (landed) 37508734 The subagent start guide of a Cargo repo prints the whole paste-ready build prefix (implements KIT-T2241)
