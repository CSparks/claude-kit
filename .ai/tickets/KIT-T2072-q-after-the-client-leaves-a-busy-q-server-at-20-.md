---
id: KIT-T2072
title: q: after the client leaves a busy q server at 20 s (KIT-T2064), the in-process answer can fail with a bare 'q: database is locked' and no…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-18T03:39:59Z
updated: 2026-12-18T03:39:59Z
---

## Description
q: after the client leaves a busy q server at 20 s (KIT-T2064), the in-process answer can fail with a bare 'q: database is locked' and no results: seen 2026-12-17 21:2x on 'q code BLOCK TRIAGE (KIT-D154) --path hooks -l' in claude-kit while the server was refreshing; the lock wait in q-lock is bounded (10 s) but the fallback then errors instead of serving the last snapshot, so the 20 s limit turned a slow answer into a failed one

kit-bug-shape: cap:bug:q-after-the-client-leaves-a-busy-q-server-at-20-:d468c630
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-18 03:40] (created) bug — q: after the client leaves a busy q server at 20 s (KIT-T2064), the in-process answer can fail with a bare 'q: database is locked' and no…
