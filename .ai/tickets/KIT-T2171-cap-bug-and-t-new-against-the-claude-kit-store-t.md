---
id: KIT-T2171
title: cap bug and t new against the claude-kit store take over 80 seconds (seen twice 2026-12-22, once stopped by an 80 s limit so no ticket was…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-22T22:31:18Z
updated: 2026-12-22T22:31:18Z
---

## Description
cap bug and t new against the claude-kit store take over 80 seconds (seen twice 2026-12-22, once stopped by an 80 s limit so no ticket was filed)

kit-bug-shape: cap:bug:cap-bug-and-t-new-against-the-claude-kit-store-t:55dffd2a
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Measured 2026-12-22 with node --cpu-prof on the run that filed this ticket: 4 s wall, 3.5 of 4.1 s of CPU samples in readFileUtf8. The capture reads every ticket file of the stores from disk for the duplicate hints (cap-dedup.mjs: query similar with noDb) and the lapsed-reopen scan. The first run of the day took 88 s wall (KIT-T2170). The 88 s was NOT reproduced, so its cause is not proven. Likeliest: a cold file cache plus antivirus over some thousands of files, on a loaded machine (CPU 90% earlier, q server not answering within 20 s). Fix to try: serve both scans from the stat-keyed cache (hooks or scripts lib/stat-cache.mjs) so an unchanged ticket is not reread, and time the stages of cap under load first.

Waits read from the code (not measured; the 88 s was not reproduced): t.mjs refresh after a ticket write runs index-tickets as a child with a 60 s limit, then a trail query and a shared-cache hydrate; a kit bug or feature capture reaches the same writer through fileKitBug. The hydrate writer handle is opened with no busy timeout, so a held write lock fails it at once rather than stalling. Candidate: the index child running to its limit on a loaded machine, plus the unindexed ticket reads. Next step: time each stage of cap under load.

Stages timed 2026-12-22 16:55 against the real store, CPU 63 percent with one gate test file running: node start 0.17 s, lapsed-reopen scan 1.42 s, duplicate hints 0.20 s, index-tickets child 3.38 s, trail query 0.46 s, hydrate 0.05 s (about 5.7 s in all; the earlier whole cap run took 4 s). None of these runs shows the 88 s, so the cause is not established and nothing was changed. The index child is the largest stage and is the one that would grow most under heavier load, but that is not measured.

CAUSE SHOWN by a second run of the same stage script, 2026-12-22 17:09, CPU 97 percent from other work: node start 0.26 s, lapsed-reopen scan 117.46 s, duplicate hints 0.75 s, index-tickets child 11.88 s, trail query 3.15 s, hydrate 0.09 s. The lapsed-reopen scan (scripts/lapsed-reopen.mjs scanStore) reads every ticket file, open and archived, one by one before the capture is written (cap.mjs, dupLines). It took 1.4 s at 63 percent. The index child is not the cause, so nothing was changed. Fix to make: write the ticket and print its id before reopen and hint work, or serve scanStore from the stat-keyed cache.

81b3c7d7: the board rebuild failed again after a t notes (killed at its 60 s limit while a release build ran). The 60 s was not reproduced; on the same store it took 6.0 s at 100 percent CPU and 3.6 s at 82, and a profile put 4.5 of 6.0 s in reading ticket files, each opened by all three passes. Those passes now read through the stat cache: 1.2 to 1.3 s warm, 2.4 s filling it (CPU 32 percent, so not a like-for-like comparison). The lapsed-reopen scan named above was not touched.

## History
- [2026-12-22 22:31] (created) bug — cap bug and t new against the claude-kit store take over 80 seconds (seen twice 2026-12-22, once stopped by an 80 s limit so no ticket was…
- [2026-12-23 00:16] (landed) 14f4c1b3 cap and t new print the item's id as soon as it is written, before scanning or indexing the store (implements KIT-T2171)
- [2026-12-29 00:00] (landed) 81b3c7d7 The board rebuild reads each unchanged ticket from the stat cache (implements KIT-T2171)
