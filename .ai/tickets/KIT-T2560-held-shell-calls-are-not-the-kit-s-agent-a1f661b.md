---
id: KIT-T2560
title: Held shell calls are not the kit's: agent a1f661bc's Bash calls of 2026-12-29 09:05:32Z and 09:54:11Z (copy a test exe, then builds --run)…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T10:09:06Z
updated: 2026-12-29T10:09:06Z
---

## Description
Held shell calls are not the kit's: agent a1f661bc's Bash calls of 2026-12-29 09:05:32Z and 09:54:11Z (copy a test exe, then builds --run) sat until TaskStop though the hook service answered PreToolUse in 15 ms with no refusal, rewrite or text; the harness held them before execution and records nothing about why (follows KIT-T2530)

kit-bug-shape: cap:bug:held-shell-calls-are-not-the-kit-s-agent-a1f661b:e01d1368
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
EVIDENCE (times UTC 2026-12-29; transcript subagents/agent-a1f661bcaeadcf6b5.jsonl of session bd9db1e2; log ~/.claude/claude-kit-hook-service/times.jsonl). Call 1: sent 09:05:32.916, PreToolUse logged 09:05:32.936, 23 checks, whole event 14.9 ms, every check did nothing (no refusal, rewrite or text), none over time, no program started; no result until the coordinator's TaskStop at 09:19:12. Call 2: sent 09:54:11.106, logged 09:54:11.121, same figures, whole event 15.4 ms; TaskStop 10:06:58. Neither ran: slope_live-ways3.exe does not exist and room_live-ways2.exe still carries its 08:42 time. The two q lines calls after call 1 never reached the hooks: the harness runs a response's calls in turn, so they queued behind it. The main thread ran calls freely all the while with no questionnaire open. No fallbacks or failures logged. User settings hold no hooks, no ask and no deny rules; defaultMode auto. CONCLUSION: the kit did not hold these; the harness held them between the hook answer and execution. That it was a permission question is an inference, not shown: no log records one, and the 'user rejected' result text is what TaskStop produces too. Across this session's subagents 12 Bash calls waited over 10 min; those listed run or delete an .exe under target or a script. Copy-an-exe-then-run-the-copy: 4 held, 6 ran, so the shape alone does not decide it. Nothing changed: no permission setting, no rule. To prove it next time (not built, coordinator's choice): a record-only PermissionRequest hook that writes tool, command and time and answers nothing.

THIRD CASE: agent a851f16a2bd348fa3, toolu_01EK4qDmZbFPqFKjacCyAYuE, 10:33:25Z, held 1222 s until TaskStop. Whole command: cp target/debug/examples/attack_review.exe ...-shock.exe && echo copied. The destination does not exist, so cp never ran. Pre-call hooks logged 10:33:27 (after the q call of the same message returned), 23 checks, 41 ms, nothing done. So builds --run is not the common part. COMPARISON over every transcript of the session: 123 Bash calls copy an .exe to an .exe, 8 waited over 10 min, 115 did not (this corrects the earlier 4 of 10, which counted only copy-then-run). Nothing seen separates them: held ones are in examples, deps and target/debug; ran ones too, including the same destination names at other times; agents active in the 2 min around: held 1 to 11, ran up to 15; the call before is a short Read, Edit or Bash in both; position in the message differs. Time: several held ones fall in 02:58-03:53 and were released after a main-thread questionnaire was answered. VIRUS SCANNER: Windows Defender, real-time and on-access protection on; a query of its event log since 09:00Z for detection, block and configuration events returned none. A scan holding the open of the freshly rebuilt source (written 10:32:19Z, 66 s before) would also leave no destination, so the missing file does not rule it out. It fits badly all the same: the hold lasted exactly until the stop (20 min here) rather than a scan's seconds, and held calls in this session include plain rm of an .exe and a script run, not only opening a fresh file. Not ruled out, not shown.

## History
- [2026-12-29 10:09] (created) bug — Held shell calls are not the kit's: agent a1f661bc's Bash calls of 2026-12-29 09:05:32Z and 09:54:11Z (copy a test exe, then builds --run)…
- [2026-12-29 10:09] (landed) 7b6fa3b5 Record that two held shell calls passed the kit's hooks in 15 ms and were held by the harness (implements KIT-T2560)
