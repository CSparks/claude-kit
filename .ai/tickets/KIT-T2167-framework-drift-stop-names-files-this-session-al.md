---
id: KIT-T2167
title: framework-drift-stop names files this session already committed and pushed as its own leftover work when another writer edits them…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-22T21:12:17Z
updated: 2026-12-22T21:17:05Z
---

## Description
framework-drift-stop names files this session already committed and pushed as its own leftover work when another writer edits them afterwards. Root cause to confirm: ownership is judged by path from the session's write ledger and never ends when the path's content written by the session is in a commit. Seen twice on 2026-12-22 in road-generator/rapid-game: README.md, docs/CHOICES.toml, rust/core/rg-rng/Cargo.toml after 22b43daf9 was on origin/main.

kit-bug-shape: cap:bug:framework-drift-stop-names-files-this-session-al:369a2aa7
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause: lib/framework-drift/unfinished.mjs matched dirty files by path alone against every file the session ever wrote with Edit or Write, so a later writer dirtying a landed file counted as this session. Fix: the transcript reader keeps each path latest write time and text; a write is landed when a commit on origin/main changing the file, authored at or after it, holds that text (landed.mjs). No time, no text (a notebook edit, a deletion-only edit) or text changed before the commit stays held. Unchanged: any local commit not on origin/main in a checkout the session wrote into still blocks, whoever made it; a failed Edit after a commit still counts as the latest write and holds. framework-drift-stop 16/0.

## History
- [2026-12-22 21:12] (created) bug — framework-drift-stop names files this session already committed and pushed as its own leftover work when another writer edits them…
- [2026-12-22 21:17] (status) todo → review
- [2026-12-22 21:17] (landed) eeb52604 A framework write already on origin/main is no longer the session's leftover (implements KIT-T2167)
