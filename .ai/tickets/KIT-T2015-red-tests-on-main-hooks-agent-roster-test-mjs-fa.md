---
id: KIT-T2015
title: red tests on main: hooks/agent-roster.test.mjs fails 2 (the resume drill no longer surfaces the still-running or the finished delegation…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T06:31:33Z
updated: 2026-12-17T06:53:33Z
---

## Description
red tests on main: hooks/agent-roster.test.mjs fails 2 (the resume drill no longer surfaces the still-running or the finished delegation in orient) and hooks/orphan-shells.test.mjs fails 1 (orient no longer lists a shell older than 30 minutes as ORPHAN); same failures with the KIT-T2014 change stashed, so they predate it. Related finding: subagentOrphans looks for task output under the project slug of the cwd, while this harness writes it under a hashed project folder, so the SubagentStop orphan report and kill find nothing

kit-bug-shape: cap:bug:red-tests-on-main-hooks-agent-roster-test-mjs-fa:3f2e9b15
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Causes. One: the three orient assertions fail because the orientation passes its byte budget and the fitter cut every demotable block to a header with a pointer line of about 105 bytes, even blocks smaller than that line (Recent commits 37 to 145 bytes, Open work 39 to 140), so it kept cutting until the In-flight agents block and the ORPHAN block, which shares its prefix, lost their rows. Fix: a cut that would not make its block smaller is skipped. In the isolated drill the In-flight rows now stay (9233 of 9244 usable bytes, 11 to spare); orphan-shells.test is green. The roster drill (2) and model-tag orient cases (2, down from 3) stay red on this machine: those tests inherit the real environment, whose stale-instructions warning and LIVE agents block push past the budget; filed as KIT-T2016 for a ruling on what yields first, expectations untouched. Two: task output lives under a hashed project folder; the lookup now finds a session folder by its exact id under any project folder, and for a project-wide list by the project's own session transcripts, so no other session's or project's folder is read. Three: the stop report is skipped on a turn that only waits for the agent's own shell (waitingTurn), and the kill gets only rows from the slug-named folder: this harness's tool shells carry no command text, so a shell cannot be tied to its task; rows found by session id are reported, never killed. task-kill.mjs untouched.

Measured after landing (read-only scripts under target/t2015). Real folders: the new lookup finds this session's hashed folder (30 shell output files, 29 with an end marker); the earlier agent's three moved shells all carry the marker and the stop report lists none of them; this session at 30 minutes after the verifier: 0; project-wide: 0. Process table: 0 tool shells carry the snapshot marker, so the text-match kill can find nothing here. Roster drill replayed with the test's real environment minus the stale-instructions warning and the LIVE agents block: 9515 bytes before the fit, 9243 after against 9244 usable, In-flight rows kept, so on a quiet machine it passes by 1 byte; with those two blocks it is red.

## History
- [2026-12-17 06:31] (created) bug — red tests on main: hooks/agent-roster.test.mjs fails 2 (the resume drill no longer surfaces the still-running or the finished delegation…
- [2026-12-17 06:33] (status) todo → doing
- [2026-12-17 06:53] (status) doing → review
- [2026-12-17 06:53] (landed) 1c5c30be orphan shells: the orientation fitter skips a cut that would not shrink its block, the task-output lookup finds the hash
- [2026-12-17 06:53] (landed) 3dcd74d4 tickets: the orphan-shell red tests go to review with their causes; the orientation byte budget is filed for a ruling (i
