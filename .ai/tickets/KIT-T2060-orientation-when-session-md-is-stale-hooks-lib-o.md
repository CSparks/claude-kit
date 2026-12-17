---
id: KIT-T2060
title: orientation: when SESSION.md is stale, hooks/lib/orient/record.mjs pushes the '!!
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T22:40:11Z
updated: 2026-12-17T22:40:11Z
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
