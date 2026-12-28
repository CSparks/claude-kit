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
supersedes: KIT-T2513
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

## Notes
Cut-off confirmed from the hook times: of 238 '(filing tickets)' rows 52 ended at 5000-5100 ms and 13 more at 5100-5300 ms (FILE_LIMIT_MS 5000; kit_base::runner stops the program and the output is empty), and KIT-T2386, the open ticket of the 17:37Z shape, got no 'seen again' line. Trace half landed in 4483b828: each ticket is kept under <CLAUDE_HOME>/claude-kit-unfiled until the filer comes through it, and the next filing takes it along (check_fault/unfiled.rs). No timer: it waits for the next fault. NOT fixed, the speed half, in scripts outside that change: filing a shape already open takes about 285 ms and a new one 815-885 ms against a copy of the store (bare node 43 ms; CPU 65 percent before, 41 after), so load takes it past 5 s. Code read, split not profiled: scripts/kit-bug.mjs imports the whole t CLI and openKitBugFor reads every ticket; a new ticket also reads every store file twice more (scripts/id-utils.mjs maxStoreNum for reserveNextId, then idExists in scripts/t.mjs scaffoldNew). scripts/t.mjs had another session's uncommitted edits. A completed filer that answers an empty id (fileKitBug swallows its errors) is still lost. The excess notice still says 'file a kit bug with this text' for a filing that now waits (rust/crates/hook-service/src/excess.rs:351), which can duplicate a ticket.

Correction: that load takes a filing past 5 s is an inference, not measured. 19 of the 65 cut-off rows share a second with a hook's 'passed its limit' row, which supports a stalled machine for those only, not for 17:37Z. Status: cut-off confirmed, no-loss trace live in runtime f13d14f3 and not yet exercised by a real filing, speed half not fixed, ticket open. Trace gaps: nothing retries before the next fault; a ticket the filer always stops at waits for good; keeping the finished part of a stopped run is untested against the real filer.

Speed half. Profiled on a copy of the store (CPU 49 percent before, 47 after): an open shape took 306-431 ms (1,095 ticket reads 85 ms, the rest node start and imports), a new fault 907-1090 ms (7,129 file reads 591 ms: openKitBugFor, then maxStoreNum and idExists each reading every store file). Fix: scanStores and openKitBugFor keep what they read of each file with its time and size (hooks/lib/stat-cache.mjs) and open only changed files; no change to scripts/t.mjs. After, same copy (CPU 44 percent before and after): open shape 213-226 ms, new fault 403-466 ms, 679 ms on the run that built the cache. All 1,386 shapes of the copy find the same ticket as a whole read (scripts/kit-bug-dedup.test.mjs, KIT_DEDUP_STORE). Left: node start and importing the t CLI (about 180 ms); the timings are of a warm file cache, not of a stalled machine. Also closed: a filing answered with no ticket number now stays kept (not in a gate dry run), and the excess notice no longer asks for a hand filing. Open gaps: nothing retries before the next fault; a ticket that never gets a number (the filer always stops at it, or the machine has no kit store) waits for good, one file per shape; keeping the finished part of a stopped run is untested against the real filer; the check-fault notice (check_fault.rs described) still says to report it to the coordinator, which matches the JavaScript.

## History
- [2026-12-28 17:49] (created) bug — Hook excess and check-fault tickets are lost when the filer passes its 5 s limit: the filer (node hooks/lib/check-fault-file.mjs,…
- [2026-12-28 18:07] (landed) 4483b828 A fault filing that is cut off is filed by the next one (implements KIT-T2511)
- [2026-12-28 18:07] (landed) f13d14f3 Store: what the filer spends time on, and the reply-check choice (implements KIT-T2511, KIT-T2512)
- [2026-12-28 18:15] (landed) 406e9ce6 Store: the filing slowness is not measured; what the trace leaves open (implements KIT-T2511)
- [2026-12-28 18:24] (landed) 53709ded Filing a kit ticket opens only the store files that changed (implements KIT-T2511)
