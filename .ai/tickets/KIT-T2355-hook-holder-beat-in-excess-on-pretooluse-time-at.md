---
id: KIT-T2355
title: hook holder-beat in excess on PreToolUse (time): at least 5 runs in 5 minutes, and half of all, passed the time budget
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes: KIT-T2572
superseded_by:
created: 2026-12-26T00:10:59Z
updated: 2026-12-29T02:41:24Z
---

## Description
Review the cause at once: what drives the runs, or what makes them slow, and remove it.

Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget.
Driven by: session 1fee8f10-e98c-40d8-91ee-19fe09db942f, aeebc8d5c3c1d6343, Edit.
Every hook's times: hook-service --times

holder-beat: 8 runs in the last 5 minutes, 6 over the time budget, 0 over the program budget, 0 programs started. Peak minute 2026-12-26T00:08:00.000Z: 3 runs, most by session 1fee8f10-e98c-40d8-91ee-19fe09db942f, aeebc8d5c3c1d6343, Edit. Slowest: 268 ms at 2026-12-26T00:08:14.431Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, ae78bafd9314168b2, Edit); 250 ms at 2026-12-26T00:09:10.679Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, ae78bafd9314168b2, Edit); 239 ms at 2026-12-26T00:06:35.754Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, ae78bafd9314168b2, Edit).

kit-bug-shape: hook-excess:time:holder-beat
first seen. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Handoff (agent a5fc3d6bb08ab6927, 2026-12-28 00:30Z).
State: uncommitted edit of mine in rust/crates/kit-store/src/turn_state.rs: read_last_records reads the end of the ledger instead of all 15 MB (same records; unit test extended). Unverified: run-20261228002103-jtl0 (cargo test -p kit-store --lib turn_state). Temporary probe rust/crates/hook-successor-gate/tests/zz_probe_starts.rs, run-20261228002... (rust/target/zz-starts.txt) prints the git calls of the successor check on the live record; delete the probe and rust/target/zz-state, zz-git-trace.txt before any commit.
Next: read both runs, commit turn_state.rs, then name the programs from the probe. successor-gate and handback-directive run the same two calls (live_roster_rows, reconcile_handbacks) and road-generator has no landed run, so landed_on_main is not the source. crate-check: 79f3db57 (another writer) is committed but not in runtime e5ce54d1; publish, then re-measure (25 of 1176 stops over 4 programs since 22:00Z). framework-drift-stop (KIT-T2371): 4-7 git per stop of a session that wrote framework files; budget_for allows programs only when a submodule was touched, so reaching 0 needs either cached git answers or a budget decision, which is not an agent choice. Tried and withdrawn: skipping old claim files by mtime (kit-store parity test fails under a supplied clock).
Not started: KIT-T2487 (landed.rs looks for the last written text of a file in a commit on origin/main; a file another writer changed after is reported), and the capture on parallel edits half refused during a build.

Update (agent a5fc3d6bb08ab6927, 2026-12-28 00:31Z): runtime published at 62c7d938 (includes 79f3db57), so crate-check can be re-measured from 00:28Z on. The probe file zz_probe_starts.rs is deleted; its run never ran and will fail. turn_state.rs is still uncommitted: read run-20261228002826-w40d (cargo test -p kit-store --lib turn_state, rust/target/tail2.txt), then commit that one file.

turn_state.rs is committed (1cd7c5eb) and published; nothing of agent a5fc3d6bb08ab6927 is uncommitted.

Cause (session bd9db1e2, about 12 agents, CPU 44-70): an edit beside a live build asks whether any module reaches the file, and asked it twice; each ask read all 741 Rust files of the crate (43-53 ms). Passing edits of the not-yet-declared halves of a module split ran 125-155 ms against a 100 ms budget. Fix: hook-file-rules unreachable_source keeps each file's text and declarations while its stamp holds, the stamp taken from the folder listing; kit-base FileMemo::try_get_at. Live crate after: 6-9 ms an ask (first ask 40-60 ms). Test hook-holder-beat unreached_budget: 410 ms before, passes after; it also checks that a declaration written since holds the edit. Also: compare_pure was red before this change (its marker row omitted file and hash, added to the marker in KIT-T2466); fixed. Not confirmed live yet. Left: refused edits ran 144-467 ms in 9 rows, to be re-read on the new runtime; a first look on a cold machine still reads the whole crate (one probe 500 ms under virus scan).

Live on 16994307, 2026-12-29 02:09-02:38Z: holder-beat 315 edits and writes, median 44-45 ms, 7 over (2 percent, was 54 of 786, 7 percent); the excess condition (half of runs over) no longer holds. Left: a refusal after the full 240 s wait is still flagged over by about 0.1 s of judging. Test hook-holder-beat unreached_budget, commit 16994307.

From KIT-T2572 (superseded by this): fixed in 5d97717c. Slow and program-starting holder-beat runs are claim refusals (2 git calls, 150-500 ms). The message hold was not firing on an immediate refusal because the transcript does not yet hold the call; now judged by the newest api-request entry, finished marks deleted, an uncommitted verdict kept while HEAD and file stand. A first refusal of a file still starts 2 programs. Live since 10:31 local: marks folder 21 -> 1, no immediate refusal with follow-ups seen yet (84 runs, 1 with programs). Cause of the slower passed runs (holder-beat/pre-write median ratio 2.1 -> 3.2 over the morning) is open. A main-thread message with no api-request entry before it may be held with the previous one (over-refusal only).

Passed-run slowdown, per published version and half hour: median 31-38 ms until 03:00 local, 40-45 ms from 03:30, 53-60 ms from 09:30. Neither step has holder code behind it (git diff over 9dc801f1..aa267c25 and c0a76086..79373247 touches no code on the check's pass path); pre-write stays 16-20 ms. In the last window other file-reading checks are slower too (PostToolUse Bash hand-write-detect 12 -> 17 ms). No publish to roll back; which state or disk load drives it is not established.

## History
- [2026-12-26 00:11] (created) bug — hook holder-beat in excess on PreToolUse (time): at least 5 runs in 5 minutes, and half of all, passed the time budget
- [2026-12-26 01:20] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session 1fee8f10-e98c-40d8-91ee-19fe09db942f, aeebc8d5c3c1d6343, Edit. Every hook's times: hook-service --tim
- [2026-12-26 02:40] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session 1fee8f10-e98c-40d8-91ee-19fe09db942f, ad09a652796b0945e, Edit. Every hook's times: hook-service --tim
- [2026-12-26 02:54] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session 431ff3fc-bc40-45cb-b983-c7811bbb3de6, a27a914eacc97aa87, Edit. Every hook's times: hook-service --tim
- [2026-12-26 04:14] (landed) af91f036 The write guards read only what an edit needs (implements KIT-T2355)
- [2026-12-26 06:00] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session 431ff3fc-bc40-45cb-b983-c7811bbb3de6, a9b9dcf28069a6068, Edit. Every hook's times: hook-service --tim
- [2026-12-26 20:59] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, ad3c57677c7b76243, Edit. Every hook's times: hook-service --tim
- [2026-12-26 21:17] (landed) 4106703e A held edit no longer reads a whole crate's source to ask if a build reads the file (implements KIT-T2355)
- [2026-12-26 21:19] (comment) @claude: 4106703e. Live 06:00Z-21:00Z: passing edits median 8.7 ms, 34 of 1943 over 100 ms; refused edits (a build compiles the f (full comment #1 in ## Notes)
### comment #1 [2026-12-26 21:19] @claude
4106703e. Live 06:00Z-21:00Z: passing edits median 8.7 ms, 34 of 1943 over 100 ms; refused edits (a build compiles the file) median 306 ms, 42 of 45 over. Cause proved by probe: the check of whether any build reads the file read and regex-stripped every source file of the crate, 2.9 s cold and 38-45 ms warm on the road-generator game crate; now 59 ms first and 11 ms warm. Not profiled: the rest of the refused path (broken-crate note, message, batch record), and the one 8 s passing run. Needs a quiet machine: live refused-edit times, and a true cold-disk run.
- [2026-12-27 04:25] (comment) @claude: @claude: cause of the slow runs found. Since 27 Dec 00:00, 194 holder-beat runs, 13 over 100 ms, 11 of them refused edit (full comment #2 in ## Notes)
### comment #2 [2026-12-27 04:25] @claude
@claude: cause of the slow runs found. Since 27 Dec 00:00, 194 holder-beat runs, 13 over 100 ms, 11 of them refused edits (300-600 ms); passing edits p50 11 ms. The state folder's 18698 files play no part (holder-beat never lists the folder); two of its ledger FILES do, on refused edits only: the crate check ledger (15 MB, 2563 records) was parsed whole to keep 400. Now only the last 400 lines per tree and the writer's own tool-write lines are parsed: ledger read 112-139 ms -> 48-57 ms (release probe, machine loaded). The refused path is likely still over 100 ms; the rest is not profiled. The ledger itself still grows without bound.
- [2026-12-27 04:26] (landed) 5c228740 A refused edit parses only the newest check records (implements KIT-T2355)
- [2026-12-27 16:54] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, a953533fa4e116a6c, Edit. Every hook's times: hook-service --tim
- [2026-12-27 18:16] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session 96ca10c2-e760-4ffb-8224-e8adf3c87764, a4fc2e32086b36ebd, Edit. Every hook's times: hook-service --tim
- [2026-12-27 18:20] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session 96ca10c2-e760-4ffb-8224-e8adf3c87764, a0692c02563e2e0cf, Edit. Every hook's times: hook-service --tim
- [2026-12-27 19:17] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session 96ca10c2-e760-4ffb-8224-e8adf3c87764, a6b7923e9ac1f1a99, Edit. Every hook's times: hook-service --tim
- [2026-12-27 20:38] (comment) @claude: Cause narrowed from times.jsonl since 2026-12-27T00:00Z (measured under load): holder-beat was over its 100 ms in 173 of (full comment #3 in ## Notes)
### comment #3 [2026-12-27 20:38] @claude
Cause narrowed from times.jsonl since 2026-12-27T00:00Z (measured under load): holder-beat was over its 100 ms in 173 of 294 refused edits and 50 of 936 passing ones, so the refused path is the excess. Probes queued: run-20261227203551-qyr4 (hook-holder-beat tests/zz_probe_refusal.rs, each refusal step on copied state; rust/target/zz-ref2.txt) and run-20261227203305-2zaq (hook-orient tests/zz_probe_orient.rs, each session-start section, for KIT-T2323; rust/target/zz-orient.txt). Delete both probe files and rust/target/zz-state, zz-slots before any commit.
- [2026-12-27 21:03] (comment) @claude: Refused path split: parsing the whole toolwrites ledger 50-86 ms (fixed in the tree, hook-holder-beat/src/batch_continue (full comment #4 in ## Notes)
### comment #4 [2026-12-27 21:03] @claude
Refused path split: parsing the whole toolwrites ledger 50-86 ms (fixed in the tree, hook-holder-beat/src/batch_continue.rs, parses only the writer's lines), reading the newest 400 of 2573 check records 43-47 ms (15 MB ledger, not changed), first transcript read 370-430 ms once per transcript. Warm refusal 57-78 ms before the fix on a lighter machine.
- [2026-12-27 21:20] (comment) @claude: Committed 32ed72b5. The writer filter is a superset of same_writer_id by construction (agent id, else session|, both wri (full comment #5 in ## Notes)
### comment #5 [2026-12-27 21:20] @claude
Committed 32ed72b5. The writer filter is a superset of same_writer_id by construction (agent id, else session|, both written verbatim in the record). A test for it is in batch_continue.rs, not yet committed: run-20261227211629-ywwo (cargo test -p hook-holder-beat --lib batch_continue, output rust/target/t-batch.txt) was still queued. Next: read it, then commit the test citing this ticket.
- [2026-12-27 21:23] (comment) @claude: The writer test passed (run-20261227211629-ywwo) and is committed. Runtime published at 598a9ba6 carries the fix; no live timing run read since.
- [2026-12-27 21:23] (landed) a096473b Test which writer may continue a landed batch (implements KIT-T2355)
- [2026-12-27 21:24] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, a60c2b10412f81edd, Edit. Every hook's times: hook-service --tim
- [2026-12-28 00:19] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, a5fc3d6bb08ab6927, Edit. Every hook's times: hook-service --tim
- [2026-12-28 00:42] (landed) 1cd7c5eb A ledger's newest records are read from its end, not from the whole file (implements KIT-T2355)
- [2026-12-29 01:41] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session bd9db1e2-13d0-4110-b876-1b6283c30293, aeea65afbf0877336, Edit. Every hook's times: hook-service --tim
- [2026-12-29 02:07] (landed) 16994307 The unreached-file verdict keeps what it read of each source (implements KIT-T2355)
- [2026-12-29 02:41] (status) todo → review
