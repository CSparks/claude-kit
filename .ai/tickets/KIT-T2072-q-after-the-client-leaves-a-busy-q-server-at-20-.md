---
id: KIT-T2072
title: q: after the client leaves a busy q server at 20 s (KIT-T2064), the in-process answer can fail with a bare 'q: database is locked' and no…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-18T03:39:59Z
updated: 2026-12-18T03:49:51Z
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
- [2026-12-18 03:44] (status) todo → doing
- [2026-12-18 03:49] (comment) @claude: Cause: the in-process refresh writes changed files to the index in one transaction (code-index apply); while the residen (full comment #1 in ## Notes)
### comment #1 [2026-12-18 03:49] @claude
Cause: the in-process refresh writes changed files to the index in one transaction (code-index apply); while the resident server or another session holds the same index for writing past busy_timeout (5 s), that write threw SQLITE_BUSY, nothing caught it, and q printed 'q: database is locked' with no answer. Before the 20 s server wait such a caller usually waited for the server instead. Fix: refreshIndex leaves the index as it stands when the write meets a lock (applyUnlessBusy) and marks the result busy; q code then answers from that index with 'NOTE: the index <path> is being written by another q (the resident server or another session), so this answer comes from it as last refreshed: edits since then may be missing and a missing hit proves nothing', and gives no 'No hits' advice. Test: q-time-limit case 'an index another q holds for writing ...' (holds BEGIN IMMEDIATE on the index from the test) failed first with 'q: database is locked', now passes; q-time-limit 4/0, code-index 34/0, q 112/0, q-server 8/0, q-lock 6/0. Not covered: q sym and q file also take the busy path (no failure now) but print no busy note.
- [2026-12-18 03:49] (status) doing → review
