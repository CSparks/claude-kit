---
id: KIT-T2440
title: q: refuse closed paths when a brief is marked clean room (a clean-room audit printed ~15 lines of closed Plaits source through an…
type: feature
status: review
priority: medium
milestone:
labels: [kit-feature]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T18:03:41Z
updated: 2026-12-27T18:13:52Z
---

## Description
q: refuse closed paths when a brief is marked clean room (a clean-room audit printed ~15 lines of closed Plaits source through an over-wide q code search, GrooveGrid GG-T306)

kit-bug-shape: cap:feature:q-refuse-closed-paths-when-a-brief-is-marked-cle:428bac24
first seen in GrooveGrid. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] A project lists closed files and directories under `closed_paths` in `.ai/config.yml`.
- [x] With `--clean-room`, `q code|sym|file` leaves closed files out of every answer and says so.
- [x] With `--clean-room`, a named closed target (`--path`, `--dir`, `--rev`, `q lines <file>`) is refused.
- [x] With `--clean-room` and no declared list, q refuses and reads nothing back.
- [x] Without the switch every answer is unchanged.

## Plan
1. `scripts/q-closed.mjs` owns the test; `closedPaths` in `hooks/lib/config.mjs` reads the list; a failing test first.

## History
- [2026-12-27 18:03] (created) feature — q: refuse closed paths when a brief is marked clean room (a clean-room audit printed ~15 lines of closed Plaits source through an…
- [2026-12-27 18:13] (status) todo → review
