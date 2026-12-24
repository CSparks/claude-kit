---
id: KIT-T2202
title: process failure (marblequest main thread 2026-12-23): Chris said there is screenshot feedback and the session searched for the folder…
type: bug
status: doing
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-23T18:48:29Z
updated: 2026-12-24T05:09:12Z
---

## Description
process failure (marblequest main thread 2026-12-23): Chris said there is screenshot feedback and the session searched for the folder instead of opening it. His words: If you don't implicitly know where to find screenshot feedback on a RG project, that's a process failure. Root cause: orient never names the F12 intake; the path lives only in rapid-game rg-editor-shell feedback/mod.rs DIR_UNDER_ROOT = target/shots/specimens (png plus .png.json sidecar with the note). Prevention: orient prints, for every project with a rapid-game checkout, the intake path, the count of shots newer than the last one handled, and their notes; the standing contract states the path.

kit-bug-shape: cap:bug:process-failure-marblequest-main-thread-2026-12-:c4be7bc6
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Landed d6128c58, runtime d6128c58: session start prints the F12 folder, shot count and newest notes (hooks/orient-screenshot-feedback.test.mjs, 13 passed). Not done: the one line in user-config/CLAUDE.global.md, which held another writer's uncommitted line.

## History
- [2026-12-23 18:48] (created) bug — process failure (marblequest main thread 2026-12-23): Chris said there is screenshot feedback and the session searched for the folder…
- [2026-12-24 04:58] (landed) d6128c58 Session start names the screenshot folder and its newest notes, and the accepted forms (implements KIT-T2202, KIT-T2215)
- [2026-12-24 05:09] (status) todo → doing
