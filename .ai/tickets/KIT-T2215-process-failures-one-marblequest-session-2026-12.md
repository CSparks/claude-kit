---
id: KIT-T2215
title: Process failures, one MarbleQuest session 2026-12-23, all refused before harm.
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-23T20:26:20Z
updated: 2026-12-24T05:09:22Z
---

## Description
Process failures, one MarbleQuest session 2026-12-23, all refused before harm. ROOT CAUSE: the source-shell gate and build gate state their accepted command forms only after a refusal, so a session learns each form by failing. Shapes: git checkout --theirs on a conflicted file; cargo build without the build-writer prefix; an Edit growing a file over 600 lines; shell reads of repo files. PREVENTION: the session-start digest lists the accepted form for each (conflict resolution = Edit on the markers; the build prefix line; new module past 600 lines).

kit-bug-shape: cap:bug:process-failures-one-marblequest-session-2026-12:a30bd628
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Landed d6128c58, runtime d6128c58: session start states the conflict, file-size and cargo-prefix forms; shell reads were already stated (orient-screenshot-feedback 13 passed, agent-gate-guide 26 passed, rule-block 40 passed).

## History
- [2026-12-23 20:26] (created) bug — Process failures, one MarbleQuest session 2026-12-23, all refused before harm.
- [2026-12-24 04:58] (landed) d6128c58 Session start names the screenshot folder and its newest notes, and the accepted forms (implements KIT-T2202, KIT-T2215)
- [2026-12-24 05:09] (status) todo → review
