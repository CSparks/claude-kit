---
id: KIT-T2536
title: Process failure, recurring: a new Rust file that derives Component, Resource, Event or Message is written without 'use…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T06:20:30Z
updated: 2026-12-29T06:20:30Z
---

## Description
Process failure, recurring: a new Rust file that derives Component, Resource, Event or Message is written without 'use rg_engine::derive_paths::*;', so the crate fails with E0433 (cannot find bevy_ecs) and holds up the other writers. Seen 2026-12-29 in marblequest tests/hidden_rooms_live/chest.rs (crate-check); MAR-T034, MAR-T071, MAR-T082 and MAR-T089 mention the same missing import. Root cause: the macros need an import no brief or pre-write check names. Prevention wanted: a pre-write check in repos using rapid-game that refuses such a derive in a file without the import, or rg_engine's prelude carrying the paths.

kit-bug-shape: cap:bug:process-failure-recurring-a-new-rust-file-that-d:6ca0f4c3
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
No existing file-creation note fits as it is (the unlinked-module note fires once a writer and only for src/), so it rides the same hook run as a second note: no new hook. A created .rs file that derives Component, Resource, Event or Message, names neither derive_paths nor bevy, in a package built on rg-engine, is told the line `use rg_engine::derive_paths::*;`. A note, nothing refused. Not seen: a derive added by a later Edit. Test: notice 8.

## History
- [2026-12-29 06:20] (created) bug — Process failure, recurring: a new Rust file that derives Component, Resource, Event or Message is written without 'use…
