---
id: KIT-T2522
title: a framework's submodule folder with decisions and no config.yml is picked over the framework's keyed store, so rapid-game's decisions are…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-28T22:39:07Z
updated: 2026-12-28T22:39:07Z
---

## Description
a framework's submodule folder with decisions and no config.yml is picked over the framework's keyed store, so rapid-game's decisions are not searched by the design-rulings and brief checks. Cause: decision_store_roots takes the first folder that has .ai/decisions; marblequest/rapid-game has a tracked decisions file and no project key, while the real store is claude-kit-data/projects/rapid-game (key RG), where RG-D234 and RG-D235 were written 2026-12-28.

kit-bug-shape: cap:bug:a-framework-s-submodule-folder-with-decisions-an:a48d07d1
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed: the brief and design-rulings checks take, of the submodule folder and the registered store, the first that has decisions AND a project key; a session inside the keyless folder asks the store its writes go to. Looked up on the real stores after the change: from marblequest and from marblequest/rapid-game the rapid-game store answers with 232 decisions, RG-D234 and RG-D235 among them. Test: hook-dispatch-rules --test framework_folder (written with the fix, not run against the old code). Not changed: the request gate still counts a framework's store only when its submodule folder has a key, so a decision routed there from marblequest is not counted as routing unless the command names the project.

Other places that still pick a framework's store by the submodule folder's key, so they skip a keyless folder: framework_stores (used by the request gate), framework_scope, cap_routing and inbox_rulings. None was changed or tested here. The cost of the prompt check with the 232 more decisions is timed as the part 'rulings' in the live hook times; not measured yet.

## History
- [2026-12-28 22:39] (created) bug — a framework's submodule folder with decisions and no config.yml is picked over the framework's keyed store, so rapid-game's decisions are…
