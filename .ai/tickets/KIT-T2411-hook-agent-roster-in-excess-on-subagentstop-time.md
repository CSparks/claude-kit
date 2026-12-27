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
