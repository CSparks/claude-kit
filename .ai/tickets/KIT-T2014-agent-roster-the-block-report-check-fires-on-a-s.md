---
id: KIT-T2014
title: agent-roster: the block-report check fires on a subagent turn that only ends to wait for its own background run, and treats it as a final…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T06:25:49Z
updated: 2026-12-17T06:32:05Z
---

## Description
agent-roster: the block-report check fires on a subagent turn that only ends to wait for its own background run, and treats it as a final report; seen three times in one pits-compression run on 2026-12-16 and 17, each satisfied by naming an earlier block in the waiting turn

kit-bug-shape: cap:bug:agent-roster-the-block-report-check-fires-on-a-s:9916f7f0
first seen in pits-compression. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Verdict: misfire. The block-report check runs at SubagentStop, which fires at the end of every subagent turn, and read each turn's last text as the report. In the a4ed08db0c97906f1 transcript the three holds (lines 254, 288, 334) each came on a turn that ended right after a foreground call was moved to the background, with no SubagentHandback yet; the harness woke the agent on each finish notice, and the real report came at line 505 through SubagentHandback and named the block. Under the hand-back contract only a SubagentHandback call reaches the caller, so a waiting turn's text is no report; whether waiting is itself allowed is the no-waiting rule's business, not this check's. Fix: hooks/lib/blocks-hit.mjs waitingTurn(file) is true only when the transcript carries the SubagentHandback instruction, the agent has not called SubagentHandback, and a background shell it started (orphan-shells.mjs shellCommands) has no task-notification; blocks-hit-check.mjs does not hold such a stop. A hand-back without the line is still held even while a shell runs, a final text after the shell finished is still held, and a run without the hand-back contract is judged as before. Tests: hooks/blocks-hit-check.test.mjs 1 failed before (the incident), 22 passed after (6 new). Replay of the real transcript cut at each hold: waiting turn true at lines 253, 287, 333, false at the end. agent-roster.test 49 passed 2 failed and orphan-shells.test 17 passed 1 failed both before and after (stash of my three files), filed as KIT-T2015.

## History
- [2026-12-17 06:25] (created) bug — agent-roster: the block-report check fires on a subagent turn that only ends to wait for its own background run, and treats it as a final…
- [2026-12-17 06:26] (status) todo → doing
- [2026-12-17 06:32] (status) doing → review
- [2026-12-17 06:32] (landed) 39887a7b blocks-hit: a subagent turn that only waits for its own background shell, before any hand-back, is no report and is not 
