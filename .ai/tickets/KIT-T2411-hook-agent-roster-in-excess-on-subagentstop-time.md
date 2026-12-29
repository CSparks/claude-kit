---
id: KIT-T2411
title: hook agent-roster in excess on SubagentStop (time): at least 5 runs in 5 minutes, and half of all, passed the time budget
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T19:47:35Z
updated: 2026-12-26T19:47:35Z
---

## Description
Review the cause at once: what drives the runs, or what makes them slow, and remove it.

Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget.
Driven by: session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, ac434a1204fb7bc93, no tool.
Every hook's times: hook-service --times

agent-roster: 5 runs in the last 5 minutes, 5 over the time budget, 1 over the program budget, 1 programs started. Peak minute 2026-12-26T19:47:00.000Z: 2 runs, most by session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, af3e4cf5ccb84d843, no tool. Slowest: 267 ms at 2026-12-26T19:47:02.268Z (session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, af3e4cf5ccb84d843, no tool); 234 ms at 2026-12-26T19:46:16.023Z (session 01a2b11f-2d2a-71c3-bf55-0ad199e7fa39, 01a2b3cb-ef40-75b3-82d6-8e6fbd2486d8, no tool); 174 ms at 2026-12-26T19:43:44.354Z (session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, a309a3a8d4ff24646, no tool).

kit-bug-shape: hook-excess:time:agent-roster
first seen. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Agent stop, measured step by step in a release build (7 compilers running, so upper bounds). On an 8 MB agent transcript a stop cost about 160 ms, on a 35 MB one about 380 ms: the transcript was read four times and parsed whole twice (outcome, waste measure), the folded-line key of the waste measure was worked out twice per line, every content block was cloned, and the hook asked for the live agents only to have the dead ones closed.
Now: one read and one parse per event, shared by the outcome, the waste measure, the waiting check, the shell list and the blocks check (kit-store transcript/whole.rs); the duplicate copy of each tool result is skipped while parsing; the key is kept per run of lines; the stop closes dead rows without working out who is alive. Same transcripts: 77 ms and 136 ms.
Reduced, not removed: the time grows with the transcript, and one of several megabytes stays over the 50 ms budget. Reading 35 MB alone is about 36 ms. The next step would be an outcome kept up to date while the agent runs instead of a read at its end.
Tests: hook-agent-roster roster (new case: a stop records the cost and closes a dead agent, leaves a busy one), kit-store transcript::whole, dispatch, questions, kit-broker slots::tests_pure, hook-session-rules blocks_hit, hook-riders port.
### comment #5 [2026-12-27 21:06] @claude
Recent times (times.jsonl since 19:30Z, under load): agent-roster over 100 ms in all 32 passing stops, typically 150-250 ms, up to 990 ms; flush over 100 ms in 13 of 37, typically 120-200 ms. Not re-profiled today; the standing profile is on KIT-T2374 (agent-roster read the transcript several times; b2652261 has since made a stop read it once, and it is still over).

Causes of the slow runs of agent-roster (this ticket: KIT-T2411) and handback-directive (KIT-T2386), measured 2026-12-27 in a release build on road-generator's own data, with builds running. The coordinator's message named KIT-T2355 and KIT-T2333; those are holder-beat and dispatch-guard.

**It is not only load.** On 27 December agent-roster was over its budget on every agent stop and its fastest late runs took about 165 ms; handback-directive's fastest took about 86 to 105 ms, with no program started. In the same hours query-gate stayed at 1.0 to 1.5 ms and pre-write at about 17 ms. Load explains the tail of several seconds, not the floor.

| Step | Before | Now |
|---|---|---|
| agent stop: release the agent's claims (all 680 claim and hold files opened, 651 over a day old) | 138 ms | 28 ms |
| prompt: ended workers with unread runs (each one's whole transcript searched for every run) | 285 ms | 59 ms |
| both: live agents (folders of every session on the machine listed) | 37 ms | 24 to 26 ms |
| both, two to four times: the agent list (1.9 MB read for its last 400 lines) | 8 ms | 5 ms |

Same number of findings before and after. No check dropped, no budget raised.

**Still over the 50 ms budget, by estimate from these steps:** a stop at about 65 ms for a small transcript, a prompt at about 95 ms. What is left: an agent's stop parses its whole transcript (7 ms at 1.6 MB, 38 at 9 MB, 92 at 21 MB); the live agent step; each ended worker's ticket and handoff text. Not measured live yet.

The other kit writer's a98f6842 (each agent definition read once an event) removes a further repeated read; it is in the "before" column of the last three rows already.

Live since runtime 0ea401fd, 2026-12-27 22:18Z.

agent-roster on SubagentStop: before, live median 67 ms, 20 of 34 over. Removed the one-by-one search of 939 temp project folders (28 ms, now 3.6 after the first look) and a repeat parse of the agent list; numbers on KIT-T2386. Not yet read live. Stays open.

Alert of about 21:15 local (03:13Z): those stops ran on runtime ec27c463, which includes 49e7ddec, so the earlier fix did not cover it. Live stops 03:08-03:19Z: 28 to 186 ms, 6 of 10 over 50. Cost by step, release build, 48 MB transcript: read 20 ms, parse 25, release of the agent's holds 18 to 35 (83 hold folders, 282 claim folders listed), shell list 18, open-turn check 10, live roster 9 to 13. Now: a transcript over 4 MB is parsed by several threads (25 to 11 ms) and the hold release runs beside the transcript work. Expected on a 48 MB transcript: about 75 ms idle, still over 50; only keeping the outcome up to date incrementally, not reading the whole file at each stop, gets under it. Not read live after publish. Tests: hook-agent-roster roster (10 passed), kit-store transcript::whole.

Corrections to the note above: from 03:08:56Z to 03:18:16Z it is 8 stops, 6 over 50 ms (not 6 of 10). The runtime of each stop is inferred from the publish time (the times rows name none). Every step time was taken with builds running, so each is an upper bound. The conclusion is too strong: the steps that do not read the transcript (hold release 15 to 35 ms, shell list 9 to 18, live roster 8 to 13) sum to 32 to 66 ms by themselves. So today's change reduces stops with a large transcript; the floor of a small one is unchanged, and getting under 50 needs both that floor and the transcript read cut.

LIVE on runtime f55eaa56 (times.jsonl 2026-12-29 03:32-04:43Z, service root read from service.json, builds running): agent-roster on SubagentStop 21 runs, p50 50 ms, p90 201, max 661, 12 over 50. handback-directive on a prompt 17 runs, p50 51, p90 67, max 147, 10 over 50; its own part "handbacks" was 33-52 ms in eight of the nine slow rows shown (122 once), beside "roster" 6-25 and about 8 of walk. The alert was therefore on the new runtime; the earlier change did not end it.
CHANGE: a stop now reads the agent list beside the hold release and the transcript work (8-13 ms saved by last time's step figures, not re-measured), and each step of a stop is timed into the event's parts (stop.release, stop.agents, stop.transcript, stop.shells, stop.row, stop.waste, stop.outcome), so the next live reading names what is left without a probe. Test: hook-agent-roster roster 10 passed, 1 ignored.
NOT DONE: the budget is not met and this change will not meet it. handback-directive is unchanged. What is left is real work on files (release of holds, shell list, open-turn check, transcript read) and each step is already near a tenth of the budget. Two ways under it, neither started: (a) do a stop's bookkeeping after the hook has answered, since nothing agent-roster writes at SubagentStop reaches an agent; it needs a place in the service for deferred work that a one-shot run waits for and whose faults are still filed; (b) keep each agent's outcome and shell list up to date while it runs instead of reading them at the end. For handback-directive, (c) keep the verdict of each ended worker by its transcript's size and time between service restarts.

LIVE parts on ae2bf590 (two stops, builds running): 04:49:58 took 95.5 ms: release of holds 44, waste measure 38, transcript 19, shell list 9, row 3, agent list 2.5. 04:52:15 took 21.6 ms (release 17). So the two costs left are the hold release and, on a long transcript, the waste measure.
CHANGE after that reading: the release now runs beside the whole stop, and the waste measure beside the shell list and row. By those parts the slow stop would take about 60 ms instead of 95 and a small one about 17 instead of 22 (estimated, not yet read live). A long transcript stays over 50.

NOT done. Live figures, 2026-12-29 04:59:30-05:39Z, taken with several builds running, so not a clean measurement: agent-roster SubagentStop n20 p50 122 ms, p90 304, max 1197, 13 over 50 (parts run beside each other; the largest are stop.waste, stop.shells, stop.transcript). TaskStop path p50 28, p90 37. handback-directive n25 p50 57, p90 84, max 311, 17 over 50 (part "handbacks" 39-92 ms, the largest inside it handbacks.seen 13-51). Left: cut those parts and read again on a quiet machine.

Way (a) built (2026-12-29): the agent-roster run of SubagentStop is done after the service has answered. The stale-list point is settled by a barrier: the session's next event waits (at most 10 s) until it ends, and carries anything it said. Checks that can refuse the stop still run before the answer. A program that answers one event with no service runs everything before it answers. Tests: hook-core parts and run, hook-service later, read_after_cd, failures. The time budget still counts the deferred run, so the excess alert may go on: whether time nobody waits on counts is not decided. Not read live.

Handoff, 2026-12-29: committed and pushed but NOT published (a MarbleQuest build was running): the changes of KIT-T2532, KIT-T2535, KIT-T2536, KIT-T2411 and KIT-T2528. To put them live, with no MarbleQuest build running: in D:/dev/claude-kit, `npm run publish:runtime` (release build, through the cargo shims), then check the line that the new hook service answers. After it, read the agent-stop and prompt times once.

2026-12-29: now tested end to end (hook-service tests/stop_after: the next event of the session finds the stopped agent closed; with no service it is done before the answer). Reading the live times: the barrier holds the NEXT event of the whole session, which with several agents is usually another agent's tool call, not a prompt; that wait is timed as the part any.after-wait, and anything the bookkeeping said lands on that call. So a faster stop row can come with slower tool calls: read both.

Handoff addition: the publish also carries KIT-T2539.

## Correction to the flush note above: what is sure and what is not

- Sure: after a push or fetch the commit question starts no git (test). After commits on top of the last known one it starts one git for those alone.
- Not proven: that this ends the slow stops. The timing asked the whole question first, so the small one ran on a warm disk cache, and builds were running. Warm, the whole question (119 to 315 ms) costs about what one new commit costs (113 to 264 ms).
- An amend, a merge or a reset costs two gits, one more than before.
- The gain from judging an inbox note once is not measured. The 31 to 41 ms is another agent's release measurement of the old code.
- The named programs can be fewer than the counted ones: a program that did not start and the store sync's own programs are counted and not named.

## Slow hooks, second pass: the flush hook, and which programs a slow event starts

**Flush at a stop.** Two causes removed; no budget raised, no check dropped.

1. After every commit, push or fetch the hook had git list the last 50 commits with their files again. It shares that answer with the landing alert, so both waited: 15.5 s, 8.4 s and more in one event, 1.4 to 8 s on a cold repo. Now: HEAD where it stood, so after a push or fetch, starts no git for it; new commits on top of the last known one are asked for alone (one git, about 110 to 260 ms on the loaded machine against 0.9 to 1.5 s for the whole question cold); an amend, a merge or a reset is read whole as before.
2. Every stop read the text of every inbox note from the database to find rulings that wait for promotion, 31 to 41 ms by an earlier release measurement on a budget of 50. A note is now judged once for each time and size of its file. One that changed, is new or cannot be read is read as before.

Tests: hook-reply-rules --test git (the pieced list is compared with git's own after a push, two commits, an amend, a branch behind, a merge and a reset), kit-store inbox_rulings.

**Which programs.** The hook times counted programs and never named them, so the prompts of 1.5 to 5.2 s with seven programs cannot be explained from the record. From this runtime on, an event of a second or more writes the programs it started, each with its milliseconds and its first six words, into its line of times.jsonl ("programs"). The successor check started seven programs in the same minute as those prompts, so the cause lies in what the two share: the hand-back check or the live roster. The landed-commit check is ruled out (that project's run record holds no landed run).

## History
- [2026-12-26 19:47] (created) bug — hook agent-roster in excess on SubagentStop (time): at least 5 runs in 5 minutes, and half of all, passed the time budget
- [2026-12-26 20:11] (landed) b6d5db61 The handback and roster hooks stop redoing work on every run (implements KIT-T2386, KIT-T2411)
- [2026-12-26 20:13] (comment) @claude: REDUCED, NOT REMOVED. b6d5db61: at a stop, shell reports are read only from lines that can hold one (waiting check 65 ms (full comment #1 in ## Notes)
### comment #1 [2026-12-26 20:13] @claude
REDUCED, NOT REMOVED. b6d5db61: at a stop, shell reports are read only from lines that can hold one (waiting check 65 ms to 2 ms, orphan shells 70 ms to 1 ms on a 5.8 MB transcript). Still on a 1.2 MB transcript: live roster 27 ms, context-waste measure 21 ms, outcome parse about 5 ms, plus roster read and append; on 5.8 MB the waste measure alone is 74-94 ms. Next: parse the transcript once per event for outcome and waste. No live run since publish yet.
- [2026-12-26 20:56] (comment) @claude: Live after publish (20:13Z to about 20:57Z, builds running): 9 runs, all over, median 223 ms (129 before). No live gain shown; still open.
- [2026-12-27 07:08] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session 96ca10c2-e760-4ffb-8224-e8adf3c87764, a843a36f9802dbd6d, no tool. Every hook's times: hook-service --
- [2026-12-27 07:11] (comment) @claude: @claude: Handoff (the coordinator named this KIT-T2386; that ticket is the handback hook, this one the roster). Live sin (full comment #3 in ## Notes)
### comment #3 [2026-12-27 07:11] @claude
@claude: Handoff (the coordinator named this KIT-T2386; that ticket is the handback hook, this one the roster). Live since 27 Dec 00:00: SubagentStop 36 runs, median 407 ms, p90 2.5 s, max 10 s; all over 50 ms. Seen: a stop reads the agent's transcript in up to five places (outcome, waiting check, orphan shells, waste measure, breakdown line); transcripts today reach 43-95 MB and .ai/agents.jsonl 1.9 MB. No cause proven. A release probe timing each step is run-20261227070811-nfm0 (output target/t2411p.txt), still running after 181 s. Next: read it, fix the dominant step, delete rust/crates/hook-agent-roster/tests/zz_probe_roster.rs (untracked, temporary).
- [2026-12-27 07:27] (comment) @claude: @claude: the timing run ended with a compile error in the probe (Clock import), so nothing is measured. The import is fi (full comment #4 in ## Notes)
### comment #4 [2026-12-27 07:27] @claude
@claude: the timing run ended with a compile error in the probe (Clock import), so nothing is measured. The import is fixed, not compiled. Waiting for builds to be free: then run cargo test --release -p hook-agent-roster --test zz_probe_roster -- --nocapture, fix the dominant step, delete the probe. Live since 27 Dec 00:00: SubagentStop 48 runs p50 452 ms, max 10 s; flush Stop 44 runs p50 122 ms, p90 1.3 s, max 9.4 s.
- [2026-12-27 17:11] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session 96ca10c2-e760-4ffb-8224-e8adf3c87764, a5b80b804539974d0, no tool. Every hook's times: hook-service --
- [2026-12-27 18:46] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, a1b1bebb5fb546661, no tool. Every hook's times: hook-service --
- [2026-12-27 21:01] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, a9abac1a57ce08927, no tool. Every hook's times: hook-service --
- [2026-12-27 21:06] (comment) @claude: Recent times (times.jsonl since 19:30Z, under load): agent-roster over 100 ms in all 32 passing stops, typically 150-250 (full comment #5 in ## Notes)
- [2026-12-27 22:13] (landed) 0ea401fd An ended agent's claims and unread runs are found without opening every claim file and transcript (implements KIT-T2411,
- [2026-12-27 22:21] (landed) b46e9c88 Tickets: slow-hook numbers, the first merged build on the live queue, and the claims-release misfire (implements KIT-T24
- [2026-12-27 22:30] (landed) ae1bd92c Tickets: what is still unexplained in the slow prompt hook (implements KIT-T2386, KIT-T2411)
- [2026-12-27 22:56] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, adac99847d2f5ed96, no tool. Every hook's times: hook-service --
- [2026-12-27 23:36] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, ae0951c4dd3b7e805, no tool. Every hook's times: hook-service --
- [2026-12-28 00:32] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, a5fc3d6bb08ab6927, no tool. Every hook's times: hook-service --
- [2026-12-28 00:45] (landed) 9b80a318 A stop reads only new commits and new inbox notes, and a slow event names the programs it started (implements KIT-T2411,
- [2026-12-28 00:47] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session d1cc84dd-1673-409d-9e1e-1aeddf0e6271, a179de333a21b7cf9, no tool. Every hook's times: hook-service --
- [2026-12-28 00:54] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session 96ca10c2-e760-4ffb-8224-e8adf3c87764, ac4e3b0346d895636, no tool. Every hook's times: hook-service --
- [2026-12-29 02:41] (landed) 49e7ddec The roster checks stop redoing three costs on every run (implements KIT-T2386, KIT-T2411)
- [2026-12-29 03:13] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session bd9db1e2-13d0-4110-b876-1b6283c30293, af16211f2293a98a1, no tool. Every hook's times: hook-service --
- [2026-12-29 03:30] (landed) f55eaa56 An agent stop parses a long transcript in parts and releases holds beside it (implements KIT-T2411)
- [2026-12-29 04:41] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session bd9db1e2-13d0-4110-b876-1b6283c30293, a6583bf44064c0e23, no tool. Every hook's times: hook-service --
- [2026-12-29 05:13] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session bd9db1e2-13d0-4110-b876-1b6283c30293, a4db8605bd1182759, no tool. Every hook's times: hook-service --
- [2026-12-29 05:47] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session bd9db1e2-13d0-4110-b876-1b6283c30293, a1f661bcaeadcf6b5, no tool. Every hook's times: hook-service --
- [2026-12-29 05:59] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session bd9db1e2-13d0-4110-b876-1b6283c30293, a851f16a2bd348fa3, no tool. Every hook's times: hook-service --
- [2026-12-29 06:07] (comment) seen again: Review the cause at once: what drives the runs, or what makes them slow, and remove it. Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget. Driven by: session bd9db1e2-13d0-4110-b876-1b6283c30293, ae36614b9b82d29e9, no tool. Every hook's times: hook-service --
- [2026-12-29 06:47] (landed) db60eeb4 The bookkeeping of an agent stop runs after its hook has answered (implements KIT-T2411)
