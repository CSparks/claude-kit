---
id: KIT-T2386
title: hook handback-directive in excess on UserPromptSubmit (time): at least 5 runs in 5 minutes, and half of all, passed the time budget
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T04:14:54Z
updated: 2026-12-31T18:41:12Z
---

## Description
Review the cause at once: what drives the runs, or what makes them slow, and remove it.

Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget.
Driven by: session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool.
Every hook's times: hook-service --times

handback-directive: 5 runs in the last 5 minutes, 5 over the time budget, 1 over the program budget, 1 programs started. Peak minute 2026-12-26T04:14:00.000Z: 2 runs, most by session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool. Slowest: 573 ms at 2026-12-26T04:14:37.245Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool); 418 ms at 2026-12-26T04:10:19.729Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool); 362 ms at 2026-12-26T04:14:22.119Z (session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool).

kit-bug-shape: hook-excess:time:handback-directive
first seen. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause found and reduced; numbers and what is left are on KIT-T2411 (one commit fixes both). At a prompt the pass over ended workers searched the whole transcript of every agent with an unread run, once for each run: 285 ms, now 59 on road-generator's data. Estimated still over 50 ms in all (about 95); live times to be read after the publish.

Open: 3 of 45 prompts of 2026-12-27 (21:05:27, 21:06:17, 21:11:06Z, all session d1cc84dd in road-generator) started 7 programs each inside this hook and took 1.5 to 5.2 s; one more (19:19:23Z, marblequest) started 1. The others started none. Which programs is not known. Ruled out from the records: agents reconciled as dead (none written that day) and the git call of landed_on_main (no landed run in that project's finished.log). Next step: have the hook service name the programs an over-budget run started. Live since 0ea401fd at 22:18Z.

The hook times name the programs of any event of a second or more, so the next prompt that starts seven will say which; the full text, with the flush hook's two causes, is on KIT-T2411. Agent a5fc3d6b (road-generator session) works on the same seven programs.

2026-12-28: cause of the remaining slow prompts found by a release probe on road-generator and marblequest data: the ended-worker pass searched whole agent transcripts (48 MB and 118 MB among them) again at every prompt for a finished run's name. The answer is now kept while the file keeps its time and size (kit-store questions/handback_seen.rs). Probe, builds running: first pass 266 to 271 ms, later passes 97 to 111 ms, same findings. Still over the 50 ms budget; the rest is spread over many small per-worker reads. Live only after a runtime publish.

Correction to the note above: the source of the remaining time is not measured. The probe's single-worker calls took 8 to 12 ms against 6.4 ms for a call with no workers (output cut at 40 rows), so roughly 2 to 6 ms per ended worker. The live-roster step was not timed against read_reconciled. Commit 4d9e8cb1. Next step: count ticket reads, run-record opens and owns_work calls per event (hook-session-rules successor.rs; ticket_text rereads the file at each call).

2026-12-28, measured on marblequest data by a release probe (30 events in one process, CPU load 62 to 100 percent, a sound build and a music measurement running). Warm hand-back pass before: median 41 ms, min 39, with CPU time about equal to wall time, so its own work and not waiting; plus 3 ms roster read, against a 50 ms budget. After: median 36 ms, min 27.5 (load 62 to 85). Changes: a ticket file is read once an event; whether an agent is in this session is answered from the transcript listing the event already made; a run that had finished before the one asked about is no longer opened for its start time. First event of a new service process: about 200 ms, mostly two ended transcripts (115 MB and 21 MB) searched once. Live times of this session before the change: 58 to 100 ms typical, 742 ms worst, above the probe; the gap is not measured, so whether it is inside the budget live is not proven. Rounds of 22.9 and 28.6 s seen twice in a probe without the per-event memo are unexplained and did not recur in 30 later rounds. KIT-T2510 is this same hook.

Correction: the run-record skip is taken back out. It changed the answer if a run id ever had a start later than its finish line, and that this never happens is not proven. Correction to the timing: the 41 ms before-number came from a build carrying temporary timers, at another load, so read the gain as about 5 ms at most (baseline instrumented), not a clean comparison.

Handoff: per-part timing is published at 1d4e31b0; no live prompt had been recorded with parts when the agent ended, and nothing was sped up in this publish. To go on, after a few real prompts: read C:/Users/Chris Sparks/.claude/claude-kit-hook-service/times.jsonl (or run the published hook-service with --times), the UserPromptSubmit lines that carry "parts". A line with "first":true is the service process's first event, usually a tool call, so the cold prompt is the first parts line after it. handbacks.x lies inside handbacks; any.x (transcript walk, run records, transcript search, ticket lookup, wait for the store database to catch up) lies inside whichever part asked, so do not add them together; rulings is the design-rulings check. Remove the largest part, change no answer, budget unchanged.

First live reading with parts (2026-12-28, service of 1d4e31b0): 2 prompt lines, below the 5 asked for, so nothing was changed. Prompt 1 (first prompt of the new service): handback check 297 ms, of it looking whether the agent already saw its result 222 ms, the transcript search inside that 174 ms. Prompt 2: 69 ms, ticket lookups 31 ms, seen 24 ms. The wait for the database to catch up read 0 to 0.04 ms in all 9 lines with parts, so the earlier suspect has no support; too few prompts to rule it out.

First-event cost: probe on the coordinator's real transcript, release build: reading the writes of the session and its agents 318 ms cold, 1.4 ms warm; transcript digest 133 ms cold (20 MB), 0.2 ms warm. The service now reads these and the hand-back search ahead on a background thread: at its start for sessions seen within the hour (live-sessions.json), else at a session's first event unless that is the prompt (which then reads for itself). Times of each reading in read-ahead.jsonl beside times.jsonl. It fills only caches checked against file time and size and runs no check. Parts landed.unowned and landed.commits added. Seen, not touched: capability-stale-notice took 88 and 216 ms on the two first prompts.

Second round (22a4c853). First prompt after the 14b31646 publish (23:35:27 UTC, recorded late: the service holds time lines up to a minute): hand-back 53 ms (was 297, 271, 252), landed notice 15 (447, 352, 411), stale-capability 66 (88, 216, 195), whole event 93 (450, 357, 415); read-ahead 449 ms. Landed notice 2290 ms: the branch walk was not the cause. Warm, rev-list over all branches takes about 90 ms (HEAD only 48); when the store is cold, merge-base takes 1.2 s too (42 packs, an alternate with 15, about 6000 loose objects, no commit-graph). Both slow live readings (1152 and 2290 ms) were the first ask after a fetch moved origin/main. So the question is unchanged and the service now asks it when refs move (5 s look, live sessions' repos) and at start. Hand-back tickets: already database lookups, one query per id; now one query for all (probe on this repo, 23 ids: 4.7 to 17 ms apart, 0.4 ms together). The rest of that part is file reads; parts handbacks.owned and handbacks.closed now time them. After-lines for this change: none read yet. Tests: hook-session-rules primed 3, port 15; hook-handback-directive parity 4, read_ahead 2; hook-landed-notice parity 5, read_ahead 2, unowned_at_prompt 1; hook-service read_ahead 2, whole_events 4.

Third round, live (service of 22a4c853, 23:55:46 UTC): one prompt line, the first after that publish, none after a fetch and no later normal prompt, so the normal case is NOT shown and the ticket stays open. Before and after, ms. Normal prompts before the read-ahead (1d4e31b0): hand-back 69, 225, 98, 71; landed notice 22, 2290, 19, 21. First prompts before: hand-back 297, 271, 252; landed 447, 352, 411; whole event 450, 357, 415. First prompt after 14b31646: hand-back 53, landed 15, whole 93. The 23:55:46 line: hand-back 57 (budget 50), landed 23, whole 210. Largest part left in the hand-back check: looking whether the agent already saw its result, 24 of 57 (ticket lookups now 10, roster 5). Largest in the whole event: stale-capability notice 183 (1 to 2 ms on later prompts). Read-ahead at that restart took 9.2 s in the background with builds running (449 ms the time before); it now includes the cold git question.

Prompt lines since (2026-12-29): 23:55:46 hand-back 57, landed 23, whole 210, stale-capability 183; 00:01:54 hand-back 55, landed 25, whole 156, stale-capability 127. The second came 90 s after a fetch moved rapid-game's origin/main (00:00:24): landed notice 25 ms, where the two earlier first asks after a fetch took 1152 and 2290 (a read-ahead at service start had also run in between, so the 5 s look is not shown on its own). Both lines were the first prompt after a publish. Hand-back check 5 to 7 ms over its 50 ms budget (seen 21 to 24, tickets 9 to 10): left as is and not set to review.

Stale-table notice: the start-up read-ahead now reads the capability table and lineup as the check does (2631caf0), same answer and no program started on the prompt (hook-riders read_ahead test, 1 passed; hook-service read_ahead 2 and whole_events 4 passed). Live timing on a first prompt after a publish not yet measured.

Normal prompts (first after each service start left out), copy 40c65e4f, 2026-12-29 UTC, hand-back ms: 00:07:06 48.26, 00:10:29 61.96, 00:23:05 104.37, 00:23:46 79.6, 00:26:47 50.36 (median 62; one of five under 50; CPU load is not recorded in those lines). Last round (5622c8bc, published): session folders listed on 8 threads and run records parsed only when their file changed, same answers (kit-store 4, handback-directive parity 4 and read_ahead 2 passed). Warm reading on the marblequest project, median of 21: before 36.0 to 36.5 ms (CPU 66 to 80 percent), after 26.3 ms (CPU 16) and 31.0 ms (CPU 57 to 74, other builds running); loaded numbers, not a benchmark. Not yet measured on live prompts, so left open; budget unchanged.

First live normal prompts (2026-12-29 UTC): on 3e343235 before the last round, 00:38:29 hand-back 59.68 ms. On 5622c8bc with the last round (service started 00:40:30), 00:46:00 hand-back 70.45 ms (any.walk 8.38, any.records 4.76; CPU not recorded, tests of this session were running about then). One prompt says nothing yet. Left as it stands by the coordinator.

a928e9a2: design-rulings-notice shared a cause with dispatch-guard (the decision list and its word stems rebuilt on every event); both now keep them while the database holds the same files (hook-dispatch-rules store_docs::decisions). Live times of the notice after the publish: not measured yet.

Live on a928e9a2, 2026-12-29 01:39Z to about 01:47Z (CPU 44-60): design-rulings-notice 286 runs, median 0, p90 0.01 ms, max 3.3 ms, 0 over. All were runs with no new message to judge or a short one; no design message has arrived yet, so the fixed path is not confirmed live. Stays open.

2026-12-29 02:00-02:45Z, session bd9db1e2, about 12 agents: handback-directive, agent-roster and successor-gate. No single large shared cause: the transcript listing they share is already kept between events. Three costs removed: (1) each parsed the 165-row agent list 2-3 times (3 ms each; 0.4 ms when kept); (2) handback and successor compiled a new pattern for every ticket and ended agent asked about a Handoff (1000 asks 399 ms, now under 1; live pass handbacks.closed 5 to 2.8 ms); (3) agent end with a background shell asked all 939 temp project folders one by one (28 ms live, now 3.6 after the first; the test with 5000 folders went from 142-150 ms to inside 50). Live probe loads 18-52 percent, not a benchmark. Not confirmed on live prompts; handback and successor were 65-66 ms median against 50 before and the gain read for them is only about 5-12 ms, so they may still run over. Stays open. Also on a928e9a2/16994307: design-rulings-notice 592 runs, 2 over (105 and 119 ms, both while judging a message, rulings part 93-111 ms).

2026-12-29: ba82c1c9 searches only the appended lines of a transcript, which was the slow tail (handbacks.seen p90 444 ms). Covered by design, not yet measured on a published runtime.

2026-12-30 02:46: reported again from the marblequest session, while three Rust builds, a game measurement and another session's audio tests used all 16 cores. A time taken under that load is not a result: time it again on a quiet machine before changing anything. The two Rust port agents (KIT-T2574) are in the hook service now.

Measured 2026-12-31 from the service times, machine loaded: over budget in 66 of 285 runs on the last day (203 of 244 the day before). Slow roster parts start no program and write no verdict; they come with an agent in flight for over 30 minutes. Cause of the largest avoidable part: any.walk indexed every transcript of the machine again at each event although the folder listings were cached. Fixed in 95eb9f21: each session folder keeps its index until its names change (kit-store/src/agent_files.rs), and the roster reconcile reads the model table only when it writes a verdict. Debug build under load, same data: walk 24 to 32 ms before, 3.6 ms after. The first walk of a service process still costs about 27 ms. Not explained: about 10 to 20 ms of the slow live roster parts, which the probe did not reproduce; handbacks (reads, seen, run records) is unchanged. The live effect is not measured: not published. Tests: agent_files, subagent_transcript, agent_context 5 passed; hook-handback-directive parity 4, read_ahead 3.

## The programs are named, and the cause is removed

Live record of 2026-12-28 00:51:13Z, the first slow prompt with names (runtime 9b80a318): five of its seven programs were `git rev-parse --show-superproject-working-tree`, 117 to 495 ms each, one after another; the other two were the landed-commit questions of another check. The successor check's stop at 00:51:26Z started the same git over and over.

**Cause.** The hand-back check shows each ended worker's model, for which it reads the worker's agent definition. The definition may lie in a project above, so git was asked which project is above, anew for each kind of agent. A session in a game's framework submodule therefore paid one git per kind; elsewhere no program started, which is why it looked random.

**Fix.** The projects above are found once an event, from the index file of the repo above, with no program. Git is asked only where the index cannot be read as a file.

Test: kit-store --test definition_once the_projects_above_a_submodule_are_found_without_a_program.

**Still open.** The prompt hook stays over its 50 ms budget on the loaded machine (65 to 140 ms without those programs, 549 and 1025 ms seen since 00:48Z). In both slow prompts named so far the longest check was landed-notice, 2.7 and 3.3 s, with about 0.2 and 0.4 s of programs: its time is not explained.

## History
- [2026-12-26 04:14] (created) bug — hook handback-directive in excess on UserPromptSubmit (time): at least 5 runs in 5 minutes, and half of all, passed the time budget
- [2026-12-26 05:01] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session 1fee8f10-e98c-40d8-91ee-19fe09db942f, main thread, no tool. Every hook's times: hook-service --times 
- [2026-12-26 19:36] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, main thread, no tool. Every hook's times: hook-service --times
- [2026-12-26 20:11] (landed) b6d5db61 The handback and roster hooks stop redoing work on every run (implements KIT-T2386, KIT-T2411)
- [2026-12-26 20:13] (comment) @claude: b6d5db61: the handback pass is grouped by agent and asks liveness lazily. Release probe on road-generator: reconcile 247 (full comment #1 in ## Notes)
### comment #1 [2026-12-26 20:13] @claude
b6d5db61: the handback pass is grouped by agent and asks liveness lazily. Release probe on road-generator: reconcile 247 ms to 11-14 ms; live roster 26-33 ms plus two roster reads about 5 ms each remain, so the whole hook is near the 50 ms budget, not proven under it. No live run since publish yet.
- [2026-12-26 20:56] (comment) @claude: Live after publish (20:13Z to about 20:57Z, builds running): 4 runs, all over 50 ms, median 84-98 ms (120 before). Still open.
- [2026-12-27 06:46] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session 96ca10c2-e760-4ffb-8224-e8adf3c87764, main thread, no tool. Every hook's times: hook-service --times
- [2026-12-27 22:13] (landed) 0ea401fd An ended agent's claims and unread runs are found without opening every claim file and transcript (implements KIT-T2411,
- [2026-12-27 22:21] (landed) b46e9c88 Tickets: slow-hook numbers, the first merged build on the live queue, and the claims-release misfire (implements KIT-T24
- [2026-12-27 22:30] (landed) ae1bd92c Tickets: what is still unexplained in the slow prompt hook (implements KIT-T2386, KIT-T2411)
- [2026-12-27 22:31] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, main thread, no tool. Every hook's times: hook-service --times
- [2026-12-27 22:35] (landed) b69a87de Each case of the unread-run test has its own folder, so two cannot remove each other's file (implements KIT-T2386)
- [2026-12-27 23:43] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session 96ca10c2-e760-4ffb-8224-e8adf3c87764, main thread, no tool. Every hook's times: hook-service --times
- [2026-12-28 00:45] (landed) 9b80a318 A stop reads only new commits and new inbox notes, and a slow event names the programs it started (implements KIT-T2411,
- [2026-12-28 00:57] (landed) 4123e613 A prompt in a framework submodule starts no git for each kind of agent it lists (implements KIT-T2386)
- [2026-12-28 01:35] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session 96ca10c2-e760-4ffb-8224-e8adf3c87764, main thread, no tool. Every hook's times: hook-service --times
- [2026-12-28 01:58] (landed) 4d9e8cb1 A prompt no longer searches an ended agent's whole transcript again (implements KIT-T2386)
- [2026-12-28 02:47] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session c033c011-5731-4205-bdf9-78cd2b6cb56f, main thread, no tool. Every hook's times: hook-service --times 
- [2026-12-28 17:48] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session bd9db1e2-13d0-4110-b876-1b6283c30293, main thread, no tool. Every hook's times: hook-service --times
- [2026-12-28 17:50] (landed) aba242e5 The prompt hook no longer builds a live-worker list it throws away (implements KIT-T2510, KIT-T2386)
- [2026-12-28 21:51] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session bd9db1e2-13d0-4110-b876-1b6283c30293, main thread, no tool. Every hook's times: hook-service --times
- [2026-12-28 22:26] (landed) b20a9eca The hand-back hook stops rereading tickets, run records and project folders (implements KIT-T2386, KIT-T2510)
- [2026-12-28 22:28] (landed) 1d7926f8 Store: landing lines of the slow hand-back hook and the rulings check (implements KIT-T2386, KIT-T2503)
- [2026-12-28 22:34] (landed) f6ac0cb9 The hand-back hook reads run records as before (implements KIT-T2386)
- [2026-12-28 22:36] (landed) cfb066f8 Store: landing lines of the hand-back hook and rulings check (implements KIT-T2386, KIT-T2503, KIT-T2510)
- [2026-12-28 23:02] (landed) e70df8e3 The hook times tell which part of the hand-back check took how long (implements KIT-T2386, KIT-T2510)
- [2026-12-28 23:04] (landed) d1c57a4c Note where the hand-back timing stands and how to read it (implements KIT-T2386)
- [2026-12-28 23:09] (landed) edde1317 First live part timings of the hand-back check; file the routed-store fault (implements KIT-T2386, KIT-T2523)
- [2026-12-28 23:33] (landed) 14b31646 The hook service reads a live session's transcripts ahead of its next prompt (implements KIT-T2386, KIT-T2510)
- [2026-12-28 23:50] (landed) 22a4c853 Have the landed-work git answer ready before the prompt, and ask for the hand-back tickets in one query (implements KIT-
- [2026-12-28 23:55] (landed) cb635c53 Note the second prompt-time round on its ticket (implements KIT-T2386)
- [2026-12-29 00:01] (landed) 96c55069 Store: live prompt times, the board rebuild cost and a non-converging supersede report (implements KIT-T2386, KIT-T2510,
- [2026-12-29 00:06] (landed) 36a0f5c3 Store: the supersede report's cause, the latest prompt times and a publish race (implements KIT-T2524, KIT-T2386, KIT-T2
- [2026-12-29 00:18] (landed) 2631caf0 Hand over to the next kit copy by its own folder, and read the capability table ahead (implements KIT-T2526, KIT-T2386)
- [2026-12-29 00:39] (landed) 5622c8bc List the session folders side by side and parse a run record only when it changed (implements KIT-T2386, KIT-T2510)
- [2026-12-29 00:40] (landed) 112ab9f3 Record the normal-prompt hand-back times and the last round (implements KIT-T2386, KIT-T2510, KIT-T2525)
- [2026-12-29 00:48] (landed) d78d4ed8 Record the first live prompt times and the capability read fix (implements KIT-T2527, KIT-T2386, KIT-T2510)
- [2026-12-29 00:52] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session bd9db1e2-13d0-4110-b876-1b6283c30293, main thread, no tool. Every hook's times: hook-service --times
- [2026-12-29 01:38] (landed) a928e9a2 Keep the decision list between events so agent starts stop re-reading it (implements KIT-T2333, KIT-T2386)
- [2026-12-29 01:56] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session bd9db1e2-13d0-4110-b876-1b6283c30293, main thread, no tool. Every hook's times: hook-service --times
- [2026-12-29 02:41] (landed) 49e7ddec The roster checks stop redoing three costs on every run (implements KIT-T2386, KIT-T2411)
- [2026-12-29 05:18] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session bd9db1e2-13d0-4110-b876-1b6283c30293, main thread, no tool. Every hook's times: hook-service --times 
- [2026-12-30 08:46] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session d8e82047-c590-46e1-aa04-62e18daf138f, main thread, no tool. Every hook's times: hook-service --times
- [2026-12-31 18:40] (landed) 95eb9f21 The prompt hook finds an agent's transcript without indexing every transcript anew (implements KIT-T2386)
- [2026-12-31 18:41] (status) todo → review
