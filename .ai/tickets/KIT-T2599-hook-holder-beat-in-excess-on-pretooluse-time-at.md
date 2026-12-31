---
id: KIT-T2599
title: hook holder-beat in excess on PreToolUse (time): at least 5 runs in 5 minutes, and half of all, passed the time budget
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T20:05:24Z
updated: 2026-12-31T17:33:30Z
---

## Description
Review the cause at once: what drives the runs, or what makes them slow, and remove it.

Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget.
Driven by: session bd9db1e2-13d0-4110-b876-1b6283c30293, a65bc539baeb1c330, Write.
Every hook's times: hook-service --times

holder-beat: 8 runs in the last 5 minutes, 5 over the time budget, 0 over the program budget, 0 programs started. Peak minute 2026-12-29T20:05:00.000Z: 8 runs, most by session bd9db1e2-13d0-4110-b876-1b6283c30293, a65bc539baeb1c330, Write. Slowest: 241 ms at 2026-12-29T20:05:18.854Z (session bd9db1e2-13d0-4110-b876-1b6283c30293, a65bc539baeb1c330, Write); 130 ms at 2026-12-29T20:05:23.782Z (session bd9db1e2-13d0-4110-b876-1b6283c30293, a65bc539baeb1c330, Write); 114 ms at 2026-12-29T20:05:21.929Z (session bd9db1e2-13d0-4110-b876-1b6283c30293, a65bc539baeb1c330, Write).

kit-bug-shape: hook-excess:time:holder-beat
first seen. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Found: held_later_in_message rechecks every other file of the message on each call (quadratic) and reads the transcript each time; 100-240 ms per Write at 14:05. Not fixed.

2026-12-30: the later-edits reading is not the cause (one read of the message is 2 to 3 ms). a625ea66 reads the running builds once per look instead of twice. Live service before it: median 42 ms, p90 131 ms over 11,528 runs, budget 100 ms. After, debug build on a loaded machine: 37 to 52 ms for a page or manifest, 81 to 95 ms for an existing Rust source, first call up to 144 ms. OPEN: about 45 ms of an existing Rust source is not explained; next place is the removal check (hook-holder-beat removed_in_use). To be measured in the release build after the next publish.

29d443ad: in a project with closed folders every command word that begins with file: (any case, after =, in quotes) is refused with the request for the plain path; the address reader is gone. Count of five days: 335 such words in 113 of 118,549 commands, none in the 179 commands of clean-room agents. kit_base percent.rs stays, doc_tree.rs uses it. hook-clean-room-gate --test gate 8 passed.

The note above on file: words is about the clean-room gate and belongs to KIT-T2574; disregard it here. What 29d443ad does for this ticket: the open 45 ms were the removal check, which compiled an import pattern and read the declarations again for every item of an existing Rust source, also when the edit took nothing away. That part went from 35-43 ms to 0.8 ms, a whole edit of an existing source from about 40 to 6-11 ms (debug build). A message of 30 new files still takes about 40 ms there. To be measured in the release build after the next publish; not closed before that.

Live since 22:00 local, service 093df0f6: 264 runs, median 58 ms, p90 98 ms, 24 over the 100 ms budget. 13 of the 24 took 11 to 186 s: these are the wanted waits of an edit for a running build. So the filing counts waits as slowness; to separate first, then the median.

Part landed in c14d38b2. Correction: an earlier note said the filing counts waits as slowness; wrong, the wait was already added to the budget. Since the 22:00 publish holder-beat ran 314 times, median 56 ms, p90 104 ms, with games building, so no quiet number. Next: read the beat.* parts in times.jsonl after the publish.

Built 2026-12-31. Measured live, 1751 runs with parts since midnight: median about 57 ms, p90 about 101 ms, budget 100. Cause: each edit wrote its two half-written records straight into the Claude home folder, about 16 ms each there and 1 ms or less two folders deeper (measured; why is not proven, a scanner or a watcher is likely). They now go to holders/_writes and to a writing folder in the slot folder. Same state, optimized build, before and after under a like load: 92 ms and 23 ms at the median for the whole check. Split of the old live median, estimated: own work about 15 ms, the place of the files about 40 ms, load a factor of 1.5 to 2. These are numbers of a loaded machine (CPU 25 to 54 %), not a quiet one. Left: the check for a removed item that is still used reads the whole crate and is rarely slow (p99 155 ms, largest 9.8 s); a cheap look before the parse was added, the cold read stays. New timing parts beat.admit.claim and beat.holders.mark. Tests: kit-store holes and holders_torn, kit-broker slots, hook-holder-beat port, batch_over, standing_claim_budget, running_build, wait, removal, one_message, one_writer, kit-build queue, admitted, message_marks, kit-sweep spared.

Live since runtime 7d086a47, first look: 5 runs, small edits of a scratch file, 15 to 22 ms (median 19), none past the budget; the 6 hours before: 1111 runs, median 61.5 ms, p90 107, 148 past the budget. CPU 55 to 77 %. Five small edits prove the place of the files, not the daily picture: read times.jsonl again after a day of work.

## History
- [2026-12-29 20:05] (created) bug — hook holder-beat in excess on PreToolUse (time): at least 5 runs in 5 minutes, and half of all, passed the time budget
- [2026-12-30 13:32] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session d8e82047-c590-46e1-aa04-62e18daf138f, afb30a54daf44ab07, Edit. Every hook's times: hook-service --tim
- [2026-12-31 04:01] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session d8e82047-c590-46e1-aa04-62e18daf138f, a55f29bfcdce18c81, Edit. Every hook's times: hook-service --tim
- [2026-12-31 09:03] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session d8e82047-c590-46e1-aa04-62e18daf138f, ae8be7830093d93f9, Write. Every hook's times: hook-service --ti
- [2026-12-31 10:17] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session d8e82047-c590-46e1-aa04-62e18daf138f, ae8be7830093d93f9, Edit. Every hook's times: hook-service --tim
- [2026-12-31 16:01] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session d8e82047-c590-46e1-aa04-62e18daf138f, a4c26e2f4e4c2dcff, Edit. Every hook's times: hook-service --tim
- [2026-12-31 17:16] (landed) 380dd152 Claim and slot records are half written away from the Claude home, where each cost 16 ms an edit (implements KIT-T2599)
- [2026-12-31 17:33] (status) todo → review
