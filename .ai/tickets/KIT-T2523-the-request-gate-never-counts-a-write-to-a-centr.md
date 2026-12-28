---
id: KIT-T2523
title: The request gate never counts a write to a centrally stored project named with
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-28T23:09:26Z
updated: 2026-12-28T23:09:26Z
---

## Description
The request gate never counts a write to a centrally stored project named with --project as routing: hook-request-gate routed.rs other_projects takes dirname of the project's store dir, which for a store under the data root (not named .ai) is the data projects folder, so changed_since looks at the wrong root. Root cause: project_ai_dirs gives a store dir and the caller assumes it is <root>/.ai; store_link::store_root_of gives the right root.

kit-bug-shape: cap:bug:the-request-gate-never-counts-a-write-to-a-centr:105e5273
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause as filed: other_projects took dirname of every store dir. Fixed: a project named with --project is read at store_root_of (the folder that links to a store under the data root); stores named .ai give the same root as before. Test: hook-request-gate --test central_store (a t edit ... --project call, and the same call with no project still held); parity 5 pass.

Shown failing without the fix: with the old dirname lines put back, central_store's --project test fails on its assertion and the other passes; the fix restored after.

## History
- [2026-12-28 23:09] (created) bug — The request gate never counts a write to a centrally stored project named with
- [2026-12-28 23:09] (landed) edde1317 First live part timings of the hand-back check; file the routed-store fault (implements KIT-T2386, KIT-T2523)
- [2026-12-28 23:14] (landed) 37957160 The request gate counts a write to a centrally stored project named with --project (implements KIT-T2523)
