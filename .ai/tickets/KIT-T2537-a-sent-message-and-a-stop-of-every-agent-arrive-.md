---
id: KIT-T2537
title: A sent message and a stop of every agent arrive together over Remote Control: the records name Remote Control only
type: bug
status: review
priority: high
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T06:39:39Z
updated: 2026-12-31T17:33:31Z
---

## Description
Twice in session bd9db1e2 (marblequest, 2026-12-29 local) the running tool call was rejected and every running agent killed while Chris says he only sent messages.

## Found (read from the main thread transcript; Claude Code 2.1.358, Remote Control on: sessions/46184.json has a bridgeSessionId)

Both kills are recorded by Claude Code itself as a system notice "Background tasks stopped from Remote Control: <agent names>" (transcript lines 17601 and 18253), at 06:23:56.250Z (3 agents) and 06:35:33.537Z (8 agents), followed by "[Request interrupted by user]" / "... for tool use".

A third interrupt at 06:24:25.755Z rejected two running Bash calls (no agents were left to kill); no Remote Control notice on that one.

Message timing (sentAtMs of the queued human messages against the interrupts):
- stop 06:23:56.25: next message sent 06:23:57.24 (1.0 s after).
- interrupt 06:24:25.75: next message sent 06:24:26.29 (0.5 s after).
- stop 06:35:33.54: a message sent 06:35:04.44 had been waiting 29 s while a tool call ran, and was delivered after the stop.

## Our side
No kit path found. The notice text is nowhere in the kit sources. A PreToolUse rewrite changes a call's input before it runs and cannot stop tasks. The held-message check only refuses a SendMessage. The one kit path that can end a turn (a hook answering continue:false with a stop reason) shows that reason, not this notice, and none was recorded here. "Agent ... was not resumed: this turn was stopped, or a newer message ... is waiting" (06:24:52) is Claude Code's answer, a result of the stop, not its cause.

## Not found
Which control in the remote client (or which client behaviour) issued the stop: the records name only "Remote Control". ~/.claude/debug is empty and daemon.log ends 2026-12-28. The timings of the first two fit a client that interrupts and sends in one action, which is an inference, not a record.

## What would settle it
Run the next session with Claude Code's debug log on, or note which button or gesture was used on the device when it happens again.

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Checked as possible duplicates and judged different work (--not-dup): KIT-T1471

Recovery built 2026-12-31 (rust/crates/hook-riders/src/accidental_stop.rs, check accidental-stop on UserPromptSubmit). It reads the end of the session transcript: the interruption, the harness line that names Remote Control and the finish notices of the ended agents, all written before the message reaches the hooks. A message of his whose hooks start within 3 s of such a stop brings the order to resume every ended agent that turn, by id and task, once a stop. A stop alone, a message later than that, a stop at the keyboard and a stop that ended no agent say nothing. Run over the 8 real stops of session d8e82047 (rows copied, message 2 s after): all 8 named every agent. His messages came 0.4 to 1.5 s after the stop. The Interrupt hook event was NOT used and its reason and via were NOT read: listening to it takes a line in hooks/hooks.json, which agents may not write. The transcript names Remote Control, which is what via would have told. Claims and builds: nothing of the kit releases a claim or cancels a build at such a stop (no SubagentStop comes; claims lapse after 5 minutes of silence), so resumed at once an agent has both. When KIT-T2495 is built it has to leave this case out. Tests: hook-riders/tests/accidental_stop.rs, 6.

Correction, same day: the window is 5 s, not 3 s, measured on the clock of the prompt hooks. At the first of the 8 real stops the message came 0.4 s after the stop and its hooks ran only 3.05 s after it (the other seven 1.3 to 1.9 s), so 3 s would have missed it. Tests now 7.

Live since runtime 7d086a47. Not yet seen on a real slip in the live runtime.

## History
- [2026-12-29 06:39] (created) bug — A sent message and a stop of every agent arrive together over Remote Control: the records name Remote Control only
- [2026-12-31 17:33] (status) todo → review
