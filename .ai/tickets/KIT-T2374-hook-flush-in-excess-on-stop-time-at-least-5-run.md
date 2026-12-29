---
id: KIT-T2374
title: hook flush in excess on Stop (time): at least 5 runs in 5 minutes, and half of all, passed the time budget
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T02:29:17Z
updated: 2026-12-26T02:29:17Z
---

## Description
Review the cause at once: what drives the runs, or what makes them slow, and remove it.

Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget.
Driven by: session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool.
Every hook's times: hook-service --times

flush: 5 runs in the last 5 minutes, 5 over the time budget, 0 over the program budget, 0 programs started. Peak minute 2026-12-26T02:28:00.000Z: 3 runs, most by session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool. Slowest: 988 ms at 2026-12-26T02:28:02.434Z (session 01a2af2e-737a-7983-a48a-d238ebd5e9c9, main thread, no tool); 609 ms at 2026-12-26T02:25:44.513Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool); 204 ms at 2026-12-26T02:26:24.251Z (session 431ff3fc-bc40-45cb-b983-c7811bbb3de6, main thread, no tool).

kit-bug-shape: hook-excess:time:flush
first seen. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
2026-12-29: flush is not covered by the transcript-search fix (it never calls it). On runtime 5eea8901 its Stop median is 97 ms, p90 157 ms (budget 50) and it recorded no parts; 10d28504 times each step (flush.asks, .orphans, .turn, .rulings, .landings, .anchor, .uat, .wiring, .citations, .health). Next: read those parts from times.jsonl after publish and fix the dominant one. Not fixed yet.

## History
- [2026-12-26 02:29] (created) bug — hook flush in excess on Stop (time): at least 5 runs in 5 minutes, and half of all, passed the time budget
- [2026-12-26 04:38] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool. Every hook's times: hook-service --times 
- [2026-12-26 07:15] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session 431ff3fc-bc40-45cb-b983-c7811bbb3de6, main thread, no tool. Every hook's times: hook-service --times 
- [2026-12-26 19:20] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session 01a2b11f-2d2a-71c3-bf55-0ad199e7fa39, main thread, no tool. Every hook's times: hook-service --times 
- [2026-12-26 23:09] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, main thread, no tool. Every hook's times: hook-service --times
- [2026-12-27 08:11] (comment) @claude: Timing log since 2026-12-27T00:00Z, read about 07:40Z, no code changed. flush: 85 Stop runs, 81 past its budget, p50 118 (full comment #1 in ## Notes)
### comment #1 [2026-12-27 08:11] @claude
Timing log since 2026-12-27T00:00Z, read about 07:40Z, no code changed. flush: 85 Stop runs, 81 past its budget, p50 118 ms, p90 471 ms, max 9433 ms, none started a program; 57 past 100 ms, 34 of those with another hook of the same event past 100 ms. So the median run is itself over budget (steady in-process cost), and the tail is partly a shared stall. holder-beat: 899 runs, none started a program, p50 12 ms, p90 85 ms, max 10916 ms (one Write), 79 past 100 ms (11 with another hook past 100 ms). Slow share by writer: ad3c5767 27 of 93, a953533f 32 of 135, a60c2b10 0 of 81: depends on what is edited, cause not proven. It reads holders, claims and build holds from files on every edit (hook-holder-beat/src/lib.rs). Next, once builds are free: release probe timing each read for flush and holder-beat.
- [2026-12-27 16:21] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, main thread, no tool. Every hook's times: hook-service --times
- [2026-12-27 16:39] (landed) aa37f5da A stop reads the transcript for the handoff footer only when it blocks (implements KIT-T2374)
- [2026-12-27 16:40] (comment) @claude: Release probe against a 21 MB main transcript, 2026-12-27: flush's handoff step built its exclusion footer on every stop (full comment #2 in ## Notes)
### comment #2 [2026-12-27 16:40] @claude
Release probe against a 21 MB main transcript, 2026-12-27: flush's handoff step built its exclusion footer on every stop, which reads the whole transcript (25-33 ms; 7 ms after). Fixed in aa37f5da; warm stop 76-83 ms before, 49-50 ms after (budget 50 ms). Still costly: the ruling check, 31-41 ms of which reading every inbox body from the cache database is 17-22 ms; a first stop of a turn adds about 100 ms reading the transcript and 100-120 ms looking for landings. agent-roster (KIT-T2411): on a 43 MB transcript the stop reads it in outcome (140 ms), background-shell search (69-156 ms) and waiting-turn (50-70 ms); two candidate changes (typed row parse, one matcher for call ids) measured no gain and were not kept; the 115 ms live-row figure was the probe relisting transcripts, 12 ms inside one event. Probes deleted. holder-beat not yet timed.
- [2026-12-27 17:25] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, a65f0993364da90a6, no tool. Every hook's times: hook-service --
- [2026-12-27 17:37] (comment) @claude: Handoff (agent a5fc3d6b). holder-beat timing: run run-20261227173120-uixy (cargo test --release -p hook-holder-beat --te (full comment #3 in ## Notes)
### comment #3 [2026-12-27 17:37] @claude
Handoff (agent a5fc3d6b). holder-beat timing: run run-20261227173120-uixy (cargo test --release -p hook-holder-beat --test zz_probe_beat -- --nocapture; output rust/target/zz-beat2.txt; read with builds --result). Temporary files to delete before any commit: rust/crates/hook-holder-beat/tests/zz_probe_beat.rs (holder records copied under rust/target/zz-holders). Then: fix the dominant part, delete probe, test, commit, publish. After it: pre-write timing (KIT-T2335), then session start (KIT-T2323: compaction starts of subagents in road-generator take 1.6-2.9 s all day, 7.2 s once at 17:25:58Z under builds; times.jsonl shows no program starts; sections not timed). Waiting to commit: KIT-T2434 (see its comment).
- [2026-12-27 18:13] (comment) @claude: holder-beat probe (run-20261227173120-uixy, release, under other builds, so indicative only): a passing edit's whole che (full comment #4 in ## Notes)
### comment #4 [2026-12-27 18:13] @claude
holder-beat probe (run-20261227173120-uixy, release, under other builds, so indicative only): a passing edit's whole check 14-70 ms warm (budget 100): claim conflicts 3-12 ms (300-375 ms on the first read of freshly copied holder records, a probe artifact or cold disk, not shown which), build hold 7-22 ms. A refused edit (crate held by a running build) took 333 and 496 ms although claim, overlap and hold lookups cost under 15 ms on the repeat, so the time is in the refusal steps (continues_landed_batch, left_broken_note, message, refused-edit records), not split yet. No fix made. Temporary probe deleted. Next, on a quiet machine: split the refused path, then pre-write (KIT-T2335), then session start (KIT-T2323).
- [2026-12-29 07:13] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session bd9db1e2-13d0-4110-b876-1b6283c30293, main thread, no tool. Every hook's times: hook-service --times 
