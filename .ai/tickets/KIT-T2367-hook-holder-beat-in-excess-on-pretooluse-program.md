---
id: KIT-T2367
title: hook holder-beat in excess on PreToolUse (program-starts): 5 of its last 5 runs started more programs than its budget of 0
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T01:56:07Z
updated: 2026-12-26T01:56:07Z
---

## Description
Review the cause at once: what drives the runs, or what makes them slow, and remove it.

Limit passed (program-starts): 5 of its last 5 runs started more programs than its budget of 0.
Driven by: session 1fee8f10-e98c-40d8-91ee-19fe09db942f, abe9f14c1fd53dbf9, Edit.
Every hook's times: hook-service --times

holder-beat: 5 runs in the last 5 minutes, 5 over the time budget, 5 over the program budget, 5 programs started. Peak minute 2026-12-26T01:56:00.000Z: 3 runs, most by session 1fee8f10-e98c-40d8-91ee-19fe09db942f, abe9f14c1fd53dbf9, Edit. Slowest: 1557 ms at 2026-12-26T01:56:03.444Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, abe9f14c1fd53dbf9, Edit); 1496 ms at 2026-12-26T01:55:56.001Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, abe9f14c1fd53dbf9, Edit); 1367 ms at 2026-12-26T01:56:01.947Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, abe9f14c1fd53dbf9, Edit).

kit-bug-shape: hook-excess:program-starts:holder-beat
first seen. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
See KIT-T2572: repeats of a claim refusal now start no program (standing_claim_budget); the first still starts two.

## History
- [2026-12-26 01:56] (created) bug — hook holder-beat in excess on PreToolUse (program-starts): 5 of its last 5 runs started more programs than its budget of 0
- [2026-12-26 02:37] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (program-starts): 8 of its last 13 runs started more programs than its budget of 0. Driven by: session 431ff3fc-bc40-45cb-b983-c7811bbb3de6, a19df92a9c6c07c0b, Edit. Every hook's times: hook-service
- [2026-12-26 03:57] (landed) 30491456 A build refusal by the write guard starts no program (implements KIT-T2367)
- [2026-12-26 18:13] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (program-starts): 5 of its last 5 runs started more programs than its budget of 0. Driven by: session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, a930ef749f3b8567e, Edit. Every hook's times: hook-service -
- [2026-12-26 19:12] (landed) 95fb7dc7 An edit in a submodule starts no program, nor does one's own claim (implements KIT-T2325, KIT-T2335, KIT-T2367)
- [2026-12-26 19:24] (comment) @claude: REDUCED, NOT REMOVED (95fb7dc7, 8c2c504d, published fa3117b3). Before (from 2026-12-26T07:30Z): 8 of 441 runs started 2  (full comment #1 in ## Notes)
### comment #1 [2026-12-26 19:24] @claude
REDUCED, NOT REMOVED (95fb7dc7, 8c2c504d, published fa3117b3). Before (from 2026-12-26T07:30Z): 8 of 441 runs started 2 to 4 programs, one resumed agent. Now 0 for an agent's own claim while HEAD stands (test 4 -> 0). Still 1 git call per file per new HEAD when another session or agent has that file recorded, and 2 more to see an uncommitted write. Removing those needs a reader of git's packed objects (the kit has no zlib dependency).
- [2026-12-29 16:11] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (program-starts): 5 of its last 6 runs started more programs than its budget of 0. Driven by: session bd9db1e2-13d0-4110-b876-1b6283c30293, a4db8605bd1182759, Edit. Every hook's times: hook-service -
