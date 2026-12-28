---
id: KIT-T2507
title: publish:runtime reads its program list (scripts/publish-programs.mjs) from the working tree but builds the archive of HEAD, so another…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-28T04:16:54Z
updated: 2026-12-28T04:16:54Z
---

## Description
publish:runtime reads its program list (scripts/publish-programs.mjs) from the working tree but builds the archive of HEAD, so another agent's uncommitted edit of that list stops every publish: 2026-12-28 04:2xZ, 'not published: the build left out kit-build.exe' while HEAD 1b202b4e has no kit-build program. Root cause: scripts/runtime-publish.mjs imports the list from its own checkout, not from the staged tree.

kit-bug-shape: cap:bug:publish-runtime-reads-its-program-list-scripts-p:652a08c0
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed in 59524fbb: scripts/runtime-publish.mjs loads scripts/publish-programs.mjs from the export it is about to publish, builds with it and judges the copy by it; a tree without a list is judged by the publisher's own. Tests: scripts/runtime-publish.test.mjs 49 passed (3 new, red before the change), scripts/publish-programs.test.mjs 22 passed. HEAD 1b202b4e with the uncommitted kit-build entry in the tree published into a temporary runtime folder with a stand-in build. The publisher's other modules (wiring check, service handover, plugin version check) still load from the working tree.

## History
- [2026-12-28 04:16] (created) bug — publish:runtime reads its program list (scripts/publish-programs.mjs) from the working tree but builds the archive of HEAD, so another…
- [2026-12-28 04:20] (landed) 59524fbb A publish takes its program list from the copy it is about to publish (implements KIT-T2507)
