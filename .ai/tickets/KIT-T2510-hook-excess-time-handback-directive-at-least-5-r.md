---
id: KIT-T2510
title: HOOK EXCESS (time): handback-directive: at least 5 runs in 5 minutes, and half of all, passed the time budget.
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: [KIT-T2386]
files: []
supersedes:
superseded_by:
created: 2026-12-28T17:38:38Z
updated: 2026-12-28T17:38:38Z
---

## Description
HOOK EXCESS (time): handback-directive: at least 5 runs in 5 minutes, and half of all, passed the time budget. Nothing could be filed automatically. Seen in a marblequest session 2026-12-28 on a PreToolUse Bash call. Root cause not yet known.

kit-bug-shape: cap:bug:hook-excess-time-handback-directive-at-least-5-r:a181ffba
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Same cause as KIT-T2386 (the part it left open). The hook built the live-worker list and threw it away (live_roster_rows, then a second roster read); it now only reconciles and re-reads the roster when a verdict was written. Release probe on marblequest and road-generator data: old steps 45-53 ms warm, new 41-49 ms in one quiet run; the whole hook after the change measured 44-49 and 46-66 ms, then 51-69 ms in a later run, so it is NOT inside the 50 ms budget. The rest lies in shared crates, not edited: reconcile_handbacks (hook-session-rules/src/handback.rs:378) about 30 ms, inside it the ticket Notes reads (work_items, :295-302; 54 marblequest tickets read once = 12.9 ms) and the index of every agent transcript built again each event (kit-store/src/subagent_transcript.rs:129 all_transcripts, about 6 ms). The first pass of a process takes 150-470 ms. Filing failure: KIT-T2511. Live only after a runtime publish; not verified live.

Correction to the later probe run in the note above: warm whole-hook times were 54-90 ms on marblequest and 51-71 ms on road-generator, not 51-69. CPU was not logged for the first three timed runs. Landed in aba242e5. Linked to KIT-T2386.

Item 3 not taken: the CPU read 41-100 percent during this session, with no build running at the 97-100 readings, so the shared-crate time could not be proven on a quiet machine. Known: reconcile_handbacks 26-34 ms warm, about 6 ms for the transcript index built at every event, ticket Notes reads a likely large part (estimate).

Before and after live numbers for this hook are in the latest note on KIT-T2386. Latest line: 57 ms against the 50 ms budget, one first-after-publish prompt, no normal prompt yet, so not set to review. Largest part left: handbacks.seen, 24 ms.

Lines since: hand-back 57 and 55 ms against 50 (both first prompts after a publish). Left open; numbers on KIT-T2386.

Normal prompts (first after each service start left out), copy 40c65e4f, 2026-12-29 UTC, hand-back ms: 00:07:06 48.26, 00:10:29 61.96, 00:23:05 104.37, 00:23:46 79.6, 00:26:47 50.36 (median 62; one of five under 50; CPU load is not recorded in those lines). Last round (5622c8bc, published): session folders listed on 8 threads and run records parsed only when their file changed, same answers (kit-store 4, handback-directive parity 4 and read_ahead 2 passed). Warm reading on the marblequest project, median of 21: before 36.0 to 36.5 ms (CPU 66 to 80 percent), after 26.3 ms (CPU 16) and 31.0 ms (CPU 57 to 74, other builds running); loaded numbers, not a benchmark. Not yet measured on live prompts, so left open; budget unchanged.

First live normal prompts (2026-12-29 UTC): on 3e343235 before the last round, 00:38:29 hand-back 59.68 ms. On 5622c8bc with the last round (service started 00:40:30), 00:46:00 hand-back 70.45 ms (any.walk 8.38, any.records 4.76; CPU not recorded, tests of this session were running about then). One prompt says nothing yet. Left as it stands by the coordinator.

Live on runtime f55eaa56 (2026-12-29 03:32-04:43Z, builds running): 17 prompt runs, p50 51 ms, p90 67, max 147, 10 over 50; own part handbacks 33-52 ms in eight of nine slow rows (122 once), its largest steps seen (to 78) and tickets (to 29), beside roster 6-25 and about 8 of walk. Unchanged since. Not started: keep each ended worker's verdict by transcript size and time between service restarts.

2026-12-29: the answer-later service built for the agent-roster stop (KIT-T2411) does not apply here: what this hook works out on a prompt is that prompt's own answer, so nothing can be moved behind it. Still open: keeping each ended worker's verdict by its transcript's size and time. Not built.

2026-12-29: built. Times on the running version (77 prompts since 06:08Z): the hook p50 39 ms, p90 371; the slow tail is one step, asking whether a worker saw its run's result (handbacks.seen, p90 444 ms, 25 prompts), which searched a working agent's whole transcript again each time the file had grown. It now searches only the lines added since its last search, after checking the 64 bytes before that point are unchanged. The first search after a service start still reads the whole file. Tests: kit-store handback_seen 3, hook-handback-directive parity 4. Not published, so the gain is not measured.

## History
- [2026-12-28 17:38] (created) bug — HOOK EXCESS (time): handback-directive: at least 5 runs in 5 minutes, and half of all, passed the time budget.
- [2026-12-28 17:50] (landed) aba242e5 The prompt hook no longer builds a live-worker list it throws away (implements KIT-T2510, KIT-T2386)
- [2026-12-28 17:54] (landed) 68cdfd67 Store: corrected timing on the slow prompt hook (implements KIT-T2510)
- [2026-12-28 22:26] (landed) b20a9eca The hand-back hook stops rereading tickets, run records and project folders (implements KIT-T2386, KIT-T2510)
- [2026-12-28 22:36] (landed) cfb066f8 Store: landing lines of the hand-back hook and rulings check (implements KIT-T2386, KIT-T2503, KIT-T2510)
- [2026-12-28 23:02] (landed) e70df8e3 The hook times tell which part of the hand-back check took how long (implements KIT-T2386, KIT-T2510)
- [2026-12-28 23:33] (landed) 14b31646 The hook service reads a live session's transcripts ahead of its next prompt (implements KIT-T2386, KIT-T2510)
- [2026-12-29 00:01] (landed) 96c55069 Store: live prompt times, the board rebuild cost and a non-converging supersede report (implements KIT-T2386, KIT-T2510,
- [2026-12-29 00:06] (landed) 36a0f5c3 Store: the supersede report's cause, the latest prompt times and a publish race (implements KIT-T2524, KIT-T2386, KIT-T2
- [2026-12-29 00:39] (landed) 5622c8bc List the session folders side by side and parse a run record only when it changed (implements KIT-T2386, KIT-T2510)
- [2026-12-29 00:40] (landed) 112ab9f3 Record the normal-prompt hand-back times and the last round (implements KIT-T2386, KIT-T2510, KIT-T2525)
- [2026-12-29 00:48] (landed) d78d4ed8 Record the first live prompt times and the capability read fix (implements KIT-T2527, KIT-T2386, KIT-T2510)
- [2026-12-29 07:17] (landed) ba82c1c9 A prompt searches only the new lines of a working agent's transcript, not the whole file again (implements KIT-T2510)
