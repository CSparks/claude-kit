---
id: KIT-T2552
title: hook-holder-beat test unreached_budget fails: an edit of an unreached file in a 3000-file crate takes about 250 ms at best against a 100…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T08:47:12Z
updated: 2026-12-29T08:47:12Z
---

## Description
hook-holder-beat test unreached_budget fails: an edit of an unreached file in a 3000-file crate takes about 250 ms at best against a 100 ms budget, with and without the removal check of KIT-T2547 (measured 2026-12-29, debug build)

kit-bug-shape: cap:bug:hook-holder-beat-test-unreached-budget-fails-an-:e5b4c56e
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause (2026-12-29): the test times an unoptimized build. Every run of it before commit 16994307, red (410 ms) and green, was `cargo test --release` (agent transcript of a5008c74); plain `cargo test` of it was first run today. No commit made it slow: the path an unreached edit takes (rust_files, source, the named-module match, two asks per edit) is unchanged since 16994307; the only hot-path additions are the removal check (same time with it switched off: 255 against 248 ms) and a queue-ticket field.

Timings, 3000-file crate, warm: one reachability ask 110-130 ms unoptimized, 15-18 ms optimized. Whole check 270-300 ms unoptimized (42-50 ms without the 3000 files: two asks), 42-48 ms optimized (CPU 76-90). `cargo test --release -p hook-holder-beat --test unreached_budget` passes at CPU 30 with 9dc801f1's source; unoptimized it fails at every load measured (CPU 29-91: 248-299 ms). Published hook live: median 39 ms, p90 119 ms over 13280 runs (hook-service --times). No run on an idle machine: not checked.

Proposed, not done (limit and assertion unchanged): assert counts in every build (two reachability asks an edit; a second ask reads no source from disk), and time the 100 ms only in an optimized build, which is what runs. Needs the coordinator's or Chris's word, since it moves when the limit is checked.

Inside one unoptimized ask of about 115 ms: joining the 3010 listed paths 32 ms, resolving and lower-casing them 18 ms, listing the folder with metadata 2 ms, a warm memo pass 3 ms; the rest (the named-module match and the loop around it) was not measured.

Done on the coordinator's word (2026-12-29): unreached_budget now asserts, in every build, two reachability asks and zero source reads on a second edit, and times the unchanged 100 ms only where debug assertions are off. Why: the limit is a limit of the published, optimized hook; unoptimized it measured the build, not the hook. Passed both ways. The optimized run is NOT in a scheduled test run: the kit has none (the daily suite is off by KIT-D209 and publish runs no tests, KIT-D162). The same 100 ms is checked on the published hook by the time-excess watcher that files a ticket when holder-beat passes it (KIT-T2355 was filed that way).

## History
- [2026-12-29 08:47] (created) bug — hook-holder-beat test unreached_budget fails: an edit of an unreached file in a 3000-file crate takes about 250 ms at best against a 100…
