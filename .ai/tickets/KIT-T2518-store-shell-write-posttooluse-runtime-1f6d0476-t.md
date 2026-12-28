---
id: KIT-T2518
title: store-shell-write (PostToolUse, runtime 1f6d0476) told a session to undo .ai/tickets/INDEX.md and KIT-T2517 after one call ran node…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-28T20:34:03Z
updated: 2026-12-28T20:34:03Z
---

## Description
store-shell-write (PostToolUse, runtime 1f6d0476) told a session to undo .ai/tickets/INDEX.md and KIT-T2517 after one call ran node scripts/t.mjs notes, then git add, git commit and git push in claude-kit: every store write was made by the t verb or the commit landing stamp, none by hand (related KIT-T2516, KIT-T2388)

kit-bug-shape: cap:bug:store-shell-write-posttooluse-runtime-1f6d0476-t:599b9576
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-28 20:34] (created) bug — store-shell-write (PostToolUse, runtime 1f6d0476) told a session to undo .ai/tickets/INDEX.md and KIT-T2517 after one call ran node…
