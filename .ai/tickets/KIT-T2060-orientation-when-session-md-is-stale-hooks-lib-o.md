---
id: KIT-T2060
title: orientation: when SESSION.md is stale, hooks/lib/orient/record.mjs pushes the '!!
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T22:40:11Z
updated: 2026-12-17T22:49:07Z
---

## Description
orientation: when SESSION.md is stale, hooks/lib/orient/record.mjs pushes the '!! SESSION.md is STALE' line between the SESSION.md header and its gist, so the fitter reads the gist and the 'read .ai/SESSION.md' pointer as part of the STALE notice block (keep 3) and the SESSION.md block as a header with no body; an over-budget start cuts the gist under the STALE rule and names the cache file, not the SESSION.md pointer

kit-bug-shape: cap:bug:orientation-when-session-md-is-stale-hooks-lib-o:03b72571
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-17 22:40] (created) bug — orientation: when SESSION.md is stale, hooks/lib/orient/record.mjs pushes the '!!
- [2026-12-17 22:42] (status) todo → doing
- [2026-12-17 22:48] (comment) @claude: Fix: sessionSection pushes the stale notice ahead of the SESSION.md header, so the notice is its own block (never shorte (full comment #1 in ## Notes)
### comment #1 [2026-12-17 22:48] @claude
Fix: sessionSection pushes the stale notice ahead of the SESSION.md header, so the notice is its own block (never shortened past its own line) and the state lines and the 'read .ai/SESSION.md' pointer stay in the SESSION.md block, cut under its own rule (keep 4). Same lines reordered, so the output does not grow. Test in hooks/orient-notice-blocks.test.mjs: a stale SESSION.md with 8 state lines; the SESSION.md block holds the first state line and the pointer; at the largest budget that shortens the SESSION.md block it keeps the notice, the title and 3 state lines and the '… (+N lines)' pointer. Both cases failed on the old code; 16/16 pass now.
- [2026-12-17 22:48] (landed) 299d99da orientation: the stale SESSION.md notice sits ahead of the SESSION.md block, so the state lines are cut under their own
- [2026-12-17 22:49] (status) doing → review
