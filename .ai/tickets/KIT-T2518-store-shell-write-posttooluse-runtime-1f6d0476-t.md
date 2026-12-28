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

## Notes
Fixed in 5eae8bba and 87bed244 (published): t, cap, rem, the view rebuild and the landing stamp record each store file before and after, and a change is left unnamed only when this call's records lead from the file as it stood to the file as it is. Tests: hand_write 21 (the spelling case and the earlier-call case failed before; the three hand-edit orders are guards), commit stamp port 4, store-record.test 1. Deliberate bypasses remain: writing the record file, or preloading code into a verb process. This note was written live as the reported form, followed by git add and commit.

## History
- [2026-12-28 20:34] (created) bug — store-shell-write (PostToolUse, runtime 1f6d0476) told a session to undo .ai/tickets/INDEX.md and KIT-T2517 after one call ran node…
- [2026-12-28 20:35] (landed) 9786d802 Store: the build width landing and the store-write flag it met (implements KIT-T2517, KIT-T2518)
- [2026-12-28 20:54] (landed) 5eae8bba The store's verbs record what they write, so a shell call is judged by the file and not its spelling (implements KIT-T25
- [2026-12-28 21:00] (landed) 87bed244 A cut record line does not stop recording, and a record still being written is waited for (implements KIT-T2518)
- [2026-12-28 21:03] (landed) 42b24cce Store: record the store-write fix, written through the forms that were reported (implements KIT-T2518, KIT-T2516, KIT-T2
