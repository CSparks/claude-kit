---
id: KIT-T2515
title: Two kit tests are red when run by name: scripts/q-server-windowshide.test.mjs (child-process calls without windowsHide in…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-28T18:51:16Z
updated: 2026-12-28T18:51:16Z
---

## Description
Two kit tests are red when run by name: scripts/q-server-windowshide.test.mjs (child-process calls without windowsHide in scripts/broker/test-exe-copy.mjs:100, scripts/runtime-publish-guard.mjs:128-133, scripts/process-info.mjs:13-14) and server/resident.test.mjs (two hooks start one server: the lease names claude-kit-cache/workflow.db, the test expects plugin/.cache/workflow.db). Seen 2026-12-28 while testing KIT-T2514; neither names a file that change altered; not run on the commit before it.

kit-bug-shape: cap:bug:two-kit-tests-are-red-when-run-by-name-scripts-q:b41fdd29
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Both were red before the 2026-12-28 commits: run alone on an export of e38259f5, same failures. Window test: six calls passed windowsHide through a shared object the text check cannot read, now written at the call; the game runner's spawn must show its window, so it moved to scripts/broker/test-exe-child.mjs, loaded only by the runner. Web test: fa9f5f28 moved the database beside the registry (KIT-T2307) and left the test expecting the old folder; it now expects the ruled place. 5679b36d.

## History
- [2026-12-28 18:51] (created) bug — Two kit tests are red when run by name: scripts/q-server-windowshide.test.mjs (child-process calls without windowsHide in…
- [2026-12-28 18:51] (landed) 218d5cae A server a test starts keeps filing: it drops the test mark (implements KIT-T2514, KIT-T2515)
- [2026-12-28 18:53] (landed) 7076e85f Store: record the landing of the server mark drop (implements KIT-T2514, KIT-T2515)
