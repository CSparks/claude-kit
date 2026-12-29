---
id: KIT-T2603
title: sync-data at a Stop read projects/marblequest/SESSION.md as empty (2026-12-29 about 14:07) and refused the data commit; seconds later the…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T20:07:07Z
updated: 2026-12-29T20:07:07Z
---

## Description
sync-data at a Stop read projects/marblequest/SESSION.md as empty (2026-12-29 about 14:07) and refused the data commit; seconds later the file was whole, 145595 bytes, nothing lost. Likely cause, not proven: a writer of SESSION.md (t session, t decide) truncates and rewrites in place, so a reader can see it empty. Wanted: write to a temporary file and rename, in every store writer, and sync-data reads an empty file a second time before it refuses. SESSION.md has also grown to 145 KB although it is meant to be one screen

kit-bug-shape: cap:bug:sync-data-at-a-stop-read-projects-marblequest-se:486d9eac
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Part landed (kit-base whole_write, Rust anchor writer with archive, sync second look; tests green). STILL OPEN: the live 't session', 't decide' and ticket writes are Node (scripts/t-session.mjs, hooks/lib/store-write.mjs) and still write in place and never archive; the KIT-T2574 port of 't' must call kit_store::t_session (write_session/edit_session) and whole_write.

Handoff (usage limit). Done: daf319f8 (Rust writes go temp+rename, t session archive in Rust, sync looks twice). Open: the live t session, t decide and ticket writes are still Node (scripts/t-session.mjs, scripts/t.mjs, hooks/lib/store-write.mjs) and rewrite in place; no Rust t program exists (KIT-T2574), so it was not done. Order after this: KIT-T2599, T2591, T2598 with T2593, T2594, T2589, T2590, .mjs printers, plain cargo test --lib known-break coverage, check the KIT-T2588 wait when the asking writer also edited the broken crate.

## History
- [2026-12-29 20:07] (created) bug — sync-data at a Stop read projects/marblequest/SESSION.md as empty (2026-12-29 about 14:07) and refused the data commit; seconds later the…
