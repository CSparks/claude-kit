---
id: KIT-T2511
title: Hook excess and check-fault tickets are lost when the filer passes its 5 s limit: the filer (node hooks/lib/check-fault-file.mjs,…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-28T17:49:43Z
updated: 2026-12-28T17:49:43Z
---

## Description
Hook excess and check-fault tickets are lost when the filer passes its 5 s limit: the filer (node hooks/lib/check-fault-file.mjs, rust/crates/kit-store/src/tickets/check_fault.rs:19 FILE_LIMIT_MS 5000, run at :181) is stopped, its output is empty, every id reads as not filed and the session is told 'Nothing could be filed'. Seen 2026-12-28 17:37:41Z, session bd9db1e2 (marblequest): the '(filing tickets)' row in the hook times took 5025 ms for the handback-directive excess (KIT-T2510, then captured by hand). '(filing tickets)' over all records: median 1.7 s, p90 5.1 s, 75 of 237 over budget. Same symptom in KIT-T2430, KIT-T2423, KIT-T2484, KIT-T2324. Inferred from the duration; the filer's error was not observed. Found while fixing KIT-T2510; not fixed there.

kit-bug-shape: cap:bug:hook-excess-and-check-fault-tickets-are-lost-whe:69ca58fc
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-28 17:49] (created) bug — Hook excess and check-fault tickets are lost when the filer passes its 5 s limit: the filer (node hooks/lib/check-fault-file.mjs,…
